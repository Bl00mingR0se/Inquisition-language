use crate::ast::{BinOp, Expr, Stmt};
use std::collections::HashMap;
use std::fs;
use std::io;

const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROG_HEADER_SIZE: usize = 56;
const ENTRY_OFFSET: usize = ELF_HEADER_SIZE + PROG_HEADER_SIZE; // 0x78
const MAX_LOCALS: usize = 256; // 256 * 8 = 2048 bytes (matches elf_x64.rs)
const MAX_ARGS: usize = 6;    // Linux AArch64 syscall ABI: x0..x5
const MAX_REG_ARGS: usize = 8; // AAPCS64 call ABI: x0..x7
const MAX_CALL_ARGS: usize = 32; // 8 reg args + up to 24 stack-spilled args

const PUSH_X9: u32 = 0xF81F_0FE9;  // str x9, [sp, #-16]!
const PUSH_X10: u32 = 0xF81F_0FEA; // str x10, [sp, #-16]!
const POP_X9: u32 = 0xF841_07E9;   // ldr x9, [sp], #16
const POP_X10: u32 = 0xF841_07EA;  // ldr x10, [sp], #16
const POP_X0: u32 = 0xF841_07E0;   // ldr x0, [sp], #16

#[inline]
fn movz(rd: u32, imm16: u16, hw: u32) -> u32 {
    0xD280_0000 | (hw << 21) | ((imm16 as u32) << 5) | (rd & 0x1F)
}

#[inline]
fn movk(rd: u32, imm16: u16, hw: u32) -> u32 {
    0xF280_0000 | (hw << 21) | ((imm16 as u32) << 5) | (rd & 0x1F)
}

#[inline]
fn stur_fp(rt: u32, neg_off: i32) -> u32 {
    let imm9 = (neg_off as u32) & 0x1FF;
    0xF800_03A0 | (imm9 << 12) | (rt & 0x1F)
}

#[inline]
fn ldur_fp(rt: u32, neg_off: i32) -> u32 {
    let imm9 = (neg_off as u32) & 0x1FF;
    0xF840_03A0 | (imm9 << 12) | (rt & 0x1F)
}

#[inline]
fn sub_x11_fp(pos_off: u32) -> u32 {
    debug_assert!(pos_off <= 4095);
    0xD100_0000 | (pos_off << 10) | (29 << 5) | 11 // sub x11, x29, #pos_off
}

#[inline]
fn str_x11(rt: u32) -> u32 {
    0xF900_0160 | (rt & 0x1F) // str rt, [x11]
}

#[inline]
fn ldr_x11(rt: u32) -> u32 {
    0xF940_0160 | (rt & 0x1F) // ldr rt, [x11]
}

#[inline]
fn cbz_x9(rel_insns: i32) -> u32 {
    let imm19 = (rel_insns as u32) & 0x7_FFFF;
    0xB400_0009 | (imm19 << 5)
}

#[inline]
fn cbnz_x9(rel_insns: i32) -> u32 {
    let imm19 = (rel_insns as u32) & 0x7_FFFF;
    0xB500_0009 | (imm19 << 5)
}

#[inline]
fn b_rel(rel_insns: i32) -> u32 {
    0x1400_0000 | ((rel_insns as u32) & 0x03FF_FFFF)
}

#[inline]
fn bl_rel(rel_insns: i32) -> u32 {
    0x9400_0000 | ((rel_insns as u32) & 0x03FF_FFFF)
}

fn push_u64_imm(code: &mut Vec<u32>, rd: u32, val: u64) {
    code.push(movz(rd, (val & 0xFFFF) as u16, 0));
    code.push(movk(rd, ((val >> 16) & 0xFFFF) as u16, 1));
    code.push(movk(rd, ((val >> 32) & 0xFFFF) as u16, 2));
    code.push(movk(rd, ((val >> 48) & 0xFFFF) as u16, 3));
}

