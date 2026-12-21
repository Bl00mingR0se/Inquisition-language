#[derive(Debug, Clone)]
pub enum Stmt {
    Def {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Assign {
        name: String,
        value: Expr,
    },
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Ident(String),
    Str(String),
    Num(f64),
    Bool(bool),
    None,
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    Add(Box<Expr>, Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
}
