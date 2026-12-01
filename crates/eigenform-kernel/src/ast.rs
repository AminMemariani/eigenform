//! Versioned expression representation produced by the parser.
//!
//! Numeric literals keep their exact source text so that every mode can parse them
//! directly (Exact: `0.1` is exactly 1/10; Arbitrary: digits parsed at working precision).

use crate::error::Span;

pub const AST_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    /// Matrix / operator product (order preserving, never reordered).
    Mul,
    /// Elementwise (Hadamard) product `.*`.
    EMul,
    Div,
    /// Elementwise division `./`.
    EDiv,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::EMul => ".*",
            BinOp::Div => "/",
            BinOp::EDiv => "./",
            BinOp::Pow => "^",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
    /// Binding power used both by the parser and the pretty printer.
    pub fn precedence(self) -> u8 {
        match self {
            BinOp::Or => 1,
            BinOp::And => 2,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 3,
            BinOp::Add | BinOp::Sub => 4,
            BinOp::Mul | BinOp::EMul | BinOp::Div | BinOp::EDiv => 5,
            BinOp::Pow => 7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    /// Numeric literal with its original source text (e.g. `0.1`, `1e-80`, `12345678901234567890`).
    Number(String),
    Str(String),
    Bool(bool),
    Null,
    Ident(String),
    List(Vec<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Arg>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String),
    Lambda(Vec<String>, Box<Expr>),
    Block(Vec<Stmt>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    /// `with_precision(n) { ... }`
    WithPrecision(Box<Expr>, Box<Expr>),
    /// `hold(expr)`: an unevaluated expression value.
    Hold(Box<Expr>),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Let(String, Expr),
    Assign(String, Expr),
    /// `fn name(params) => expr` / `fn name(params) { block }`
    FnDef(String, Vec<String>, Expr),
    For(String, Expr, Expr),
    While(Expr, Expr),
    Return(Option<Expr>),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

impl Expr {
    /// Pretty-print back to source syntax (used for held / symbolic values).
    pub fn to_source(&self) -> String {
        self.fmt_prec(0)
    }

    fn fmt_prec(&self, outer: u8) -> String {
        match &self.kind {
            ExprKind::Number(s) => s.clone(),
            ExprKind::Str(s) => format!("{:?}", s),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Null => "null".into(),
            ExprKind::Ident(s) => s.clone(),
            ExprKind::List(items) => {
                format!("[{}]", items.iter().map(|e| e.to_source()).collect::<Vec<_>>().join(", "))
            }
            ExprKind::Neg(e) => {
                let s = format!("-{}", e.fmt_prec(6));
                if outer > 5 { format!("({s})") } else { s }
            }
            ExprKind::Not(e) => format!("!{}", e.fmt_prec(6)),
            ExprKind::Binary(op, l, r) => {
                let p = op.precedence();
                let (lp, rp) = if *op == BinOp::Pow { (p + 1, p) } else { (p, p + 1) };
                let s = match op {
                    BinOp::Pow => format!("{}^{}", l.fmt_prec(lp), r.fmt_prec(rp)),
                    BinOp::Mul | BinOp::Div => format!("{}{}{}", l.fmt_prec(lp), op.symbol(), r.fmt_prec(rp)),
                    _ => format!("{} {} {}", l.fmt_prec(lp), op.symbol(), r.fmt_prec(rp)),
                };
                if p < outer { format!("({s})") } else { s }
            }
            ExprKind::Call(f, args) => format!(
                "{}({})",
                f.fmt_prec(8),
                args.iter()
                    .map(|a| match &a.name {
                        Some(n) => format!("{n} = {}", a.value.to_source()),
                        None => a.value.to_source(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            ExprKind::Index(e, i) => format!("{}[{}]", e.fmt_prec(8), i.to_source()),
            ExprKind::Field(e, n) => format!("{}.{}", e.fmt_prec(8), n),
            ExprKind::Lambda(ps, b) => format!("fn({}) => {}", ps.join(", "), b.to_source()),
            ExprKind::Block(_) => "{ … }".into(),
            ExprKind::If(c, t, e) => match e {
                Some(e) => format!("if {} {{ {} }} else {{ {} }}", c.to_source(), t.to_source(), e.to_source()),
                None => format!("if {} {{ {} }}", c.to_source(), t.to_source()),
            },
            ExprKind::WithPrecision(p, b) => format!("with_precision({}) {}", p.to_source(), b.to_source()),
            ExprKind::Hold(e) => format!("hold({})", e.to_source()),
        }
    }
}