struct Arm64Ctx {
    insns: Vec<u32>,
    data: Vec<u8>,
    str_patches: Vec<(usize, usize, u32)>, // (patch_idx, data_off, rd)
    call_patches: Vec<(usize, String)>,
    fn_offsets: HashMap<String, usize>,
    locals: HashMap<String, i32>,
    next_slot: usize,
    in_fn: bool,
}

impl Arm64Ctx {
    fn new() -> Self {
        Self {
            insns: Vec::new(),
            data: Vec::new(),
            str_patches: Vec::new(),
            call_patches: Vec::new(),
            fn_offsets: HashMap::new(),
            locals: HashMap::new(),
            next_slot: 0,
            in_fn: false,
        }
    }

    fn slot_offset(&mut self, name: &str) -> Result<i32, String> {
        if let Some(&off) = self.locals.get(name) {
            return Ok(off);
        }
        if self.next_slot >= MAX_LOCALS {
            return Err(format!("native ARM64 codegen limit: max {} locals", MAX_LOCALS));
        }
        self.next_slot += 1;
        let off = -((self.next_slot as i32) * 8);
        self.locals.insert(name.to_string(), off);
        Ok(off)
    }

    fn emit_prologue(&mut self) {
        // stp x29, x30, [sp, #-16]!; mov x29, sp; sub sp, sp, #2048
        self.insns.push(0xA9BF_7BFD);
        self.insns.push(0x9100_03FD);
        self.insns.push(0xD120_03FF);
    }

    fn emit_store_local(&mut self, rt: u32, neg_off: i32) {
        if neg_off >= -256 {
            self.insns.push(stur_fp(rt, neg_off));
        } else {
            self.insns.push(sub_x11_fp((-neg_off) as u32));
            self.insns.push(str_x11(rt));
        }
    }

    fn emit_load_local(&mut self, rt: u32, neg_off: i32) {
        if neg_off >= -256 {
            self.insns.push(ldur_fp(rt, neg_off));
        } else {
            self.insns.push(sub_x11_fp((-neg_off) as u32));
            self.insns.push(ldr_x11(rt));
        }
    }

    fn emit_epilogue_ret(&mut self) {
        // mov sp, x29; ldp x29, x30, [sp], #16; ret
        self.insns.push(0x9100_03BF);
        self.insns.push(0xA8C1_7BFD);
        self.insns.push(0xD65F_03C0);
    }

    fn add_data_cstr(&mut self, s: &str) -> usize {
        let off = self.data.len();
        self.data.extend_from_slice(s.as_bytes());
        self.data.push(0);
        off
    }

