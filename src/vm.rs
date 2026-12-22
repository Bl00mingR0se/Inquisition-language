use crate::ast::{BinOp, Expr, Stmt};
use crate::eval::{Evaluator, Value};
use std::collections::HashMap;

#[derive(Debug, Clone)]
enum Op {
    Const(Value),
    LoadGlobal(usize),
    StoreGlobal(usize),
    LoadLocal(usize),
    StoreLocal(usize),
    BuildList(usize),
    GetIndex,
    SetIndexGlobal(usize),
    SetIndexLocal(usize),
    Not,
    Binary(BinOp),
    Call { name: String, argc: usize },
    Jump(usize),
    JumpIfFalse(usize),
    JumpIfTrue(usize),
    Pop,
    Return,
    Halt,
}

#[derive(Debug, Clone)]
struct CompiledFn {
    arity: usize,
    locals: usize,
    code: Vec<Op>,
}

struct Compiler {
    globals: HashMap<String, usize>,
    next_global: usize,
    funcs: HashMap<String, CompiledFn>,
}

struct LoopCtx {
    start: usize,
    breaks: Vec<usize>,
}

impl Compiler {
    fn new() -> Self {
        Self {
            globals: HashMap::new(),
            next_global: 0,
            funcs: HashMap::new(),
        }
    }

    fn global_slot(&mut self, name: &str) -> usize {
        if let Some(&slot) = self.globals.get(name) {
            slot
        } else {
            let slot = self.next_global;
            self.next_global += 1;
            self.globals.insert(name.to_string(), slot);
            slot
        }
    }

