use crate::ast::{BinOp, Expr, Stmt};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Map(BTreeMap<String, Value>),
    Str(String),
    Num(f64),
    Bool(bool),
    None,
    List(Vec<Value>),
    Bytes(Vec<u8>),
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
            Value::List(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.display()).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Bytes(b) => {
                let parts: Vec<String> = b.iter().map(|x| format!("{:02x}", x)).collect();
                format!("bytes({})", parts.join(" "))
            }
            Value::Map(m) => {
                let parts: Vec<String> = m.iter().map(|(k, v)| format!("{}: {}", k, v.display())).collect();
                format!("{{{}}}", parts.join(", "))
            }
            
        }
    }

    fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::None => false,
            Value::Num(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(items) => !items.is_empty(),
            Value::Bytes(b) => !b.is_empty(),
            Value::Map(m) => !m.is_empty(),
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

#[allow(dead_code)]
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
                Flow::Break => return Err("'stop' used outside a loop.".into()),
                Flow::Continue => return Err("'skip' used outside a loop.".into()),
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
            Stmt::IndexAssign { name, index, value } => {
                let idx_val = self.eval_expr(index, locals.as_deref())?;
                let new_val = self.eval_expr(value, locals.as_deref())?;
                let idx = match idx_val {
                    Value::Num(n) if n >= 0.0 && n.fract() == 0.0 => n as usize,
                    _ => return Err(format!("Index must be a non-negative integer, got '{}'.", idx_val.display())),
                };
                let slot = locals
                    .as_deref_mut()
                    .and_then(|l| l.get_mut(name))
                    .or_else(|| self.globals.get_mut(name))
                    .ok_or_else(|| format!("Undefined variable '{}'.", name))?;
                match slot {
                    Value::List(items) => {
                        if idx >= items.len() {
                            return Err(format!("List index {} out of bounds (len {}).", idx, items.len()));
                        }
                        items[idx] = new_val.clone();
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
                Ok(Flow::Next(new_val))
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
    pub(crate) fn eval_binop(op: BinOp, lv: Value, rv: Value) -> Result<Value, String> {
        match op {
            BinOp::Eq => Ok(Value::Bool(lv == rv)),
            BinOp::And => Ok(Value::Bool(lv.is_truthy() && rv.is_truthy())),
            BinOp::Or => Ok(Value::Bool(lv.is_truthy() || rv.is_truthy())),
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

    pub(crate) fn eval_builtin(name: &str, args: &[Value]) -> Result<Option<Value>, String> {
        let out = match name {
            "len" => {
                let n = match args.first() {
                    Some(Value::Str(s)) => s.chars().count(),
                    Some(Value::List(l)) => l.len(),
                    Some(Value::Bytes(b)) => b.len(),
                    Some(Value::Map(m)) => m.len(),
                    _ => return Err("len() expects a string, list, or bytes.".into()),
                };
                Value::Num(n as f64)
            }
            "bytes" => {
                let n = match args.first() {
                    Some(Value::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => *n as usize,
                    _ => return Err("bytes() expects a non-negative integer size.".into()),
                };
                Value::Bytes(vec![0u8; n])
            }
            "hex" => {
                let n = match args.first() {
                    Some(Value::Num(n)) => *n as u64,
                    _ => return Err("hex() expects a number.".into()),
                };
                Value::Str(format!("0x{:x}", n))
            }
            "u32_le" | "u32_be" => {
                let n = match args.first() {
                    Some(Value::Num(n)) if *n >= 0.0 => *n as u32,
                    _ => return Err(format!("{}() expects a non-negative integer.", name)),
                };
                let raw = if name == "u32_le" { n.to_le_bytes() } else { n.to_be_bytes() };
                Value::Bytes(raw.to_vec())
            }
            "read_u32_le" | "read_u32_be" => {
                let (b, off) = match (args.first(), args.get(1)) {
                    (Some(Value::Bytes(b)), Some(Value::Num(n))) if *n >= 0.0 && n.fract() == 0.0 => (b, *n as usize),
                    _ => return Err(format!("{}() expects (bytes, offset).", name)),
                };
                if off + 4 > b.len() {
                    return Err(format!("{}() out of bounds at offset {} (len {}).", name, off, b.len()));
                }
                let arr = [b[off], b[off + 1], b[off + 2], b[off + 3]];
                let val = if name == "read_u32_le" { u32::from_le_bytes(arr) } else { u32::from_be_bytes(arr) };
                Value::Num(val as f64)
            }
            "exists" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s,
                    _ => return Err("exists() expects a path string.".into()),
                };
                Value::Bool(Path::new(path).exists())
            }
            "file_size" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s,
                    _ => return Err("file_size() expects a path string.".into()),
                };
                let meta = fs::metadata(path)
                    .map_err(|e| format!("file_size('{}') failed: {}.", path, e))?;
                Value::Num(meta.len() as f64)
            }
            "read_slice" => {
                let (path, off, len) = match (args.first(), args.get(1), args.get(2)) {
                    (Some(Value::Str(p)), Some(Value::Num(o)), Some(Value::Num(l)))
                        if *o >= 0.0 && o.fract() == 0.0 && *l >= 0.0 && l.fract() == 0.0 =>
                    {
                        (p, *o as u64, *l as u64)
                    }
                    _ => return Err("read_slice() expects (path, offset, length).".into()),
                };
                let mut f = File::open(path)
                    .map_err(|e| format!("read_slice('{}') open failed: {}.", path, e))?;
                f.seek(SeekFrom::Start(off))
                    .map_err(|e| format!("read_slice('{}') seek failed: {}.", path, e))?;
                let mut buf = Vec::with_capacity(len.min(65_536) as usize);
                f.take(len)
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("read_slice('{}') read failed: {}.", path, e))?;
                Value::Bytes(buf)
            }
            "write_bytes" => {
                let (path, data) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(p)), Some(Value::Bytes(b))) => (p, b),
                    _ => return Err("write_bytes() expects (path, bytes).".into()),
                };
                let mut f = File::create(path)
                    .map_err(|e| format!("write_bytes('{}') create failed: {}.", path, e))?;
                f.write_all(data)
                    .map_err(|e| format!("write_bytes('{}') write failed: {}.", path, e))?;
                Value::None
            }
            "crc32" => {
                let data = match args.first() {
                    Some(Value::Bytes(b)) => b,
                    _ => return Err("crc32() expects bytes.".into()),
                };
                let mut crc: u32 = 0xFFFF_FFFF;
                for &byte in data {
                    crc ^= byte as u32;
                    for _ in 0..8 {
                        if crc & 1 != 0 {
                            crc = (crc >> 1) ^ 0xEDB8_8320;
                        } else {
                            crc >>= 1;
                        }
                    }
                }
                    Value::Num((!crc) as f64)
            }
            "sha256" => {
                let hex = match args.first() {
                    Some(Value::Bytes(b)) => crate::sha256::sha256_bytes(b),
                    Some(Value::Str(s)) => crate::sha256::sha256_bytes(s.as_bytes()),
                    _ => return Err("sha256() expects bytes or string.".into()),
                };
                Value::Str(hex)
            }
            "sha256_file" => {
                let path = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("sha256_file() expects a path string.".into()),
                };
                let hex = crate::sha256::sha256_file(path)
                    .map_err(|e| format!("sha256_file('{}') failed: {}.", path, e))?;
                Value::Str(hex)
            }
            "write_slice" => {
                let (path, off, data) = match (args.first(), args.get(1), args.get(2)) {
                    (Some(Value::Str(p)), Some(Value::Num(o)), Some(Value::Bytes(b)))
                        if *o >= 0.0 && o.fract() == 0.0 =>
                    {
                        (p, *o as u64, b)
                    }
                    _ => return Err("write_slice() expects (path, offset, bytes).".into()),
                };
                let mut f = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .open(path)
                    .map_err(|e| format!("write_slice('{}') open failed: {}.", path, e))?;
                f.seek(SeekFrom::Start(off))
                    .map_err(|e| format!("write_slice('{}') seek failed: {}.", path, e))?;
                f.write_all(data)
                    .map_err(|e| format!("write_slice('{}') write failed: {}.", path, e))?;
                Value::None
            }
            "append_bytes" => {
                let (path, data) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(p)), Some(Value::Bytes(b))) => (p, b),
                    _ => return Err("append_bytes() expects (path, bytes).".into()),
                };
                let mut f = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("append_bytes('{}') open failed: {}.", path, e))?;
                f.write_all(data)
                    .map_err(|e| format!("append_bytes('{}') write failed: {}.", path, e))?;
                Value::None
            }
            "copy_slice" => {
                let (src, src_off, dst, dst_off, len) = match (
                    args.first(),
                    args.get(1),
                    args.get(2),
                    args.get(3),
                    args.get(4),
                ) {
                    (
                        Some(Value::Str(s)),
                        Some(Value::Num(so)),
                        Some(Value::Str(d)),
                        Some(Value::Num(doff)),
                        Some(Value::Num(l)),
                    ) if *so >= 0.0
                        && so.fract() == 0.0
                        && *doff >= 0.0
                        && doff.fract() == 0.0
                        && *l >= 0.0
                        && l.fract() == 0.0 =>
                    {
                        (s, *so as u64, d, *doff as u64, *l as u64)
                    }
                    _ => return Err("copy_slice() expects (src, src_off, dst, dst_off, len).".into()),
                };
                let mut inp = File::open(src)
                    .map_err(|e| format!("copy_slice('{}') open src failed: {}.", src, e))?;
                inp.seek(SeekFrom::Start(src_off))
                    .map_err(|e| format!("copy_slice('{}') seek src failed: {}.", src, e))?;
                let mut out = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .open(dst)
                    .map_err(|e| format!("copy_slice('{}') open dst failed: {}.", dst, e))?;
                out.seek(SeekFrom::Start(dst_off))
                    .map_err(|e| format!("copy_slice('{}') seek dst failed: {}.", dst, e))?;
                let mut buf = vec![0u8; 65_536];
                let mut left = len;
                while left > 0 {
                    let want = left.min(buf.len() as u64) as usize;
                    let n = inp
                        .read(&mut buf[..want])
                        .map_err(|e| format!("copy_slice('{}') read failed: {}.", src, e))?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n])
                        .map_err(|e| format!("copy_slice('{}') write failed: {}.", dst, e))?;
                    left -= n as u64;
                }
                Value::Num((len - left) as f64)
            }
            "split" => {
                let (s, sep) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(s)), Some(Value::Str(sep))) => (s, sep),
                    _ => return Err("split() expects (str, sep).".into()),
                };
                Value::List(s.split(sep.as_str()).map(|p| Value::Str(p.to_string())).collect())
            }
            "join" => {
                let (items, sep) = match (args.first(), args.get(1)) {
                    (Some(Value::List(l)), Some(Value::Str(sep))) => (l, sep),
                    _ => return Err("join() expects (list, sep).".into()),
                };
                let parts: Vec<String> = items.iter().map(|v| v.display()).collect();
                Value::Str(parts.join(sep.as_str()))
            }
            "trim" => match args.first() {
                Some(Value::Str(s)) => Value::Str(s.trim().to_string()),
                _ => return Err("trim() expects a string.".into()),
            },
            "replace" => {
                let (s, from, to) = match (args.first(), args.get(1), args.get(2)) {
                    (Some(Value::Str(s)), Some(Value::Str(f)), Some(Value::Str(t))) => (s, f, t),
                    _ => return Err("replace() expects (str, from, to).".into()),
                };
                Value::Str(s.replace(from.as_str(), to.as_str()))
            }
            "starts_with" => match (args.first(), args.get(1)) {
                (Some(Value::Str(s)), Some(Value::Str(p))) => Value::Bool(s.starts_with(p.as_str())),
                _ => return Err("starts_with() expects (str, prefix).".into()),
            },
            "ends_with" => match (args.first(), args.get(1)) {
                (Some(Value::Str(s)), Some(Value::Str(p))) => Value::Bool(s.ends_with(p.as_str())),
                _ => return Err("ends_with() expects (str, suffix).".into()),
            },
            "contains" => match (args.first(), args.get(1)) {
                (Some(Value::Str(s)), Some(Value::Str(p))) => Value::Bool(s.contains(p.as_str())),
                _ => return Err("contains() expects (str, sub).".into()),
            },
            "dict" => Value::Map(BTreeMap::new()),
            "dict_set" => {
                let (mut m, k, v) = match (args.first(), args.get(1), args.get(2)) {
                    (Some(Value::Map(m)), Some(Value::Str(k)), Some(v)) => (m.clone(), k.clone(), v.clone()),
                    _ => return Err("dict_set() expects (dict, key_str, value).".into()),
                };
                m.insert(k, v);
                Value::Map(m)
            }
            "dict_get" => {
                let (m, k) = match (args.first(), args.get(1)) {
                    (Some(Value::Map(m)), Some(Value::Str(k))) => (m, k),
                    _ => return Err("dict_get() expects (dict, key_str[, default]).".into()),
                };
                m.get(k).cloned().unwrap_or_else(|| args.get(2).cloned().unwrap_or(Value::None))
            }
            "dict_has" => match (args.first(), args.get(1)) {
                (Some(Value::Map(m)), Some(Value::Str(k))) => Value::Bool(m.contains_key(k)),
                _ => return Err("dict_has() expects (dict, key_str).".into()),
            },
            "dict_keys" => match args.first() {
                Some(Value::Map(m)) => Value::List(m.keys().map(|k| Value::Str(k.clone())).collect()),
                _ => return Err("dict_keys() expects a dict.".into()),
            },
            "list_dir" => {
                let path = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("list_dir() expects a path string.".into()),
                };
                let mut entries = Vec::new();
                for entry in fs::read_dir(path)
                    .map_err(|e| format!("list_dir('{}') failed: {}.", path, e))?
                {
                    let entry = entry
                        .map_err(|e| format!("list_dir('{}') entry failed: {}.", path, e))?;
                    entries.push(entry.file_name().to_string_lossy().into_owned());
                }
                entries.sort();
                Value::List(entries.into_iter().map(Value::Str).collect())
            }
            "mkdir" => {
                let path = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("mkdir() expects a path string.".into()),
                };
                fs::create_dir_all(path)
                    .map_err(|e| format!("mkdir('{}') failed: {}.", path, e))?;
                Value::None
            }
            "remove" => {
                let path = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("remove() expects a path string.".into()),
                };
                let p = Path::new(path);
                if p.is_dir() {
                    fs::remove_dir_all(p)
                        .map_err(|e| format!("remove('{}') failed: {}.", path, e))?;
                } else if p.exists() {
                    fs::remove_file(p)
                        .map_err(|e| format!("remove('{}') failed: {}.", path, e))?;
                }
                Value::None
            }
            "rename" => {
                let (from, to) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(f)), Some(Value::Str(t))) => (f, t),
                    _ => return Err("rename() expects (from_path, to_path).".into()),
                };
                fs::rename(from, to)
                    .map_err(|e| format!("rename('{}', '{}') failed: {}.", from, to, e))?;
                Value::None
            }
            "env" => {
                let key = match args.first() {
                    Some(Value::Str(k)) => k,
                    _ => return Err("env() expects a variable name string.".into()),
                };
                match std::env::var(key) {
                    Ok(v) => Value::Str(v),
                    Err(_) => args.get(1).cloned().unwrap_or(Value::None),
                }
            }
            "exec" => {
                let prog = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("exec() expects (program, args_list).".into()),
                };
                let mut cmd = Command::new(prog);
                if let Some(Value::List(list)) = args.get(1) {
                    for item in list {
                        match item {
                            Value::Str(s) => {
                                cmd.arg(s);
                            }
                            _ => return Err("exec() args_list must contain only strings.".into()),
                        }
                    }
                }
                let status = cmd
                    .status()
                    .map_err(|e| format!("exec('{}') failed: {}.", prog, e))?;
                Value::Num(status.code().unwrap_or(-1) as f64)
            }
            "read_text" => {
                let path = match args.first() {
                    Some(Value::Str(p)) => p,
                    _ => return Err("read_text() expects a path string.".into()),
                };
                let s = fs::read_to_string(path)
                    .map_err(|e| format!("read_text('{}') failed: {}.", path, e))?;
                Value::Str(s)
            }
            "write_text" => {
                let (path, content) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(p)), Some(Value::Str(s))) => (p, s),
                    _ => return Err("write_text() expects (path, str).".into()),
                };
                fs::write(path, content)
                    .map_err(|e| format!("write_text('{}') failed: {}.", path, e))?;
                Value::None
            }
            "append_text" => {
                let (path, content) = match (args.first(), args.get(1)) {
                    (Some(Value::Str(p)), Some(Value::Str(s))) => (p, s),
                    _ => return Err("append_text() expects (path, str).".into()),
                };
                let mut f = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("append_text('{}') open failed: {}.", path, e))?;
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("append_text('{}') write failed: {}.", path, e))?;
                Value::None
            }
            _ => return Ok(None),
        };
        Ok(Some(out))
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
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item, locals)?);
                }
                Ok(Value::List(out))
            }
            Expr::Index { target, index } => {
                let tgt = self.eval_expr(target, locals)?;
                let idx_val = self.eval_expr(index, locals)?;
                let idx = match idx_val {
                    Value::Num(n) if n >= 0.0 && n.fract() == 0.0 => n as usize,
                    _ => return Err(format!("Index must be a non-negative integer, got '{}'.", idx_val.display())),
                };
                match tgt {
                    Value::List(items) => items.get(idx).cloned()
                        .ok_or_else(|| format!("List index {} out of bounds (len {}).", idx, items.len())),
                    Value::Bytes(b) => b.get(idx).map(|x| Value::Num(*x as f64))
                        .ok_or_else(|| format!("Byte index {} out of bounds (len {}).", idx, b.len())),
                    Value::Str(s) => s.chars().nth(idx).map(|c| Value::Str(c.to_string()))
                        .ok_or_else(|| format!("String index {} out of bounds (len {}).", idx, s.chars().count())),
                    other => Err(format!("Cannot index into '{}'.", other.display())),
                }
            }
            Expr::Not(inner) => {
                let v = self.eval_expr(inner, locals)?;
                Ok(Value::Bool(!v.is_truthy()))
            }
            Expr::Binary { op: BinOp::And, left, right } => {
                let lv = self.eval_expr(left, locals)?;
                if !lv.is_truthy() {
                    return Ok(Value::Bool(false));
                }
                let rv = self.eval_expr(right, locals)?;
                Ok(Value::Bool(rv.is_truthy()))
            }
            Expr::Binary { op: BinOp::Or, left, right } => {
                let lv = self.eval_expr(left, locals)?;
                if lv.is_truthy() {
                    return Ok(Value::Bool(true));
                }
                let rv = self.eval_expr(right, locals)?;
                Ok(Value::Bool(rv.is_truthy()))
            }
            Expr::Binary { op, left, right } => {
                let lv = self.eval_expr(left, locals)?;
                let rv = self.eval_expr(right, locals)?;
                Self::eval_binop(*op, lv, rv)
            }
            Expr::Call { callee, args } => {
                let mut ev = Vec::with_capacity(args.len());
                for arg in args {
                    ev.push(self.eval_expr(arg, locals)?);
                }
                if callee == "say" || callee == "show" || callee == "print" {
                    println!("{}", ev.iter().map(|v| v.display()).collect::<Vec<_>>().join(" "));
                    return Ok(Value::None);
                }
                if let Some(res) = Self::eval_builtin(callee, &ev)? {
                    return Ok(res);
                }
                let func = self.funcs.get(callee).cloned()
                    .ok_or_else(|| format!("Undefined function '{}'.", callee))?;
                if func.params.len() != ev.len() {
                    return Err(format!("Function '{}' expects {} arg(s), got {}.", callee, func.params.len(), ev.len()));
                }
                let mut fn_locals = HashMap::new();
                for (p, v) in func.params.iter().zip(ev.into_iter()) {
                    fn_locals.insert(p.clone(), v);
                }
                match self.exec_block(&func.body, Some(&mut fn_locals))? {
                    Flow::Next(v) | Flow::Return(v) => Ok(v),
                    Flow::Break => Err("'stop' used outside a loop.".into()),
                    Flow::Continue => Err("'skip' used outside a loop.".into()),
                }
            }
        }
    }
}