    fn emit_write_str(&mut self, s: &str) {
        let off = self.data.len();
        self.data.extend_from_slice(s.as_bytes());
        self.data.push(b'\n');
        let len = self.data.len() - off;

        self.insns.push(movz(8, 64, 0)); // SYS_write
        self.insns.push(movz(0, 1, 0));  // stdout
        let patch_idx = self.insns.len();
        push_u64_imm(&mut self.insns, 1, 0);
        push_u64_imm(&mut self.insns, 2, len as u64);
        self.insns.push(0xD400_0001); // svc #0
        self.str_patches.push((patch_idx, off, 1));
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<(), String> {
        match expr {
            Expr::Num(n) => {
                let imm = (*n as i64) as u64;
                push_u64_imm(&mut self.insns, 9, imm);
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Bool(b) => {
                let imm = if *b { 1u64 } else { 0u64 };
                push_u64_imm(&mut self.insns, 9, imm);
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Str(s) => {
                let off = self.add_data_cstr(s);
                let patch_idx = self.insns.len();
                push_u64_imm(&mut self.insns, 9, 0);
                self.insns.push(PUSH_X9);
                self.str_patches.push((patch_idx, off, 9));
                Ok(())
            }
            Expr::Ident(name) => {
                let off = *self
                    .locals
                    .get(name)
                    .ok_or_else(|| format!("undefined variable '{}' in native ARM64 codegen", name))?;
                self.emit_load_local(9, off);
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "load8" => {
                if args.len() != 1 {
                    return Err("load8 expects 1 argument (addr)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.insns.push(POP_X9);
                self.insns.push(0x3940_0129); // ldrb w9, [x9]
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "store8" => {
                if args.len() != 2 {
                    return Err("store8 expects 2 arguments (addr, val)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.emit_expr(&args[1])?;
                self.insns.push(POP_X10); // val
                self.insns.push(POP_X9);  // addr
                self.insns.push(0x3900_012A); // strb w10, [x9]
                self.insns.push(PUSH_X10);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "load64" => {
                if args.len() != 1 {
                    return Err("load64 expects 1 argument (addr)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.insns.push(POP_X9);
                self.insns.push(0xF940_0129); // ldr x9, [x9]
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "store64" => {
                if args.len() != 2 {
                    return Err("store64 expects 2 arguments (addr, val)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.emit_expr(&args[1])?;
                self.insns.push(POP_X10); // val
                self.insns.push(POP_X9);  // addr
                self.insns.push(0xF900_012A); // str x10, [x9]
                self.insns.push(PUSH_X10);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "syscall" => {
                if args.is_empty() || args.len() > 7 {
                    return Err(format!(
                        "native ARM64 syscall expects 1..7 args (num, a1..a6), got {}",
                        args.len()
                    ));
                }
                for arg in args {
                    self.emit_expr(arg)?;
                }
                // Linux AArch64 syscall ABI: x8=num, x0..x5=args
                for i in (0..args.len()).rev() {
                    let reg: u32 = if i == 0 { 8 } else { (i - 1) as u32 };
                    self.insns.push(0xF841_07E0 | reg); // ldr x<reg>, [sp], #16
                }
                self.insns.push(0xD400_0001); // svc #0
                self.insns.push(0xF81F_0FE0); // str x0, [sp, #-16]!
                Ok(())
            }
            Expr::Call { callee, args } => {
                if args.len() > MAX_CALL_ARGS {
                    return Err(format!(
                        "native ARM64 call '{}' supports up to {} args, got {}",
                        callee,
                        MAX_CALL_ARGS,
                        args.len()
                    ));
                }
                for arg in args {
                    self.emit_expr(arg)?;
                }
                if args.len() <= MAX_REG_ARGS {
                    for i in (0..args.len()).rev() {
                        self.insns.push(0xF841_07E0 | (i as u32)); // ldr x<i>, [sp], #16
                    }
                    let patch_idx = self.insns.len();
                    self.insns.push(0); // bl callee
                    self.call_patches.push((patch_idx, callee.clone()));
                } else {
                    // Blended arg-buffer AAPCS64 stack spill:
                    // x10 saves eval stack base; sp reserves 16B-aligned buffer for args[8..].
                    let extra = args.len() - MAX_REG_ARGS;
                    let spill_bytes = ((extra * 8) + 15) & !15;
                    let total_cleanup = spill_bytes + args.len() * 16;
                    self.insns.push(0x9100_03EA); // add x10, sp, #0 (mov x10, sp)
                    self.insns.push(0xD100_03FF | ((spill_bytes as u32) << 10)); // sub sp, sp, #spill_bytes
                    for j in 0..extra {
                        let arg_idx = MAX_REG_ARGS + j;
                        let src_off = ((args.len() - 1 - arg_idx) * 16) as u32;
                        let dst_off = (j * 8) as u32;
                        self.insns.push(0xF940_0149 | ((src_off / 8) << 10)); // ldr x9, [x10, #src_off]
                        self.insns.push(0xF900_03E9 | ((dst_off / 8) << 10)); // str x9, [sp, #dst_off]
                    }
                    for i in 0..MAX_REG_ARGS {
                        let src_off = ((args.len() - 1 - i) * 16) as u32;
                        self.insns.push(0xF940_0140 | ((src_off / 8) << 10) | (i as u32)); // ldr x<i>, [x10, #src_off]
                    }
                    let patch_idx = self.insns.len();
                    self.insns.push(0); // bl callee
                    self.call_patches.push((patch_idx, callee.clone()));
                    self.insns.push(0x9100_03FF | ((total_cleanup as u32) << 10)); // add sp, sp, #total_cleanup
                }
                // str x0, [sp, #-16]! (push return value)
                self.insns.push(0xF81F_0FE0);
                Ok(())
            }
            Expr::Not(inner) => {
                self.emit_expr(inner)?;
                self.insns.push(POP_X9);
                self.insns.push(0xF100_013F); // cmp x9, #0
                self.insns.push(0x9A9F_17E9); // cset x9, eq
                self.insns.push(PUSH_X9);
                Ok(())
            }
            Expr::Binary { op: BinOp::And, left, right } => {
                self.emit_expr(left)?;
                self.insns.push(POP_X9);
                let jf = self.insns.len();
                self.insns.push(0);
                self.emit_expr(right)?;
                self.insns.push(POP_X9);
                self.insns.push(0xF100_013F);
                self.insns.push(0x9A9F_07E9);
                self.insns.push(PUSH_X9);
                let jend = self.insns.len();
                self.insns.push(0);
                let false_pos = self.insns.len();
                self.insns[jf] = cbz_x9((false_pos as i32) - (jf as i32));
                self.insns.push(movz(9, 0, 0));
                self.insns.push(PUSH_X9);
                let end_pos = self.insns.len();
                self.insns[jend] = b_rel((end_pos as i32) - (jend as i32));
                Ok(())
            }
            Expr::Binary { op: BinOp::Or, left, right } => {
                self.emit_expr(left)?;
                self.insns.push(POP_X9);
                let jt = self.insns.len();
                self.insns.push(0);
                self.emit_expr(right)?;
                self.insns.push(POP_X9);
                self.insns.push(0xF100_013F);
                self.insns.push(0x9A9F_07E9);
                self.insns.push(PUSH_X9);
                let jend = self.insns.len();
                self.insns.push(0);
                let true_pos = self.insns.len();
                self.insns[jt] = cbnz_x9((true_pos as i32) - (jt as i32));
                self.insns.push(movz(9, 1, 0));
                self.insns.push(PUSH_X9);
                let end_pos = self.insns.len();
                self.insns[jend] = b_rel((end_pos as i32) - (jend as i32));
                Ok(())
            }
            Expr::Binary { op, left, right } => {
                self.emit_expr(left)?;
                self.emit_expr(right)?;
                self.insns.push(POP_X10);
                self.insns.push(POP_X9);
                match op {
                    BinOp::Add => self.insns.push(0x8B0A_0129),
                    BinOp::Sub => self.insns.push(0xCB0A_0129),
                    BinOp::Mul => self.insns.push(0x9B0A_7D29),
                    BinOp::Div => self.insns.push(0x9ACA_0D29),
                    BinOp::Mod => {
                        self.insns.push(0x9ACA_0D2B);
                        self.insns.push(0x9B0A_A569);
                    }
                    BinOp::BitAnd => self.insns.push(0x8A0A_0129),
                    BinOp::BitOr => self.insns.push(0xAA0A_0129),
                    BinOp::BitXor => self.insns.push(0xCA0A_0129),
                    BinOp::Shl => self.insns.push(0x9ACA_2129),
                    BinOp::Shr => self.insns.push(0x9ACA_2929),
                    BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => {
                        self.insns.push(0xEB0A_013F);
                        let inv_cond: u32 = match op {
                            BinOp::Eq => 1,
                            BinOp::NotEq => 0,
                            BinOp::Lt => 10,
                            BinOp::Gt => 13,
                            BinOp::LtEq => 12,
                            BinOp::GtEq => 11,
                            _ => unreachable!(),
                        };
                        self.insns.push(0x9A9F_07E9 | (inv_cond << 12));
                    }
                    other => {
                        return Err(format!("unsupported op {:?} in native ARM64 codegen", other));
                    }
                }
                self.insns.push(PUSH_X9);
                Ok(())
            }
            other => Err(format!("unsupported expr {:?} in native ARM64 codegen", other)),
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Def { .. } => Ok(()),
            Stmt::Assign { name, value } => {
                self.emit_expr(value)?;
                let off = self.slot_offset(name)?;
                self.insns.push(POP_X9);
                self.emit_store_local(9, off);
                Ok(())
            }
            Stmt::If { cond, then_body, else_body } => {
                self.emit_expr(cond)?;
                self.insns.push(POP_X9);
                let jf = self.insns.len();
                self.insns.push(0);
                for s in then_body {
                    self.emit_stmt(s)?;
                }
                let jend = self.insns.len();
                self.insns.push(0);
                let else_pos = self.insns.len();
                self.insns[jf] = cbz_x9((else_pos as i32) - (jf as i32));
                for s in else_body {
                    self.emit_stmt(s)?;
                }
                let end_pos = self.insns.len();
                self.insns[jend] = b_rel((end_pos as i32) - (jend as i32));
                Ok(())
            }
            Stmt::While { cond, body } => {
                let start = self.insns.len();
                self.emit_expr(cond)?;
                self.insns.push(POP_X9);
                let jf = self.insns.len();
                self.insns.push(0);
                for s in body {
                    self.emit_stmt(s)?;
                }
                let jback = self.insns.len();
                self.insns.push(b_rel((start as i32) - (jback as i32)));
                let end_pos = self.insns.len();
                self.insns[jf] = cbz_x9((end_pos as i32) - (jf as i32));
                Ok(())
            }
            Stmt::Return(Some(expr)) => {
                self.emit_expr(expr)?;
                self.insns.push(POP_X0);
                if self.in_fn {
                    self.emit_epilogue_ret();
                } else {
                    self.insns.push(movz(8, 93, 0));
                    self.insns.push(0xD400_0001);
                }
                Ok(())
            }
            Stmt::Return(None) => {
                self.insns.push(movz(0, 0, 0));
                if self.in_fn {
                    self.emit_epilogue_ret();
                } else {
                    self.insns.push(movz(8, 93, 0));
                    self.insns.push(0xD400_0001);
                }
                Ok(())
            }
            Stmt::Expr(Expr::Call { callee, args })
                if matches!(callee.as_str(), "say" | "show" | "print") =>
            {
                let mut parts = Vec::new();
                for a in args {
                    if let Expr::Str(s) = a {
                        parts.push(s.as_str());
                    }
                }
                if !parts.is_empty() {
                    self.emit_write_str(&parts.join(" "));
                }
                Ok(())
            }
            Stmt::Expr(expr) => {
                self.emit_expr(expr)?;
                self.insns.push(POP_X9);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn emit_function(&mut self, name: &str, params: &[String], body: &[Stmt]) -> Result<(), String> {
        if params.len() > MAX_CALL_ARGS {
            return Err(format!(
                "native ARM64 function '{}' supports up to {} params, got {}",
                name,
                MAX_CALL_ARGS,
                params.len()
            ));
        }
        let saved_locals = std::mem::take(&mut self.locals);
        let saved_slot = self.next_slot;
        self.next_slot = 0;
        self.in_fn = true;

        let fn_start = self.insns.len();
        self.fn_offsets.insert(name.to_string(), fn_start);
        self.emit_prologue();
        for (i, p) in params.iter().enumerate() {
            let off = self.slot_offset(p)?;
            if i < MAX_REG_ARGS {
                self.emit_store_local(i as u32, off);
            } else {
                // AAPCS64 stack-spilled arg[i] lives at [x29, #(16 + (i - 8) * 8)]
                let stack_off = 16 + ((i - MAX_REG_ARGS) as u32) * 8;
                self.insns.push(0xF940_03A9 | ((stack_off / 8) << 10)); // ldr x9, [x29, #stack_off]
                self.emit_store_local(9, off);
            }
        }
        for s in body {
            self.emit_stmt(s)?;
        }
        self.insns.push(movz(0, 0, 0));
        self.emit_epilogue_ret();

        self.locals = saved_locals;
        self.next_slot = saved_slot;
        self.in_fn = false;
        Ok(())
    }
}

fn push_elf_header(out: &mut Vec<u8>, entry: u64, file_size: u64) {
    out.extend_from_slice(&[
        0x7F, b'E', b'L', b'F', 2, 1, 1, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    out.extend_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    out.extend_from_slice(&0xB7u16.to_le_bytes()); // EM_AARCH64 (183)
    out.extend_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
    out.extend_from_slice(&entry.to_le_bytes());
    out.extend_from_slice(&(ELF_HEADER_SIZE as u64).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(ELF_HEADER_SIZE as u16).to_le_bytes());
    out.extend_from_slice(&(PROG_HEADER_SIZE as u16).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    out.extend_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    out.extend_from_slice(&5u32.to_le_bytes()); // PF_R | PF_X
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&BASE_VADDR.to_le_bytes());
    out.extend_from_slice(&BASE_VADDR.to_le_bytes());
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0x1000u64.to_le_bytes());
}

/// Compiles Inquisition statements and functions directly to native AArch64 (ARM64)
/// ELF64 machine code (AAPCS64 ABI, zero external assembler/linker/libc).
pub fn emit_program(stmts: &[Stmt], out_path: &str) -> io::Result<()> {
    let mut ctx = Arm64Ctx::new();
    ctx.emit_prologue();

    for stmt in stmts {
        ctx.emit_stmt(stmt)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    }
    ctx.insns.push(movz(0, 0, 0));
    ctx.insns.push(movz(8, 93, 0));
    ctx.insns.push(0xD400_0001);

    for stmt in stmts {
        if let Stmt::Def { name, params, body } = stmt {
            ctx.emit_function(name, params, body)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
    }

    let calls = std::mem::take(&mut ctx.call_patches);
    for (patch_idx, callee) in calls {
        let target = *ctx.fn_offsets.get(&callee).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("undefined function '{}' in native ARM64 codegen", callee),
            )
        })?;
        ctx.insns[patch_idx] = bl_rel((target as i32) - (patch_idx as i32));
    }

    let code_bytes_len = ctx.insns.len() * 4;
    let data_vaddr = BASE_VADDR + (ENTRY_OFFSET + code_bytes_len) as u64;
    for (patch_idx, off, rd) in ctx.str_patches {
        let addr = data_vaddr + off as u64;
        ctx.insns[patch_idx] = movz(rd, (addr & 0xFFFF) as u16, 0);
        ctx.insns[patch_idx + 1] = movk(rd, ((addr >> 16) & 0xFFFF) as u16, 1);
        ctx.insns[patch_idx + 2] = movk(rd, ((addr >> 32) & 0xFFFF) as u16, 2);
        ctx.insns[patch_idx + 3] = movk(rd, ((addr >> 48) & 0xFFFF) as u16, 3);
    }

    let total_size = (ENTRY_OFFSET + code_bytes_len + ctx.data.len()) as u64;
    let mut file_bytes = Vec::with_capacity(total_size as usize);
    push_elf_header(&mut file_bytes, BASE_VADDR + ENTRY_OFFSET as u64, total_size);
    for insn in ctx.insns {
        file_bytes.extend_from_slice(&insn.to_le_bytes());
    }
    file_bytes.extend_from_slice(&ctx.data);

    fs::write(out_path, &file_bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(out_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(out_path, perms)?;
    }
    Ok(())
}
