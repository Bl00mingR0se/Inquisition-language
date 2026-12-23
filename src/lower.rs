use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::ast::{BinOp, Expr, Stmt};
use crate::sha256::sha256_bytes;

pub const MAX_DEFER_RING: usize = 128; // fixed per-block cleanup cap (4 KiB class)
pub const MAX_MONO_INSTANCES: usize = 128; // Pillar 4 bounded generics cap
pub const GENERIC_CACHE_DIR: &str = ".inq_cache";

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
    pub ty: String,
    pub offset: usize,
    pub size: usize,
}

#[derive(Debug, Clone)]
pub struct StructLayout {
    pub name: String,
    pub fields: Vec<FieldInfo>,
    pub size: usize,
    pub align: usize,
}

#[derive(Debug, Clone)]
pub struct GenericTemplate {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
}

pub struct V08Ctx {
    pub mod_prefix: Vec<String>,
    pub structs: HashMap<String, StructLayout>,
    pub var_types: HashMap<String, String>,
    pub methods: HashMap<String, String>, // "method" -> "Type_method" (last registered) or exact "Type_method"
    pub ifaces: HashMap<String, Vec<String>>,
    pub defer_scopes: Vec<Vec<Stmt>>,
    pub generics: HashMap<String, GenericTemplate>,
    pub emitted_monos: HashMap<String, String>, // key "name<T1,T2>" -> mangled fn name
    pub extra_defs: Vec<Stmt>,
}

impl V08Ctx {
    pub fn new() -> Self {
        Self {
            mod_prefix: Vec::new(),
            structs: HashMap::new(),
            var_types: HashMap::new(),
            methods: HashMap::new(),
            ifaces: HashMap::new(),
            defer_scopes: vec![Vec::new()],
            generics: HashMap::new(),
            emitted_monos: HashMap::new(),
            extra_defs: Vec::new(),
        }
    }

    pub fn qualify(&self, name: &str) -> String {
        if self.mod_prefix.is_empty() {
            name.to_string()
        } else {
            format!("{}_{}", self.mod_prefix.join("_"), name)
        }
    }

    pub fn push_defer_scope(&mut self) {
        self.defer_scopes.push(Vec::new());
    }

    pub fn add_defer(&mut self, stmt: Stmt) -> Result<(), String> {
        if let Some(top) = self.defer_scopes.last_mut() {
            if top.len() >= MAX_DEFER_RING {
                return Err(format!(
                    "defer cleanup stack exceeded {} entries in block.",
                    MAX_DEFER_RING
                ));
            }
            top.push(stmt);
        }
        Ok(())
    }

    pub fn pop_defer_scope(&mut self) -> Vec<Stmt> {
        let mut items = self.defer_scopes.pop().unwrap_or_default();
        items.reverse(); // LIFO order
        items
    }

    pub fn peek_defer_lifo(&self) -> Vec<Stmt> {
        let mut items = self.defer_scopes.last().cloned().unwrap_or_default();
        items.reverse();
        items
    }

    pub fn type_size_align(&self, ty: &str) -> (usize, usize) {
        match ty {
            "u8" | "i8" | "byte" | "char" | "bool" => (1, 1),
            "u16" | "i16" => (2, 2),
            "u32" | "i32" | "f32" => (4, 4),
            "u64" | "i64" | "f64" | "int" | "ptr" | "str" => (8, 8),
            other => {
                if other.starts_with("iface_") || self.ifaces.contains_key(other) {
                    (16, 8) // 2-word fat pointer { data_ptr, vtable_ptr }
                } else if let Some(layout) = self.structs.get(other) {
                    (layout.size, layout.align)
                } else {
                    (8, 8)
                }
            }
        }
    }

