use crate::ast::{Expr, Stmt};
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
            Value::Bool(b) => if *b { "True".into() } else { "False".into() },
            Value::None => "None".into(),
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
    Continue(Value),
    Return(Value),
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
                Flow::Continue(v) => last = v,
                Flow::Return(v) => return Ok(v),
            }
        }
        Ok(last)
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        locals: Option<&mut HashMap<String, Value>>,
    ) -> Result<Flow, String> {
        let mut last = Value::None;
        if let Some(local_map) = locals {
            for stmt in stmts {
                match self.exec_stmt(stmt, Some(&mut *local_map))? {
                    Flow::Continue(v) => last = v,
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                }
            }
        } else {
            for stmt in stmts {
                match self.exec_stmt(stmt, None)? {
                    Flow::Continue(v) => last = v,
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                }
            }
        }
        Ok(Flow::Continue(last))
    }

    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        locals: Option<&mut HashMap<String, Value>>,
    ) -> Result<Flow, String> {
        match stmt {
            Stmt::Def { name, params, body } => {
                self.funcs.insert(
                    name.clone(),
                    Function {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(Flow::Continue(Value::None))
            }
            Stmt::Assign { name, value } => {
                let v = match locals {
                    Some(l) => {
                        let val = self.eval_expr(value, Some(&*l))?;
                        l.insert(name.clone(), val.clone());
                        val
                    }
                    None => {
                        let val = self.eval_expr(value, None)?;
                        self.globals.insert(name.clone(), val.clone());
                        val
                    }
                };
                Ok(Flow::Continue(v))
            }
            Stmt::Return(expr_opt) => {
                let v = match expr_opt {
                    Some(e) => self.eval_expr(e, locals.as_deref())?,
                    None => Value::None,
                };
                Ok(Flow::Return(v))
            }
            Stmt::If { cond, then_body, else_body } => {
                let c = self.eval_expr(cond, locals.as_deref())?;
                if c.is_truthy() {
                    self.exec_block(then_body, locals)
                } else {
                    self.exec_block(else_body, locals)
                }
            }
            Stmt::Expr(e) => {
                let v = self.eval_expr(e, locals.as_deref())?;
                Ok(Flow::Continue(v))
            }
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
            Expr::Eq(a, b) => {
                let lv = self.eval_expr(a, locals)?;
                let rv = self.eval_expr(b, locals)?;
                Ok(Value::Bool(lv == rv))
            }
            Expr::Add(a, b) => {
                let lv = self.eval_expr(a, locals)?;
                let rv = self.eval_expr(b, locals)?;
                match (lv, rv) {
                    (Value::Num(x), Value::Num(y)) => Ok(Value::Num(x + y)),
                    (Value::Str(x), Value::Str(y)) => Ok(Value::Str(x + &y)),
                    (l, r) => Err(format!(
                        "Cannot add '{}' and '{}'.",
                        l.display(),
                        r.display()
                    )),
                }
            }
            Expr::Call { callee, args } => {
                let mut evaluated = Vec::with_capacity(args.len());
                for arg in args {
                    evaluated.push(self.eval_expr(arg, locals)?);
                }
                if callee == "print" {
                    let line = evaluated
                        .iter()
                        .map(|v| v.display())
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!("{}", line);
                    return Ok(Value::None);
                }
                let func = self
                    .funcs
                    .get(callee)
                    .cloned()
                    .ok_or_else(|| format!("Undefined function '{}'.", callee))?;
                if func.params.len() != evaluated.len() {
                    return Err(format!(
                        "Function '{}' expects {} arg(s), got {}.",
                        callee,
                        func.params.len(),
                        evaluated.len()
                    ));
                }
                let mut fn_locals = HashMap::new();
                for (p, v) in func.params.iter().zip(evaluated.into_iter()) {
                    fn_locals.insert(p.clone(), v);
                }
                match self.exec_block(&func.body, Some(&mut fn_locals))? {
                    Flow::Continue(v) | Flow::Return(v) => Ok(v),
                }
            }
        }
    }
}