    fn compile_program(&mut self, stmts: &[Stmt]) -> Result<Vec<Op>, String> {
        let mut code = Vec::new();
        let mut loops = Vec::new();
        for stmt in stmts {
            self.compile_stmt(stmt, &mut None, &mut code, &mut loops, false)?;
        }
        code.push(Op::Const(Value::None));
        code.push(Op::Halt);
        Ok(code)
    }
    fn compile_stmt(
        &mut self,
        stmt: &Stmt,
        locals: &mut Option<(HashMap<String, usize>, usize)>,
        code: &mut Vec<Op>,
        loops: &mut Vec<LoopCtx>,
        in_fn: bool,
    ) -> Result<(), String> {
        match stmt {
            Stmt::Def { name, params, body } => {
                if in_fn {
                    return Err("Nested functions are not supported.".into());
                }
                let mut fn_map = HashMap::new();
                for (i, p) in params.iter().enumerate() {
                    fn_map.insert(p.clone(), i);
                }
                let mut fn_locals = Some((fn_map, params.len()));
                let mut fn_code = Vec::new();
                let mut fn_loops = Vec::new();
                for s in body {
                    self.compile_stmt(s, &mut fn_locals, &mut fn_code, &mut fn_loops, true)?;
                }
                fn_code.push(Op::Const(Value::None));
                fn_code.push(Op::Return);
                let total_locals = fn_locals.unwrap().1;
                self.funcs.insert(
                    name.clone(),
                    CompiledFn { arity: params.len(), locals: total_locals, code: fn_code },
                );
            }
            Stmt::Assign { name, value } => {
                self.compile_expr(value, locals, code)?;
                if let Some((map, next)) = locals.as_mut() {
                    let slot = if let Some(&s) = map.get(name) {
                        s
                    } else {
                        let s = *next;
                        *next += 1;
                        map.insert(name.clone(), s);
                        s
                    };
                    code.push(Op::StoreLocal(slot));
                } else {
                    let slot = self.global_slot(name);
                    code.push(Op::StoreGlobal(slot));
                }
            }
            Stmt::IndexAssign { name, index, value } => {
                self.compile_expr(index, locals, code)?;
                self.compile_expr(value, locals, code)?;
                if let Some((map, _)) = locals.as_ref() {
                    if let Some(&slot) = map.get(name) {
                        code.push(Op::SetIndexLocal(slot));
                        return Ok(());
                    }
                }
                let slot = self.global_slot(name);
                code.push(Op::SetIndexGlobal(slot));
            }
            Stmt::Return(expr_opt) => {
                if let Some(e) = expr_opt {
                    self.compile_expr(e, locals, code)?;
                } else {
                    code.push(Op::Const(Value::None));
                }
                code.push(Op::Return);
            }
            Stmt::Break => {
                let patch = code.len();
                code.push(Op::Jump(0));
                if let Some(l) = loops.last_mut() {
                    l.breaks.push(patch);
                } else {
                    return Err("'stop' used outside a loop.".into());
                }
            }
            Stmt::Continue => {
                if let Some(l) = loops.last() {
                    code.push(Op::Jump(l.start));
                } else {
                    return Err("'skip' used outside a loop.".into());
                }
            }
            Stmt::If { cond, then_body, else_body } => {
                self.compile_expr(cond, locals, code)?;
                let jf = code.len();
                code.push(Op::JumpIfFalse(0));
                for s in then_body {
                    self.compile_stmt(s, locals, code, loops, in_fn)?;
                }
                let jend = code.len();
                code.push(Op::Jump(0));
                code[jf] = Op::JumpIfFalse(code.len());
                for s in else_body {
                    self.compile_stmt(s, locals, code, loops, in_fn)?;
                }
                code[jend] = Op::Jump(code.len());
            }
            Stmt::While { cond, body } => {
                let start = code.len();
                self.compile_expr(cond, locals, code)?;
                let jf = code.len();
                code.push(Op::JumpIfFalse(0));
                loops.push(LoopCtx { start, breaks: Vec::new() });
                for s in body {
                    self.compile_stmt(s, locals, code, loops, in_fn)?;
                }
                code.push(Op::Jump(start));
                let end = code.len();
                code[jf] = Op::JumpIfFalse(end);
                if let Some(l) = loops.pop() {
                    for b in l.breaks {
                        code[b] = Op::Jump(end);
                    }
                }
            }
            Stmt::Expr(e) => {
                self.compile_expr(e, locals, code)?;
                code.push(Op::Pop);
            }
        }
        Ok(())
    }
    fn compile_expr(
        &mut self,
        expr: &Expr,
        locals: &Option<(HashMap<String, usize>, usize)>,
        code: &mut Vec<Op>,
    ) -> Result<(), String> {
        match expr {
            Expr::Str(s) => code.push(Op::Const(Value::Str(s.clone()))),
            Expr::Num(n) => code.push(Op::Const(Value::Num(*n))),
            Expr::Bool(b) => code.push(Op::Const(Value::Bool(*b))),
            Expr::None => code.push(Op::Const(Value::None)),
            Expr::Ident(name) => {
                if let Some((map, _)) = locals.as_ref() {
                    if let Some(&slot) = map.get(name) {
                        code.push(Op::LoadLocal(slot));
                        return Ok(());
                    }
                }
                let slot = self.global_slot(name);
                code.push(Op::LoadGlobal(slot));
            }
            Expr::List(items) => {
                for item in items {
                    self.compile_expr(item, locals, code)?;
                }
                code.push(Op::BuildList(items.len()));
            }
            Expr::Index { target, index } => {
                self.compile_expr(target, locals, code)?;
                self.compile_expr(index, locals, code)?;
                code.push(Op::GetIndex);
            }
            Expr::Not(inner) => {
                self.compile_expr(inner, locals, code)?;
                code.push(Op::Not);
            }
            Expr::Binary { op: BinOp::And, left, right } => {
                self.compile_expr(left, locals, code)?;
                let jf = code.len();
                code.push(Op::JumpIfFalse(0));
                self.compile_expr(right, locals, code)?;
                let jend = code.len();
                code.push(Op::Jump(0));
                code[jf] = Op::JumpIfFalse(code.len());
                code.push(Op::Const(Value::Bool(false)));
                code[jend] = Op::Jump(code.len());
            }
            Expr::Binary { op: BinOp::Or, left, right } => {
                self.compile_expr(left, locals, code)?;
                let jt = code.len();
                code.push(Op::JumpIfTrue(0));
                self.compile_expr(right, locals, code)?;
                let jend = code.len();
                code.push(Op::Jump(0));
                code[jt] = Op::JumpIfTrue(code.len());
                code.push(Op::Const(Value::Bool(true)));
                code[jend] = Op::Jump(code.len());
            }
            Expr::Binary { op, left, right } => {
                self.compile_expr(left, locals, code)?;
                self.compile_expr(right, locals, code)?;
                code.push(Op::Binary(*op));
            }
            Expr::Call { callee, args } => {
                for arg in args {
                    self.compile_expr(arg, locals, code)?;
                }
                code.push(Op::Call { name: callee.clone(), argc: args.len() });
            }
        }
        Ok(())
    }
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::None => false,
        Value::Num(n) => *n != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::List(items) => !items.is_empty(),
        Value::Bytes(b) => !b.is_empty(),
        Value::Map(m) => !m.is_empty(),
    }
}