    pub fn register_struct(&mut self, raw_name: &str, raw_fields: Vec<(String, String)>) -> Stmt {
        let name = self.qualify(raw_name);
        let mut offset = 0usize;
        let mut max_align = 1usize;
        let mut fields = Vec::with_capacity(raw_fields.len());

        for (fname, fty) in raw_fields {
            let (sz, al) = self.type_size_align(&fty);
            let rem = offset % al;
            if rem != 0 {
                offset += al - rem;
            }
            if al > max_align {
                max_align = al;
            }
            fields.push(FieldInfo {
                name: fname,
                ty: fty,
                offset,
                size: sz,
            });
            offset += sz;
        }
        let rem = offset % max_align;
        if rem != 0 {
            offset += max_align - rem;
        }

        let size = offset;
        let layout = StructLayout {
            name: name.clone(),
            fields,
            size,
            align: max_align,
        };
        self.structs.insert(name.clone(), layout);

        // Emit zero-overhead helper: fun <Name>_sizeof(): return <size>
        Stmt::Def {
            name: format!("{}_sizeof", name),
            params: Vec::new(),
            body: vec![Stmt::Return(Some(Expr::Num(size as f64)))],
        }
    }

    pub fn register_iface(&mut self, raw_name: &str, methods: Vec<String>) -> Stmt {
        let name = self.qualify(raw_name);
        self.ifaces.insert(name.clone(), methods.clone());
        // Emit 2-word fat-pointer slot count helper: fun <Name>_vtable_len(): return <len>
        Stmt::Def {
            name: format!("{}_vtable_len", name),
            params: Vec::new(),
            body: vec![Stmt::Return(Some(Expr::Num(methods.len() as f64)))],
        }
    }

    pub fn field_info(&self, target_name: &str, field_name: &str) -> Option<&FieldInfo> {
        if let Some(ty) = self.var_types.get(target_name) {
            if let Some(layout) = self.structs.get(ty) {
                return layout.fields.iter().find(|f| f.name == field_name);
            }
        }
        // Fallback: search registered structs when receiver type isn't annotated
        for layout in self.structs.values() {
            if let Some(f) = layout.fields.iter().find(|f| f.name == field_name) {
                return Some(f);
            }
        }
        None
    }

    pub fn lower_field_load(&self, target: Expr, field_name: &str) -> Expr {
        let target_ident = match &target {
            Expr::Ident(n) => Some(n.as_str()),
            _ => None,
        };
        let (off, sz) = if let Some(name) = target_ident {
            match self.field_info(name, field_name) {
                Some(f) => (f.offset, f.size),
                None => (0, 8),
            }
        } else {
            let mut found = (0usize, 8usize);
            for layout in self.structs.values() {
                if let Some(f) = layout.fields.iter().find(|f| f.name == field_name) {
                    found = (f.offset, f.size);
                    break;
                }
            }
            found
        };

        let addr = if off == 0 {
            target
        } else {
            Expr::Binary {
                op: BinOp::Add,
                left: Box::new(target),
                right: Box::new(Expr::Num(off as f64)),
            }
        };
        let loader = if sz == 1 { "load8" } else { "load64" };
        Expr::Call {
            callee: loader.to_string(),
            args: vec![addr],
        }
    }

    pub fn lower_field_store(&self, target_name: &str, field_name: &str, value: Expr) -> Stmt {
        let (off, sz) = match self.field_info(target_name, field_name) {
            Some(f) => (f.offset, f.size),
            None => (0, 8),
        };
        let base = Expr::Ident(target_name.to_string());
        let addr = if off == 0 {
            base
        } else {
            Expr::Binary {
                op: BinOp::Add,
                left: Box::new(base),
                right: Box::new(Expr::Num(off as f64)),
            }
        };
        let storer = if sz == 1 { "store8" } else { "store64" };
        Stmt::Expr(Expr::Call {
            callee: storer.to_string(),
            args: vec![addr, value],
        })
    }

    pub fn register_method(&mut self, type_name: &str, method: &str) -> String {
        let mangled = format!("{}_{}", self.qualify(type_name), method);
        self.methods.insert(format!("{}.{}", type_name, method), mangled.clone());
        self.methods.insert(method.to_string(), mangled.clone());
        mangled
    }

