use crate::ast::{BinOp, Expr, Stmt};
use std::collections::HashMap;
use std::fs;
use std::io;

const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROG_HEADER_SIZE: usize = 56;
const ENTRY_OFFSET: usize = ELF_HEADER_SIZE + PROG_HEADER_SIZE; // 0x78
const MAX_LOCALS: usize = 256;
const MAX_ARGS: usize = 6; // System V AMD64 reg args: rdi, rsi, rdx, rcx, r8, r9
const MAX_CALL_ARGS: usize = 32; // 6 reg args + up to 26 stack-spilled args

struct X64Ctx {
    code: Vec<u8>,
    data: Vec<u8>,
    str_patches: Vec<(usize, usize)>,   // (patch_pos, data_off)
    call_patches: Vec<(usize, String)>, // (rel32_pos, callee_name)
    fn_offsets: HashMap<String, usize>, // fn_name -> code offset
    locals: HashMap<String, i32>,       // name -> negative rbp offset (-8, -16, ...)
    next_slot: usize,
    in_fn: bool,
}

impl X64Ctx {
    fn new() -> Self {
        Self {
            code: Vec::new(),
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
            return Err(format!("native x86_64 codegen limit: max {} locals", MAX_LOCALS));
        }
        self.next_slot += 1;
        let off = -((self.next_slot as i32) * 8);
        self.locals.insert(name.to_string(), off);
        Ok(off)
    }

    fn emit_prologue(&mut self) {
        // push rbp; mov rbp, rsp; sub rsp, MAX_LOCALS * 8 (2048 bytes, 16-byte aligned)
        self.code.extend_from_slice(&[0x55, 0x48, 0x89, 0xE5]);
        self.code.extend_from_slice(&[0x48, 0x81, 0xEC]);
        self.code.extend_from_slice(&((MAX_LOCALS * 8) as u32).to_le_bytes());
    }

    fn emit_store_arg_reg(&mut self, idx: usize, off: i32) {
        // mov [rbp + disp32], arg_reg (System V AMD64)
        match idx {
            0 => self.code.extend_from_slice(&[0x48, 0x89, 0xBD]), // rdi
            1 => self.code.extend_from_slice(&[0x48, 0x89, 0xB5]), // rsi
            2 => self.code.extend_from_slice(&[0x48, 0x89, 0x95]), // rdx
            3 => self.code.extend_from_slice(&[0x48, 0x89, 0x8D]), // rcx
            4 => self.code.extend_from_slice(&[0x4C, 0x89, 0x85]), // r8
            5 => self.code.extend_from_slice(&[0x4C, 0x89, 0x8D]), // r9
            _ => unreachable!(),
        }
        self.code.extend_from_slice(&off.to_le_bytes());
    }

    fn emit_pop_arg_reg(&mut self, idx: usize) {
        match idx {
            0 => self.code.push(0x5F),                       // pop rdi
            1 => self.code.push(0x5E),                       // pop rsi
            2 => self.code.push(0x5A),                       // pop rdx
            3 => self.code.push(0x59),                       // pop rcx
            4 => self.code.extend_from_slice(&[0x41, 0x58]), // pop r8
            5 => self.code.extend_from_slice(&[0x41, 0x59]), // pop r9
            _ => unreachable!(),
        }
    }

    fn emit_pop_syscall_reg(&mut self, idx: usize) {
        // Linux x86_64 syscall ABI: rax=num, rdi, rsi, rdx, r10, r8, r9
        match idx {
            0 => self.code.push(0x58),                       // pop rax
            1 => self.code.push(0x5F),                       // pop rdi
            2 => self.code.push(0x5E),                       // pop rsi
            3 => self.code.push(0x5A),                       // pop rdx
            4 => self.code.extend_from_slice(&[0x41, 0x5A]), // pop r10
            5 => self.code.extend_from_slice(&[0x41, 0x58]), // pop r8
            6 => self.code.extend_from_slice(&[0x41, 0x59]), // pop r9
            _ => unreachable!(),
        }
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

        self.code.extend_from_slice(&[0xB8, 0x01, 0x00, 0x00, 0x00]); // mov eax, 1 (SYS_write)
        self.code.extend_from_slice(&[0xBF, 0x01, 0x00, 0x00, 0x00]); // mov edi, 1 (stdout)
        self.code.extend_from_slice(&[0x48, 0xBE]); // movabs rsi, vaddr
        let patch_pos = self.code.len();
        self.code.extend_from_slice(&0u64.to_le_bytes());
        self.code.push(0xBA); // mov edx, len
        self.code.extend_from_slice(&(len as u32).to_le_bytes());
        self.code.extend_from_slice(&[0x0F, 0x05]); // syscall
        self.str_patches.push((patch_pos, off));
    }