fn set_index(slot: &mut Value, idx_val: Value, new_val: Value) -> Result<(), String> {
    let idx = match idx_val {
        Value::Num(n) if n >= 0.0 && n.fract() == 0.0 => n as usize,
        _ => return Err(format!("Index must be a non-negative integer, got '{}'.", idx_val.display())),
    };
    match slot {
        Value::List(items) => {
            if idx >= items.len() {
                return Err(format!("List index {} out of bounds (len {}).", idx, items.len()));
            }
            items[idx] = new_val;
        }
        Value::Bytes(b) => {
            if idx >= b.len() {
                return Err(format!("Byte index {} out of bounds (len {}).", idx, b.len()));
            }
            let byte = match new_val {
                Value::Num(n) if (0.0..=255.0).contains(&n) && n.fract() == 0.0 => n as u8,
                _ => return Err(format!("Byte value must be 0..255, got '{}'.", new_val.display())),
            };
            b[idx] = byte;
        }
        other => return Err(format!("Cannot index-assign into '{}'.", other.display())),
    }
    Ok(())
}
fn exec(
    code: &[Op],
    funcs: &HashMap<String, CompiledFn>,
    globals: &mut [Value],
    locals: &mut [Value],
) -> Result<Value, String> {
    let mut stack: Vec<Value> = Vec::with_capacity(64);
    let mut ip = 0usize;
    while ip < code.len() {
        let op = &code[ip];
        ip += 1;
        match op {
            Op::Const(v) => stack.push(v.clone()),
            Op::LoadGlobal(s) => stack.push(globals[*s].clone()),
            Op::StoreGlobal(s) => globals[*s] = stack.pop().unwrap_or(Value::None),
            Op::LoadLocal(s) => stack.push(locals[*s].clone()),
            Op::StoreLocal(s) => locals[*s] = stack.pop().unwrap_or(Value::None),
            Op::BuildList(n) => {
                let start = stack.len().saturating_sub(*n);
                let items = stack.split_off(start);
                stack.push(Value::List(items));
            }
            Op::GetIndex => {
                let idx_val = stack.pop().unwrap_or(Value::None);
                let tgt = stack.pop().unwrap_or(Value::None);
                let idx = match idx_val {
                    Value::Num(n) if n >= 0.0 && n.fract() == 0.0 => n as usize,
                    _ => return Err(format!("Index must be a non-negative integer, got '{}'.", idx_val.display())),
                };
                let v = match tgt {
                    Value::List(items) => items.get(idx).cloned()
                        .ok_or_else(|| format!("List index {} out of bounds (len {}).", idx, items.len()))?,
                    Value::Bytes(b) => b.get(idx).map(|x| Value::Num(*x as f64))
                        .ok_or_else(|| format!("Byte index {} out of bounds (len {}).", idx, b.len()))?,
                    Value::Str(s) => s.chars().nth(idx).map(|c| Value::Str(c.to_string()))
                        .ok_or_else(|| format!("String index {} out of bounds (len {}).", idx, s.chars().count()))?,
                    other => return Err(format!("Cannot index into '{}'.", other.display())),
                };
                stack.push(v);
            }
            Op::SetIndexGlobal(s) => {
                let val = stack.pop().unwrap_or(Value::None);
                let idx = stack.pop().unwrap_or(Value::None);
                set_index(&mut globals[*s], idx, val)?;
            }
            Op::SetIndexLocal(s) => {
                let val = stack.pop().unwrap_or(Value::None);
                let idx = stack.pop().unwrap_or(Value::None);
                set_index(&mut locals[*s], idx, val)?;
            }
            Op::Not => {
                let v = stack.pop().unwrap_or(Value::None);
                stack.push(Value::Bool(!is_truthy(&v)));
            }
            Op::Binary(bin) => {
                let rv = stack.pop().unwrap_or(Value::None);
                let lv = stack.pop().unwrap_or(Value::None);
                stack.push(Evaluator::eval_binop(*bin, lv, rv)?);
            }
            Op::Call { name, argc } => {
                let start = stack.len().saturating_sub(*argc);
                let args = stack.split_off(start);
                if name == "say" || name == "show" || name == "print" {
                    println!("{}", args.iter().map(|v| v.display()).collect::<Vec<_>>().join(" "));
                    stack.push(Value::None);
                    continue;
                }
                if let Some(res) = Evaluator::eval_builtin(name, &args)? {
                    stack.push(res);
                    continue;
                }
                let f = funcs.get(name)
                    .ok_or_else(|| format!("Undefined function '{}'.", name))?;
                if f.arity != args.len() {
                    return Err(format!("Function '{}' expects {} arg(s), got {}.", name, f.arity, args.len()));
                }
                let mut fn_locals = vec![Value::None; f.locals];
                for (i, a) in args.into_iter().enumerate() {
                    fn_locals[i] = a;
                }
                let ret = exec(&f.code, funcs, globals, &mut fn_locals)?;
                stack.push(ret);
            }
            Op::Jump(target) => ip = *target,
            Op::JumpIfFalse(target) => {
                let cond = stack.pop().unwrap_or(Value::None);
                if !is_truthy(&cond) {
                    ip = *target;
                }
            }
            Op::JumpIfTrue(target) => {
                let cond = stack.pop().unwrap_or(Value::None);
                if is_truthy(&cond) {
                    ip = *target;
                }
            }
            Op::Pop => {
                stack.pop();
            }
            Op::Return | Op::Halt => {
                return Ok(stack.pop().unwrap_or(Value::None));
            }
        }
    }
    Ok(stack.pop().unwrap_or(Value::None))
}

pub fn run(stmts: &[Stmt]) -> Result<Value, String> {
    let mut compiler = Compiler::new();
    let code = compiler.compile_program(stmts)?;
    let mut globals = vec![Value::None; compiler.next_global];
    let mut locals = Vec::new();
    exec(&code, &compiler.funcs, &mut globals, &mut locals)
}