    pub fn resolve_method(&self, target: &Expr, method: &str) -> Option<String> {
        if let Expr::Ident(name) = target {
            if let Some(ty) = self.var_types.get(name) {
                let key = format!("{}.{}", ty, method);
                if let Some(m) = self.methods.get(&key) {
                    return Some(m.clone());
                }
            }
            let direct_key = format!("{}.{}", name, method);
            if let Some(m) = self.methods.get(&direct_key) {
                return Some(m.clone());
            }
        }
        self.methods.get(method).cloned()
    }

    pub fn register_generic(&mut self, tpl: GenericTemplate) {
        self.generics.insert(tpl.name.clone(), tpl);
    }

    pub fn instantiate_generic(
        &mut self,
        name: &str,
        type_args: &[String],
    ) -> Result<String, String> {
        let key = format!("{}<{}>", name, type_args.join(","));
        if let Some(existing) = self.emitted_monos.get(&key) {
            return Ok(existing.clone());
        }
        if self.emitted_monos.len() >= MAX_MONO_INSTANCES {
            return Err(format!(
                "bounded generic cap ({}) exceeded instantiating '{}'.",
                MAX_MONO_INSTANCES, key
            ));
        }
        let tpl = match self.generics.get(name) {
            Some(t) => t.clone(),
            None => {
                // Allow external/pre-mangled generic call without crashing
                return Ok(format!("{}_{}", name, type_args.join("_")));
            }
        };
        if tpl.type_params.len() != type_args.len() {
            return Err(format!(
                "generic '{}' expects {} type arg(s), got {}.",
                name,
                tpl.type_params.len(),
                type_args.len()
            ));
        }

        let digest = sha256_bytes(key.as_bytes());
        let short_hash = &digest[..12];
        let mangled = format!("{}_{}_{}", self.qualify(name), type_args.join("_"), short_hash);

        // Disk-cache specialization stamp (Pillar 4) so repeat compiles never re-expand
        let cache_dir = Path::new(GENERIC_CACHE_DIR);
        if fs::create_dir_all(cache_dir).is_ok() {
            let stamp = cache_dir.join(format!("{}.meta", short_hash));
            if !stamp.exists() {
                let meta = format!("key={}
mangled={}
sha256={}
", key, mangled, digest);
                let _ = fs::write(&stamp, meta);
            }
        }

        let def_stmt = Stmt::Def {
            name: mangled.clone(),
            params: tpl.params,
            body: tpl.body,
        };
        self.emitted_monos.insert(key, mangled.clone());
        self.extra_defs.push(def_stmt);
        Ok(mangled)
    }
}

/// Splice LIFO defer statements before every `return`, `break`, or `continue`
/// inside a single block's immediate statements (and recursively into nested `if`/`while`).
pub fn splice_defers_in_stmts(body: Vec<Stmt>, defers_lifo: &[Stmt]) -> Vec<Stmt> {
    if defers_lifo.is_empty() {
        return body;
    }
    let mut out = Vec::with_capacity(body.len() + defers_lifo.len());
    let mut ended = false;
    for stmt in body {
        match stmt {
            Stmt::Return(val) => {
                for d in defers_lifo {
                    out.push(d.clone());
                }
                out.push(Stmt::Return(val));
                ended = true;
            }
            Stmt::Break => {
                for d in defers_lifo {
                    out.push(d.clone());
                }
                out.push(Stmt::Break);
                ended = true;
            }
            Stmt::Continue => {
                for d in defers_lifo {
                    out.push(d.clone());
                }
                out.push(Stmt::Continue);
                ended = true;
            }
            Stmt::If { cond, then_body, else_body } => {
                out.push(Stmt::If {
                    cond,
                    then_body: splice_defers_in_stmts(then_body, defers_lifo),
                    else_body: splice_defers_in_stmts(else_body, defers_lifo),
                });
            }
            Stmt::While { cond, body: wbody } => {
                out.push(Stmt::While {
                    cond,
                    body: splice_defers_in_stmts(wbody, defers_lifo),
                });
            }
            other => out.push(other),
        }
    }
    if !ended {
        for d in defers_lifo {
            out.push(d.clone());
        }
    }
    out
}