    fn patch_rel32(&mut self, patch_pos: usize, target: usize) {
        let rel = (target as i64 - (patch_pos as i64 + 4)) as i32;
        self.code[patch_pos..patch_pos + 4].copy_from_slice(&rel.to_le_bytes());
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<(), String> {
        match expr {
            Expr::Num(n) => {
                let imm = (*n as i64) as u64;
                self.code.extend_from_slice(&[0x48, 0xB8]); // movabs rax, imm64
                self.code.extend_from_slice(&imm.to_le_bytes());
                self.code.push(0x50); // push rax
                Ok(())
            }
            Expr::Bool(b) => {
                let imm = if *b { 1u64 } else { 0u64 };
                self.code.extend_from_slice(&[0x48, 0xB8]);
                self.code.extend_from_slice(&imm.to_le_bytes());
                self.code.push(0x50);
                Ok(())
            }
            Expr::Str(s) => {
                let off = self.add_data_cstr(s);
                self.code.extend_from_slice(&[0x48, 0xB8]); // movabs rax, vaddr
                let patch_pos = self.code.len();
                self.code.extend_from_slice(&0u64.to_le_bytes());
                self.code.push(0x50); // push rax
                self.str_patches.push((patch_pos, off));
                Ok(())
            }
            Expr::Ident(name) => {
                let off = *self
                    .locals
                    .get(name)
                    .ok_or_else(|| format!("undefined variable '{}' in native x86_64 codegen", name))?;
                self.code.extend_from_slice(&[0x48, 0x8B, 0x85]); // mov rax, [rbp + disp32]
                self.code.extend_from_slice(&off.to_le_bytes());
                self.code.push(0x50);
                Ok(())
            }
            Expr::Call { callee, args } if callee == "load8" => {
                if args.len() != 1 {
                    return Err("load8 expects 1 argument (addr)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.code.push(0x58); // pop rax
                self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0x00]); // movzx rax, byte ptr [rax]
                self.code.push(0x50); // push rax
                Ok(())
            }
            Expr::Call { callee, args } if callee == "store8" => {
                if args.len() != 2 {
                    return Err("store8 expects 2 arguments (addr, val)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.emit_expr(&args[1])?;
                self.code.push(0x59); // pop rcx (val)
                self.code.push(0x58); // pop rax (addr)
                self.code.extend_from_slice(&[0x88, 0x08]); // mov byte ptr [rax], cl
                self.code.push(0x51); // push rcx
                Ok(())
            }
            Expr::Call { callee, args } if callee == "load64" => {
                if args.len() != 1 {
                    return Err("load64 expects 1 argument (addr)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.code.push(0x58); // pop rax
                self.code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, qword ptr [rax]
                self.code.push(0x50); // push rax
                Ok(())
            }
            Expr::Call { callee, args } if callee == "store64" => {
                if args.len() != 2 {
                    return Err("store64 expects 2 arguments (addr, val)".to_string());
                }
                self.emit_expr(&args[0])?;
                self.emit_expr(&args[1])?;
                self.code.push(0x59); // pop rcx (val)
                self.code.push(0x58); // pop rax (addr)
                self.code.extend_from_slice(&[0x48, 0x89, 0x08]); // mov qword ptr [rax], rcx
                self.code.push(0x51); // push rcx
                Ok(())
            }
            Expr::Call { callee, args } if callee == "syscall" => {
                if args.is_empty() || args.len() > 7 {
                    return Err(format!(
                        "native x86_64 syscall expects 1..7 args (num, a1..a6), got {}",
                        args.len()
                    ));
                }
                for arg in args {
                    self.emit_expr(arg)?;
                }
                for i in (0..args.len()).rev() {
                    self.emit_pop_syscall_reg(i);
                }
                self.code.extend_from_slice(&[0x0F, 0x05]); // syscall
                self.code.push(0x50); // push rax (return value)
                Ok(())
            }
            Expr::Call { callee, args } => {
                if args.len() > MAX_CALL_ARGS {
                    return Err(format!(
                        "native x86_64 call '{}' supports up to {} args, got {}",
                        callee,
                        MAX_CALL_ARGS,
                        args.len()
                    ));
                }
                for arg in args {
                    self.emit_expr(arg)?;
                }
                let patch_pos = if args.len() <= MAX_ARGS {
                    for i in (0..args.len()).rev() {
                        self.emit_pop_arg_reg(i);
                    }
                    self.code.push(0xE8); // call rel32
                    let pp = self.code.len();
                    self.code.extend_from_slice(&0i32.to_le_bytes());
                    pp
                } else {
                    // Blended arg-buffer SysV AMD64 stack spill:
                    // r10 saves eval stack base; rsp reserves 16B-aligned buffer for args[6..].
                    let extra = args.len() - MAX_ARGS;
                    let spill_bytes = ((extra * 8) + 15) & !15;
                    let total_cleanup = spill_bytes + args.len() * 8;
                    self.code.extend_from_slice(&[0x49, 0x89, 0xE2]); // mov r10, rsp
                    self.code.extend_from_slice(&[0x48, 0x81, 0xEC]); // sub rsp, spill_bytes
                    self.code.extend_from_slice(&(spill_bytes as u32).to_le_bytes());
                    for j in 0..extra {
                        let arg_idx = MAX_ARGS + j;
                        let src_off = ((args.len() - 1 - arg_idx) * 8) as i32;
                        let dst_off = (j * 8) as i32;
                        self.code.extend_from_slice(&[0x49, 0x8B, 0x82]); // mov rax, [r10 + src_off]
                        self.code.extend_from_slice(&src_off.to_le_bytes());
                        self.code.extend_from_slice(&[0x48, 0x89, 0x84, 0x24]); // mov [rsp + dst_off], rax
                        self.code.extend_from_slice(&dst_off.to_le_bytes());
                    }
                    for i in 0..MAX_ARGS {
                        let src_off = ((args.len() - 1 - i) * 8) as i32;
                        match i {
                            0 => self.code.extend_from_slice(&[0x49, 0x8B, 0xBA]), // mov rdi, [r10 + disp32]
                            1 => self.code.extend_from_slice(&[0x49, 0x8B, 0xB2]), // mov rsi, [r10 + disp32]
                            2 => self.code.extend_from_slice(&[0x49, 0x8B, 0x92]), // mov rdx, [r10 + disp32]
                            3 => self.code.extend_from_slice(&[0x49, 0x8B, 0x8A]), // mov rcx, [r10 + disp32]
                            4 => self.code.extend_from_slice(&[0x4D, 0x8B, 0x82]), // mov r8,  [r10 + disp32]
                            _ => self.code.extend_from_slice(&[0x4D, 0x8B, 0x8A]), // mov r9,  [r10 + disp32]
                        }
                        self.code.extend_from_slice(&src_off.to_le_bytes());
                    }
                    self.code.push(0xE8); // call rel32
                    let pp = self.code.len();
                    self.code.extend_from_slice(&0i32.to_le_bytes());
                    self.code.extend_from_slice(&[0x48, 0x81, 0xC4]); // add rsp, total_cleanup
                    self.code.extend_from_slice(&(total_cleanup as u32).to_le_bytes());
                    pp
                };
                self.call_patches.push((patch_pos, callee.clone()));
                self.code.push(0x50); // push rax (return value)
                Ok(())
            }
            Expr::Not(inner) => {
                self.emit_expr(inner)?;
                self.code.push(0x58); // pop rax
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x94, 0xC0]); // sete al
                self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
                self.code.push(0x50);
                Ok(())
            }
            Expr::Binary { op: BinOp::And, left, right } => {
                self.emit_expr(left)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x84]);
                let jf = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                self.emit_expr(right)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x95, 0xC0]);
                self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
                self.code.push(0x50);
                self.code.push(0xE9);
                let jend = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                let false_pos = self.code.len();
                self.patch_rel32(jf, false_pos);
                self.code.extend_from_slice(&[0x48, 0x31, 0xC0, 0x50]);
                let end_pos = self.code.len();
                self.patch_rel32(jend, end_pos);
                Ok(())
            }
            Expr::Binary { op: BinOp::Or, left, right } => {
                self.emit_expr(left)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x85]);
                let jt = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                self.emit_expr(right)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x95, 0xC0]);
                self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
                self.code.push(0x50);
                self.code.push(0xE9);
                let jend = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                let true_pos = self.code.len();
                self.patch_rel32(jt, true_pos);
                self.code.extend_from_slice(&[0xB8, 0x01, 0x00, 0x00, 0x00, 0x50]);
                let end_pos = self.code.len();
                self.patch_rel32(jend, end_pos);
                Ok(())
            }
            Expr::Binary { op, left, right } => {
                self.emit_expr(left)?;
                self.emit_expr(right)?;
                self.code.push(0x59); // pop rcx (rhs)
                self.code.push(0x58); // pop rax (lhs)
                match op {
                    BinOp::Add => self.code.extend_from_slice(&[0x48, 0x01, 0xC8]),
                    BinOp::Sub => self.code.extend_from_slice(&[0x48, 0x29, 0xC8]),
                    BinOp::Mul => self.code.extend_from_slice(&[0x48, 0x0F, 0xAF, 0xC1]),
                    BinOp::Div => self.code.extend_from_slice(&[0x48, 0x99, 0x48, 0xF7, 0xF9]),
                    BinOp::Mod => {
                        self.code
                            .extend_from_slice(&[0x48, 0x99, 0x48, 0xF7, 0xF9, 0x48, 0x89, 0xD0]);
                    }
                    BinOp::BitAnd => self.code.extend_from_slice(&[0x48, 0x21, 0xC8]),
                    BinOp::BitOr => self.code.extend_from_slice(&[0x48, 0x09, 0xC8]),
                    BinOp::BitXor => self.code.extend_from_slice(&[0x48, 0x31, 0xC8]),
                    BinOp::Shl => self.code.extend_from_slice(&[0x48, 0xD3, 0xE0]),
                    BinOp::Shr => self.code.extend_from_slice(&[0x48, 0xD3, 0xF8]),
                    BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => {
                        self.code.extend_from_slice(&[0x48, 0x39, 0xC8]);
                        let setcc = match op {
                            BinOp::Eq => 0x94,
                            BinOp::NotEq => 0x95,
                            BinOp::Lt => 0x9C,
                            BinOp::Gt => 0x9F,
                            BinOp::LtEq => 0x9E,
                            BinOp::GtEq => 0x9D,
                            _ => unreachable!(),
                        };
                        self.code.extend_from_slice(&[0x0F, setcc, 0xC0]);
                        self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
                    }
                    other => {
                        return Err(format!("unsupported op {:?} in native x86_64 codegen", other));
                    }
                }
                self.code.push(0x50);
                Ok(())
            }
            other => Err(format!("unsupported expr {:?} in native x86_64 codegen", other)),
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Def { .. } => Ok(()), // emitted in second pass
            Stmt::Assign { name, value } => {
                self.emit_expr(value)?;
                let off = self.slot_offset(name)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x89, 0x85]); // mov [rbp + disp32], rax
                self.code.extend_from_slice(&off.to_le_bytes());
                Ok(())
            }
            Stmt::If { cond, then_body, else_body } => {
                self.emit_expr(cond)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x84]);
                let je_pos = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                for s in then_body {
                    self.emit_stmt(s)?;
                }
                self.code.push(0xE9);
                let jmp_end = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                let else_pos = self.code.len();
                self.patch_rel32(je_pos, else_pos);
                for s in else_body {
                    self.emit_stmt(s)?;
                }
                let end_pos = self.code.len();
                self.patch_rel32(jmp_end, end_pos);
                Ok(())
            }
            Stmt::While { cond, body } => {
                let loop_start = self.code.len();
                self.emit_expr(cond)?;
                self.code.push(0x58);
                self.code.extend_from_slice(&[0x48, 0x85, 0xC0]);
                self.code.extend_from_slice(&[0x0F, 0x84]);
                let je_pos = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                for s in body {
                    self.emit_stmt(s)?;
                }
                self.code.push(0xE9);
                let back_pos = self.code.len();
                self.code.extend_from_slice(&0i32.to_le_bytes());
                self.patch_rel32(back_pos, loop_start);
                let end_pos = self.code.len();
                self.patch_rel32(je_pos, end_pos);
                Ok(())
            }
            Stmt::Return(Some(expr)) => {
                self.emit_expr(expr)?;
                if self.in_fn {
                    self.code.push(0x58); // pop rax
                    self.code.extend_from_slice(&[0x48, 0x89, 0xEC, 0x5D, 0xC3]); // mov rsp, rbp; pop rbp; ret
                } else {
                    self.code.push(0x5F); // pop rdi
                    self.code.extend_from_slice(&[0xB8, 0x3C, 0x00, 0x00, 0x00, 0x0F, 0x05]);
                }
                Ok(())
            }
            Stmt::Return(None) => {
                if self.in_fn {
                    self.code.extend_from_slice(&[0x48, 0x31, 0xC0, 0x48, 0x89, 0xEC, 0x5D, 0xC3]);
                } else {
                    self.code.extend_from_slice(&[0x31, 0xFF, 0xB8, 0x3C, 0x00, 0x00, 0x00, 0x0F, 0x05]);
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
                self.code.push(0x58); // discard unused value
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn emit_function(&mut self, name: &str, params: &[String], body: &[Stmt]) -> Result<(), String> {
        if params.len() > MAX_CALL_ARGS {
            return Err(format!(
                "native x86_64 function '{}' supports up to {} params, got {}",
                name,
                MAX_CALL_ARGS,
                params.len()
            ));
        }
        let saved_locals = std::mem::take(&mut self.locals);
        let saved_slot = self.next_slot;
        self.next_slot = 0;
        self.in_fn = true;

        let fn_start = self.code.len();
        self.fn_offsets.insert(name.to_string(), fn_start);
        self.emit_prologue();
        for (i, p) in params.iter().enumerate() {
            let off = self.slot_offset(p)?;
            if i < MAX_ARGS {
                self.emit_store_arg_reg(i, off);
            } else {
                // SysV AMD64 stack-spilled arg[i] lives at [rbp + 16 + (i - 6) * 8]
                let stack_off = 16 + ((i - MAX_ARGS) as i32) * 8;
                self.code.extend_from_slice(&[0x48, 0x8B, 0x85]); // mov rax, [rbp + stack_off]
                self.code.extend_from_slice(&stack_off.to_le_bytes());
                self.code.extend_from_slice(&[0x48, 0x89, 0x85]); // mov [rbp + off], rax
                self.code.extend_from_slice(&off.to_le_bytes());
            }
        }
        for s in body {
            self.emit_stmt(s)?;
        }
        // Implicit return 0
        self.code.extend_from_slice(&[0x48, 0x31, 0xC0, 0x48, 0x89, 0xEC, 0x5D, 0xC3]);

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
    out.extend_from_slice(&0x3Eu16.to_le_bytes()); // EM_X86_64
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

/// Compiles Inquisition statements and functions directly to native x86_64 ELF64
/// machine code (System V AMD64 ABI, zero external assembler/linker/libc).
pub fn emit_program(stmts: &[Stmt], out_path: &str) -> io::Result<()> {
    let mut ctx = X64Ctx::new();
    ctx.emit_prologue();

    for stmt in stmts {
        ctx.emit_stmt(stmt)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    }
    // Default exit 0
    ctx.code.extend_from_slice(&[0x31, 0xFF, 0xB8, 0x3C, 0x00, 0x00, 0x00, 0x0F, 0x05]);

    for stmt in stmts {
        if let Stmt::Def { name, params, body } = stmt {
            ctx.emit_function(name, params, body)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
    }

    let calls = std::mem::take(&mut ctx.call_patches);
    for (patch_pos, callee) in calls {
        let target = *ctx.fn_offsets.get(&callee).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("undefined function '{}' in native x86_64 codegen", callee),
            )
        })?;
        ctx.patch_rel32(patch_pos, target);
    }

    let data_vaddr = BASE_VADDR + (ENTRY_OFFSET + ctx.code.len()) as u64;
    for (patch_pos, off) in ctx.str_patches {
        let addr = data_vaddr + off as u64;
        ctx.code[patch_pos..patch_pos + 8].copy_from_slice(&addr.to_le_bytes());
    }

    let total_size = (ENTRY_OFFSET + ctx.code.len() + ctx.data.len()) as u64;
    let mut file_bytes = Vec::with_capacity(total_size as usize);
    push_elf_header(&mut file_bytes, BASE_VADDR + ENTRY_OFFSET as u64, total_size);
    file_bytes.extend_from_slice(&ctx.code);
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
