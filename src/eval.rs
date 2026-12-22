use crate::ast::{BinOp, Expr, Stmt};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
    None,
}

impl Value {
    pub fn display(&self) -> String {
        match self {
            Value::Str(s) => s.clone(),
            Value::Num(n) => {
                if n.fract() == 0.0 {
                    format!("{}", *n as i64)
                } else {
                    format!("{}", n)
                }
            }
            Value::Bool(b) => if *b { "true".into() } else { "false".into() },
            Value::None => "none".into(),
        }
    }


    fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::None => false,
            Value::Num(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
        }
    }
}

#[derive(Debug, Clone)]
struct Function {
    params: Vec<String>,
    body: Vec<Stmt>,
}

enum Flow {
    Next(Value),
    Return(Value),
    Break,
    Continue,
}

pub struct Evaluator {
    funcs: HashMap<String, Function>,
    globals: HashMap<String, Value>,
}

impl Evaluator {
    pub fn new() -> Self {
        Self {
            funcs: HashMap::new(),
            globals: HashMap::new(),
        }
    }

    pub fn run(&mut self, stmts: &[Stmt]) -> Result<Value, String> {
        let mut last = Value::None;
        for stmt in stmts {
            match self.exec_stmt(stmt, None)? {
                Flow::Next(v) => last = v,
                Flow::Return(v) => return Ok(v),
                Flow::Break => return Err("'break' used outside a loop.".into()),
                Flow::Continue => return Err("'continue' used outside a loop.".into()),
            }
        }
        Ok(last)
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        mut locals: Option<&mut HashMap<String, Value>>,
    ) -> Result<Flow, String> {
        let mut last = Value::None;
        for stmt in stmts {
            let flow = match locals.as_deref_mut() {
                Some(l) => self.exec_stmt(stmt, Some(l))?,
                None => self.exec_stmt(stmt, None)?,
            };
            match flow {
                Flow::Next(v) => last = v,
                other => return Ok(other),
            }
        }
        Ok(Flow::Next(last))
    }
    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        mut locals: Option<&mut HashMap<String, Value>>,
    ) -> Result<Flow, String> {
        match stmt {
            Stmt::Def { name, params, body } => {
                self.funcs.insert(
                    name.clone(),
                    Function { params: params.clone(), body: body.clone() },
                );
                Ok(Flow::Next(Value::None))
            }
            Stmt::Assign { name, value } => {
                let val = self.eval_expr(value, locals.as_deref())?;
                match locals {
                    Some(l) => { l.insert(name.clone(), val.clone()); }
                    None => { self.globals.insert(name.clone(), val.clone()); }
                }
                Ok(Flow::Next(val))
            }
            Stmt::Return(expr_opt) => {
                let v = match expr_opt {
                    Some(e) => self.eval_expr(e, locals.as_deref())?,
                    None => Value::None,
                };
                Ok(Flow::Return(v))
            }
            Stmt::Break => Ok(Flow::Break),
            Stmt::Continue => Ok(Flow::Continue),
            Stmt::If { cond, then_body, else_body } => {
                let c = self.eval_expr(cond, locals.as_deref())?;
                if c.is_truthy() {
                    self.exec_block(then_body, locals)
                } else {
                    self.exec_block(else_body, locals)
                }
            }
            Stmt::While { cond, body } => {
                while self.eval_expr(cond, locals.as_deref())?.is_truthy() {
                    let flow = match locals.as_deref_mut() {
                        Some(l) => self.exec_block(body, Some(l))?,
                        None => self.exec_block(body, None)?,
                    };
                    match flow {
                        Flow::Next(_) | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Next(Value::None))
            }
            Stmt::Expr(e) => Ok(Flow::Next(self.eval_expr(e, locals.as_deref())?)),
        }
    }

    fn eval_binop(op: BinOp, lv: Value, rv: Value) -> Result<Value, String> {
        match op {
            BinOp::Eq => Ok(Value::Bool(lv == rv)),
            BinOp::NotEq => Ok(Value::Bool(lv != rv)),
            BinOp::Add => match (lv, rv) {
                (Value::Num(x), Value::Num(y)) => Ok(Value::Num(x + y)),
                (Value::Str(x), Value::Str(y)) => Ok(Value::Str(x + &y)),
                (l, r) => Err(format!("Cannot add '{}' and '{}'.", l.display(), r.display())),
            },
            _ => match (lv, rv) {
                (Value::Num(x), Value::Num(y)) => match op {
                    BinOp::Sub => Ok(Value::Num(x - y)),
                    BinOp::Mul => Ok(Value::Num(x * y)),
                    BinOp::Div => {
                        if y == 0.0 { return Err("Division by zero.".into()); }
                        Ok(Value::Num(x / y))
                    }
                    BinOp::Mod => {
                        if y == 0.0 { return Err("Modulo by zero.".into()); }
                        Ok(Value::Num(x % y))
                    }
                    BinOp::BitAnd => Ok(Value::Num(((x as i64) & (y as i64)) as f64)),
                    BinOp::BitOr => Ok(Value::Num(((x as i64) | (y as i64)) as f64)),
                    BinOp::BitXor => Ok(Value::Num(((x as i64) ^ (y as i64)) as f64)),
                    BinOp::Shl => Ok(Value::Num(((x as i64) << (y as u32)) as f64)),
                    BinOp::Shr => Ok(Value::Num(((x as i64) >> (y as u32)) as f64)),
                    BinOp::Lt => Ok(Value::Bool(x < y)),
                    BinOp::Gt => Ok(Value::Bool(x > y)),
                    BinOp::LtEq => Ok(Value::Bool(x <= y)),
                    BinOp::GtEq => Ok(Value::Bool(x >= y)),
                    _ => unreachable!(),
                },
                (l, r) => Err(format!("Operator {:?} requires numbers, got '{}' and '{}'.", op, l.display(), r.display())),
            },
        }
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        locals: Option<&HashMap<String, Value>>,
    ) -> Result<Value, String> {
        match expr {
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Num(n) => Ok(Value::Num(*n)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::None => Ok(Value::None),
            Expr::Ident(name) => {
                if let Some(l) = locals {
                    if let Some(v) = l.get(name) {
                        return Ok(v.clone());
                    }
                }
                self.globals
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("Undefined variable '{}'.", name))
            }
            Expr::Binary { op, left, right } => {
                let lv = self.eval_expr(left, locals)?;
                let rv = self.eval_expr(right, locals)?;
                Self::eval_binop(*op, lv, rv)
            }
            Expr::Call { callee, args } => {
                let mut evaluated = Vec::with_capacity(args.len());
                for arg in args {
                    evaluated.push(self.eval_expr(arg, locals)?);
                }
                if callee == "say" || callee == "show" || callee == "print" {
                    let line = evaluated.iter().map(|v| v.display()).collect::<Vec<_>>().join(" ");
                    println!("{}", line);
                    return Ok(Value::None);
                }
                let func = self.funcs.get(callee).cloned()
                    .ok_or_else(|| format!("Undefined function '{}'.", callee))?;
                if func.params.len() != evaluated.len() {
                    return Err(format!("Function '{}' expects {} arg(s), got {}.", callee, func.params.len(), evaluated.len()));
                }
                let mut fn_locals = HashMap::new();
                for (p, v) in func.params.iter().zip(evaluated.into_iter()) {
                    fn_locals.insert(p.clone(), v);
                }
                match self.exec_block(&func.body, Some(&mut fn_locals))? {
                    Flow::Next(v) | Flow::Return(v) => Ok(v),
                    Flow::Break => Err("'break' used outside a loop.".into()),
                    Flow::Continue => Err("'continue' used outside a loop.".into()),
                }
            }
        }
    }
}
