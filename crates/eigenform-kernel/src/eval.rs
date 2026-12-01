//! Evaluator. Lexical scoping with closures; deterministic left-to-right evaluation;
//! bounded call depth; cooperative cancellation.

use crate::ast::*;
use crate::bigf::{decimal_to_rational, BigF};
use crate::error::{DiagKind, Diagnostic, KResult, Span};
use crate::linalg;
use crate::num::{Family, Num};
use crate::value::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const MAX_CALL_DEPTH: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Exact,
    Arbitrary,
    Fast,
}

pub fn cancelled() -> Diagnostic {
    Diagnostic::new(DiagKind::Cancelled, "calculation cancelled")
}

#[derive(Default)]
pub struct Scope {
    vars: HashMap<String, Value>,
    parent: Option<Rc<RefCell<Scope>>>,
}

impl Scope {
    pub fn child(parent: &Rc<RefCell<Scope>>) -> Rc<RefCell<Scope>> {
        Rc::new(RefCell::new(Scope { vars: HashMap::new(), parent: Some(parent.clone()) }))
    }
    fn get(&self, k: &str) -> Option<Value> {
        match self.vars.get(k) {
            Some(v) => Some(v.clone()),
            None => self.parent.as_ref().and_then(|p| p.borrow().get(k)),
        }
    }
    fn set_existing(&mut self, k: &str, v: Value) -> bool {
        if let Some(slot) = self.vars.get_mut(k) {
            *slot = v;
            return true;
        }
        match &self.parent {
            Some(p) => p.borrow_mut().set_existing(k, v),
            None => false,
        }
    }
    fn names(&self, out: &mut Vec<String>) {
        out.extend(self.vars.keys().cloned());
        if let Some(p) = &self.parent {
            p.borrow().names(out);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Output {
    Value {
        text: String,
        latex: String,
        #[serde(rename = "typeLabel")]
        type_label: String,
        value: Json,
    },
    Plot {
        plot: Json,
    },
    Text {
        text: String,
    },
}

pub(crate) enum Ctrl {
    Err(Diagnostic),
    Return(Value),
}
impl From<Diagnostic> for Ctrl {
    fn from(d: Diagnostic) -> Self {
        Ctrl::Err(d)
    }
}
pub(crate) type R<T> = Result<T, Ctrl>;

pub struct Interp {
    pub mode: Mode,
    pub prec: u32,
    pub digits: u32,
    pub outputs: Vec<Output>,
    pub cancel: Arc<AtomicBool>,
    depth: usize,
    steps: u64,
    pub global: Rc<RefCell<Scope>>,
}

fn sp<T>(r: KResult<T>, span: Span) -> R<T> {
    r.map_err(|d| Ctrl::Err(d.with_span(span)))
}

pub const BUILTINS: &[&str] = &[
    "display", "print", "show", "bigfloat", "N", "fast", "exact", "sqrt", "exp", "log", "ln", "sin", "cos", "tan", "abs", "conj", "re", "im",
    "sort", "len", "range", "sum", "map", "fold", "filter", "append", "reverse", "transpose", "dagger", "adjoint", "trace", "det", "inv",
    "inverse", "solve", "kron", "tensor", "identity", "zeros", "eigh", "eigvalsh", "norm", "shape", "ket", "bra", "inner", "outer", "expect",
    "commutator", "normalize", "partial_trace", "density", "scatter", "line", "plot", "record", "substitute", "evaluate", "precision", "type",
];

impl Interp {
    pub fn new(mode: Mode, prec: u32, digits: u32, cancel: Arc<AtomicBool>) -> Self {
        Self::with_scope(mode, prec, digits, cancel, Rc::new(RefCell::new(Scope::default())))
    }

    /// Interpreter sharing a session-wide global scope (notebook kernels).
    pub fn with_scope(mode: Mode, prec: u32, digits: u32, cancel: Arc<AtomicBool>, global: Rc<RefCell<Scope>>) -> Self {
        Interp { mode, prec, digits, outputs: vec![], cancel, depth: 0, steps: 0, global }
    }

    pub fn run(&mut self, prog: &Program) -> KResult<Value> {
        let env = self.global.clone();
        match self.stmts(&prog.stmts, &env) {
            Ok(v) => Ok(v),
            Err(Ctrl::Return(v)) => Ok(v),
            Err(Ctrl::Err(d)) => Err(d),
        }
    }

    pub fn emit_value(&mut self, v: &Value) {
        match v {
            Value::Plot(p) => self.outputs.push(Output::Plot { plot: plot_json(p) }),
            Value::Null => {}
            v => self.outputs.push(Output::Value { text: v.display(self.digits), latex: v.latex(self.digits), type_label: v.type_label(), value: v.tagged() }),
        }
    }

    fn tick(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps & 255 == 0 && self.cancel.load(Ordering::Relaxed) {
            return Err(cancelled().into());
        }
        Ok(())
    }

    fn stmts(&mut self, stmts: &[Stmt], env: &Rc<RefCell<Scope>>) -> R<Value> {
        let mut last = Value::Null;
        for s in stmts {
            last = self.stmt(s, env)?;
        }
        Ok(last)
    }

    fn stmt(&mut self, s: &Stmt, env: &Rc<RefCell<Scope>>) -> R<Value> {
        self.tick()?;
        match &s.kind {
            StmtKind::Let(name, e) => {
                let v = self.eval(e, env)?;
                env.borrow_mut().vars.insert(name.clone(), v);
                Ok(Value::Null)
            }
            StmtKind::Assign(name, e) => {
                let v = self.eval(e, env)?;
                if !env.borrow_mut().set_existing(name, v) {
                    return Err(Diagnostic::eval(format!("cannot assign to undefined variable '{name}'")).with_span(s.span).with_hint(format!("declare it first: let {name} = …")).into());
                }
                Ok(Value::Null)
            }
            StmtKind::FnDef(name, params, body) => {
                let f = Value::Func(Rc::new(Closure { name: Some(name.clone()), params: params.clone(), body: body.clone(), env: env.clone() }));
                env.borrow_mut().vars.insert(name.clone(), f);
                Ok(Value::Null)
            }
            StmtKind::For(var, iter, body) => {
                let it = self.eval(iter, env)?;
                let items: Vec<Value> = match it {
                    Value::List(l) => l.as_ref().clone(),
                    Value::Matrix(m) => (0..m.rows).map(|r| row_list(&m, r)).collect(),
                    other => return Err(Diagnostic::eval(format!("cannot iterate over a {}", other.type_name())).with_span(iter.span).with_hint("use range(n) or a list").into()),
                };
                for item in items {
                    self.tick()?;
                    let scope = Scope::child(env);
                    scope.borrow_mut().vars.insert(var.clone(), item);
                    self.eval(body, &scope)?;
                }
                Ok(Value::Null)
            }
            StmtKind::While(cond, body) => {
                loop {
                    self.tick()?;
                    let c = self.eval(cond, env)?;
                    if !sp(c.truthy(), cond.span)? {
                        break;
                    }
                    self.eval(body, env)?;
                }
                Ok(Value::Null)
            }
            StmtKind::Return(e) => {
                let v = match e {
                    Some(e) => self.eval(e, env)?,
                    None => Value::Null,
                };
                Err(Ctrl::Return(v))
            }
            StmtKind::Expr(e) => self.eval(e, env),
        }
    }

    fn lit_number(&self, text: &str, span: Span) -> R<Value> {
        let is_int = text.chars().all(|c| c.is_ascii_digit());
        let n = match self.mode {
            Mode::Fast => Num::F(text.parse::<f64>().map_err(|_| Diagnostic::eval("bad number").with_span(span))?),
            Mode::Exact => Num::rational(decimal_to_rational(text).ok_or_else(|| Diagnostic::limit(format!("literal {text} is outside the exact range")).with_span(span))?),
            Mode::Arbitrary if is_int => Num::rational(decimal_to_rational(text).unwrap()),
            Mode::Arbitrary => Num::Big(sp(BigF::parse(text, self.prec), span)?),
        };
        Ok(Value::Num(n))
    }

    fn lookup(&self, name: &str, env: &Rc<RefCell<Scope>>, span: Span) -> R<Value> {
        if let Some(v) = env.borrow().get(name) {
            return Ok(v);
        }
        match name {
            "i" => return Ok(Value::Num(if self.mode == Mode::Fast { Num::C(0.0, 1.0) } else { Num::i() })),
            "pi" => {
                return Ok(match self.mode {
                    Mode::Exact => Value::Sym(Rc::new(Expr { kind: ExprKind::Ident("pi".into()), span })),
                    Mode::Arbitrary => Value::Num(Num::Big(BigF::pi(self.prec))),
                    Mode::Fast => Value::Num(Num::F(std::f64::consts::PI)),
                })
            }
            _ => {}
        }
        if BUILTINS.contains(&name) {
            return Ok(Value::Builtin(Rc::from(name)));
        }
        let mut names = Vec::new();
        env.borrow().names(&mut names);
        names.extend(BUILTINS.iter().map(|s| s.to_string()));
        let best = names.iter().map(|n| (levenshtein(n, name), n)).filter(|(d, _)| *d <= 2).min();
        let mut d = Diagnostic::eval(format!("'{name}' is not defined")).with_span(span);
        d = match best {
            Some((_, n)) => d.with_hint(format!("did you mean '{n}'?")),
            None => d.with_hint(format!("define it with: let {name} = …")),
        };
        Err(d.into())
    }

    pub(crate) fn eval(&mut self, e: &Expr, env: &Rc<RefCell<Scope>>) -> R<Value> {
        self.tick()?;
        match &e.kind {
            ExprKind::Number(t) => self.lit_number(t, e.span),
            ExprKind::Str(s) => Ok(Value::str(s)),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Null => Ok(Value::Null),
            ExprKind::Ident(n) => self.lookup(n, env, e.span),
            ExprKind::List(items) => {
                let vals = items.iter().map(|x| self.eval(x, env)).collect::<R<Vec<_>>>()?;
                Ok(list_or_matrix(vals))
            }
            ExprKind::Neg(x) => {
                let v = self.eval(x, env)?;
                sp(self.binop(BinOp::Mul, &Value::int(-1), &v), e.span)
            }
            ExprKind::Not(x) => {
                let v = self.eval(x, env)?;
                Ok(Value::Bool(!sp(v.truthy(), x.span)?))
            }
            ExprKind::Binary(BinOp::And, l, r) => {
                let a = self.eval(l, env)?;
                if !sp(a.truthy(), l.span)? {
                    return Ok(Value::Bool(false));
                }
                let b = self.eval(r, env)?;
                Ok(Value::Bool(sp(b.truthy(), r.span)?))
            }
            ExprKind::Binary(BinOp::Or, l, r) => {
                let a = self.eval(l, env)?;
                if sp(a.truthy(), l.span)? {
                    return Ok(Value::Bool(true));
                }
                let b = self.eval(r, env)?;
                Ok(Value::Bool(sp(b.truthy(), r.span)?))
            }
            ExprKind::Binary(op, l, r) => {
                let a = self.eval(l, env)?;
                let b = self.eval(r, env)?;
                sp(self.binop(*op, &a, &b), e.span)
            }
            ExprKind::Call(f, args) => self.call_expr(f, args, e.span, env),
            ExprKind::Index(x, i) => {
                let v = self.eval(x, env)?;
                let idx = self.eval(i, env)?;
                sp(index(&v, &idx), e.span)
            }
            ExprKind::Field(x, name) => {
                let v = self.eval(x, env)?;
                v.field(name).ok_or_else(|| {
                    let fields = match &v {
                        Value::Record(fs) => fs.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>().join(", "),
                        _ => String::new(),
                    };
                    Ctrl::Err(Diagnostic::eval(format!("a {} has no field '{name}'", v.type_name())).with_span(e.span).with_hint(if fields.is_empty() { "fields exist only on records".into() } else { format!("available fields: {fields}") }))
                })
            }
            ExprKind::Lambda(params, body) => Ok(Value::Func(Rc::new(Closure { name: None, params: params.clone(), body: (**body).clone(), env: env.clone() }))),
            ExprKind::Block(stmts) => {
                let scope = Scope::child(env);
                self.stmts(stmts, &scope)
            }
            ExprKind::If(c, t, el) => {
                let cv = self.eval(c, env)?;
                if sp(cv.truthy(), c.span)? {
                    self.eval(t, env)
                } else if let Some(el) = el {
                    self.eval(el, env)
                } else {
                    Ok(Value::Null)
                }
            }
            ExprKind::WithPrecision(p, body) => {
                let pv = self.eval(p, env)?;
                let digits = sp(pv.as_num(), p.span)?.as_i64().filter(|d| *d >= 1 && *d <= crate::bigf::MAX_PRECISION as i64).ok_or_else(|| {
                    Diagnostic::eval(format!("precision must be an integer between 1 and {}", crate::bigf::MAX_PRECISION)).with_span(p.span)
                })?;
                let (om, op) = (self.mode, self.prec);
                self.mode = Mode::Arbitrary;
                self.prec = digits as u32;
                let r = self.eval(body, env);
                self.mode = om;
                self.prec = op;
                r
            }
            ExprKind::Hold(x) => Ok(Value::Sym(Rc::new((**x).clone()))),
        }
    }

    // ------------------------------------------------------------------ operators

    pub fn binop(&mut self, op: BinOp, a: &Value, b: &Value) -> KResult<Value> {
        use BinOp::*;
        use Value as V;
        match (op, a, b) {
            (Eq, _, _) => return Ok(V::Bool(values_equal(a, b)?)),
            (Ne, _, _) => return Ok(V::Bool(!values_equal(a, b)?)),
            (Lt | Le | Gt | Ge, V::Num(x), V::Num(y)) => {
                let o = x.cmp_real(y)?;
                return Ok(V::Bool(match op {
                    Lt => o.is_lt(),
                    Le => o.is_le(),
                    Gt => o.is_gt(),
                    _ => o.is_ge(),
                }));
            }
            (Add, V::Str(x), V::Str(y)) => return Ok(V::str(&format!("{x}{y}"))),
            _ => {}
        }
        match (a, b) {
            (V::Num(x), V::Num(y)) => self.num_op(op, x, y),
            (V::Sym(_), V::Num(_) | V::Sym(_)) | (V::Num(_), V::Sym(_)) => Ok(V::Sym(Rc::new(bin_expr(op, value_to_expr(a)?, value_to_expr(b)?)))),
            (V::Matrix(x), V::Matrix(y)) => match op {
                Add => Ok(V::Matrix(Rc::new(linalg::elementwise(x, y, "+", |p, q| p.add(q))?))),
                Sub => Ok(V::Matrix(Rc::new(linalg::elementwise(x, y, "-", |p, q| p.sub(q))?))),
                Mul => Ok(V::Matrix(Rc::new(linalg::matmul(x, y, &self.cancel)?))),
                EMul => Ok(V::Matrix(Rc::new(linalg::elementwise(x, y, ".*", |p, q| p.mul(q))?))),
                EDiv => Ok(V::Matrix(Rc::new(linalg::elementwise(x, y, "./", div_num)?))),
                Div => Err(Diagnostic::eval("matrix division is ambiguous").with_hint("use solve(A, B) for A⁻¹B, or ./ for elementwise division")),
                _ => Err(bad_op(op, a, b)),
            },
            (V::Matrix(m), V::Num(s)) | (V::Num(s), V::Matrix(m)) if matches!(op, Mul | EMul) => {
                let left = matches!(a, V::Num(_));
                Ok(V::Matrix(Rc::new(linalg::map(m, |x| if left { s.mul(x) } else { x.mul(s) })?)))
            }
            (V::Matrix(m), V::Num(s)) if matches!(op, Div | EDiv) => Ok(V::Matrix(Rc::new(linalg::map(m, |x| div_num(x, s))?))),
            (V::Matrix(m), V::Num(n)) if op == Pow => {
                let k = n.as_i64().ok_or_else(|| Diagnostic::unsupported("matrix powers need an integer exponent"))?;
                matrix_pow(m, k, &self.cancel).map(|m| V::Matrix(Rc::new(m)))
            }
            (V::Matrix(m), V::List(v)) if op == Mul => {
                let col = list_to_col(v)?;
                let r = linalg::matmul(m, &col, &self.cancel)?;
                Ok(V::List(Rc::new(r.data.into_iter().map(V::Num).collect())))
            }
            (V::List(v), V::Matrix(m)) if op == Mul => {
                let row = Matrix::new(1, v.len(), list_nums(v)?);
                let r = linalg::matmul(&row, m, &self.cancel)?;
                Ok(V::List(Rc::new(r.data.into_iter().map(V::Num).collect())))
            }
            (V::List(x), V::List(y)) => {
                if op == Mul {
                    return Err(Diagnostic::eval("'*' between two vectors is ambiguous").with_hint("use inner(a, b) for ⟨a|b⟩, outer(a, b) for |a⟩⟨b|, or .* for elementwise"));
                }
                if !matches!(op, Add | Sub | EMul | EDiv | Pow) {
                    return Err(bad_op(op, a, b));
                }
                if x.len() != y.len() {
                    return Err(Diagnostic::eval(format!("length mismatch: {} and {}", x.len(), y.len())));
                }
                let op2 = match op {
                    EMul => Mul,
                    EDiv => Div,
                    o => o,
                };
                let r = x.iter().zip(y.iter()).map(|(p, q)| self.binop(op2, p, q)).collect::<KResult<Vec<_>>>()?;
                Ok(V::List(Rc::new(r)))
            }
            (V::List(x), s @ (V::Num(_) | V::Sym(_))) => {
                let op2 = match op {
                    EMul => Mul,
                    EDiv => Div,
                    o => o,
                };
                if matches!(op2, Add | Sub) {
                    return Err(Diagnostic::eval("adding a scalar to a vector is not defined").with_hint("map(fn(v) => v + c, list) states the intent explicitly"));
                }
                let r = x.iter().map(|p| self.binop(op2, p, s)).collect::<KResult<Vec<_>>>()?;
                Ok(V::List(Rc::new(r)))
            }
            (s @ (V::Num(_) | V::Sym(_)), V::List(x)) if matches!(op, Mul | EMul) => {
                let r = x.iter().map(|p| self.binop(Mul, s, p)).collect::<KResult<Vec<_>>>()?;
                Ok(V::List(Rc::new(r)))
            }
            _ => Err(bad_op(op, a, b)),
        }
    }

    fn num_op(&mut self, op: BinOp, x: &Num, y: &Num) -> KResult<Value> {
        use BinOp::*;
        let sym = || -> KResult<Value> { Ok(Value::Sym(Rc::new(bin_expr(op, num_expr(x)?, num_expr(y)?)))) };
        Ok(Value::Num(match op {
            Add => x.add(y)?,
            Sub => x.sub(y)?,
            Mul | EMul => x.mul(y)?,
            Div | EDiv => match x.div(y)? {
                Some(n) => n,
                None => return sym(),
            },
            Pow => match x.pow(y)? {
                Some(n) => n,
                None => return sym(),
            },
            _ => return Err(Diagnostic::eval(format!("operator {} is not defined for numbers", op.symbol()))),
        }))
    }

    // ------------------------------------------------------------------ calls

    fn call_expr(&mut self, f: &Expr, args: &[Arg], span: Span, env: &Rc<RefCell<Scope>>) -> R<Value> {
        let callee = self.eval(f, env)?;
        // ket(00): keep the literal digits as a bit string
        let mut vals = Vec::with_capacity(args.len());
        let mut kw: Vec<(String, Value)> = Vec::new();
        for a in args {
            let v = match (&callee, &a.value.kind) {
                (Value::Builtin(n), ExprKind::Number(t)) if (n.as_ref() == "ket" || n.as_ref() == "bra") && t.chars().all(|c| c.is_ascii_digit()) => Value::str(t),
                _ => self.eval(&a.value, env)?,
            };
            match &a.name {
                Some(n) => kw.push((n.clone(), v)),
                None => vals.push(v),
            }
        }
        self.apply(&callee, vals, kw, span, Some(args))
    }

    pub(crate) fn apply(&mut self, callee: &Value, args: Vec<Value>, kw: Vec<(String, Value)>, span: Span, arg_exprs: Option<&[Arg]>) -> R<Value> {
        match callee {
            Value::Func(c) => {
                if !kw.is_empty() {
                    return Err(Diagnostic::eval("user functions take positional arguments only").with_span(span).into());
                }
                if args.len() != c.params.len() {
                    return Err(Diagnostic::eval(format!("{} expects {} argument(s), got {}", c.name.as_deref().unwrap_or("function"), c.params.len(), args.len())).with_span(span).into());
                }
                if self.depth >= MAX_CALL_DEPTH {
                    return Err(Diagnostic::limit(format!("call depth exceeded {MAX_CALL_DEPTH}")).with_span(span).with_hint("check for unbounded recursion or rewrite it as a loop").into());
                }
                let scope = Scope::child(&c.env);
                for (p, v) in c.params.iter().zip(args) {
                    scope.borrow_mut().vars.insert(p.clone(), v);
                }
                self.depth += 1;
                let r = self.eval(&c.body, &scope);
                self.depth -= 1;
                match r {
                    Err(Ctrl::Return(v)) => Ok(v),
                    other => other,
                }
            }
            Value::Builtin(name) => {
                let r = crate::builtins::call(self, name, args, kw, span, arg_exprs);
                r.map_err(|c| match c {
                    Ctrl::Err(d) => Ctrl::Err(d.with_span(span)),
                    o => o,
                })
            }
            other => Err(Diagnostic::eval(format!("a {} is not callable", other.type_name())).with_span(span).into()),
        }
    }

    /// Call a function value from builtins (map/fold/plot).
    pub fn call_value(&mut self, f: &Value, args: Vec<Value>, span: Span) -> KResult<Value> {
        match self.apply(f, args, vec![], span, None) {
            Ok(v) => Ok(v),
            Err(Ctrl::Return(v)) => Ok(v),
            Err(Ctrl::Err(d)) => Err(d),
        }
    }

    /// Evaluate a held expression in the current global scope (used by N / evaluate).
    pub fn eval_held(&mut self, e: &Expr) -> KResult<Value> {
        let env = self.global.clone();
        match self.eval(e, &env) {
            Ok(v) | Err(Ctrl::Return(v)) => Ok(v),
            Err(Ctrl::Err(d)) => Err(d),
        }
    }
}

// ---------------------------------------------------------------------- helpers

pub fn div_num(x: &Num, y: &Num) -> KResult<Num> {
    x.div(y)?.ok_or_else(|| Diagnostic::unsupported("exact quotient has no closed form here").with_hint("use N(…) for a numerical value"))
}

fn bad_op(op: BinOp, a: &Value, b: &Value) -> Diagnostic {
    Diagnostic::eval(format!("operator {} is not defined for {} and {}", op.symbol(), a.type_name(), b.type_name()))
}

fn bin_expr(op: BinOp, a: Expr, b: Expr) -> Expr {
    let span = a.span.join(b.span);
    Expr { kind: ExprKind::Binary(op, Box::new(a), Box::new(b)), span }
}

pub fn num_expr(n: &Num) -> KResult<Expr> {
    let src = match n {
        Num::Exact(s) => s.to_text(),
        Num::Big(b) => format!("bigfloat(\"{}\")", b.canonical()),
        other => other.display(17),
    };
    let p = crate::parser::parse(&src)?;
    match p.stmts.into_iter().next().map(|s| s.kind) {
        Some(StmtKind::Expr(e)) => Ok(e),
        _ => Err(Diagnostic::eval("cannot represent value as an expression")),
    }
}

pub fn value_to_expr(v: &Value) -> KResult<Expr> {
    match v {
        Value::Num(n) => num_expr(n),
        Value::Sym(e) => Ok((**e).clone()),
        other => Err(Diagnostic::eval(format!("a {} cannot appear in a symbolic expression", other.type_name()))),
    }
}

pub fn list_or_matrix(vals: Vec<Value>) -> Value {
    if let Some(Value::List(first)) = vals.first() {
        let cols = first.len();
        if cols > 0
            && vals.iter().all(|v| matches!(v, Value::List(l) if l.len() == cols && l.iter().all(|x| matches!(x, Value::Num(_)))))
        {
            let rows = vals.len();
            let data = vals
                .into_iter()
                .flat_map(|v| match v {
                    Value::List(l) => l.iter().map(|x| match x {
                        Value::Num(n) => n.clone(),
                        _ => unreachable!(),
                    }).collect::<Vec<_>>(),
                    _ => unreachable!(),
                })
                .collect();
            return Value::Matrix(Rc::new(Matrix::new(rows, cols, data)));
        }
    }
    Value::List(Rc::new(vals))
}

pub fn row_list(m: &Matrix, r: usize) -> Value {
    Value::List(Rc::new((0..m.cols).map(|c| Value::Num(m.get(r, c).clone())).collect()))
}

pub fn list_nums(v: &[Value]) -> KResult<Vec<Num>> {
    v.iter()
        .map(|x| match x {
            Value::Num(n) => Ok(n.clone()),
            other => Err(Diagnostic::eval(format!("expected a numeric vector, found a {} element", other.type_name()))),
        })
        .collect()
}

pub fn list_to_col(v: &[Value]) -> KResult<Matrix> {
    let d = list_nums(v)?;
    Ok(Matrix::new(d.len(), 1, d))
}

fn index(v: &Value, idx: &Value) -> KResult<Value> {
    let i = idx.as_num().ok().and_then(|n| n.as_i64()).ok_or_else(|| Diagnostic::eval("index must be an integer"))?;
    let len = match v {
        Value::List(l) => l.len(),
        Value::Matrix(m) => m.rows,
        Value::Str(s) => s.chars().count(),
        other => return Err(Diagnostic::eval(format!("a {} cannot be indexed", other.type_name()))),
    };
    let k = if i < 0 { len as i64 + i } else { i };
    if k < 0 || k >= len as i64 {
        return Err(Diagnostic::eval(format!("index {i} is out of range for length {len}")).with_hint("indices are zero-based; -1 is the last element"));
    }
    let k = k as usize;
    Ok(match v {
        Value::List(l) => l[k].clone(),
        Value::Matrix(m) => row_list(m, k),
        Value::Str(s) => Value::str(&s.chars().nth(k).unwrap().to_string()),
        _ => unreachable!(),
    })
}

pub fn values_equal(a: &Value, b: &Value) -> KResult<bool> {
    Ok(match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.sub(y)?.is_zero(),
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Null, Value::Null) => true,
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y.iter()).map(|(p, q)| values_equal(p, q)).collect::<KResult<Vec<_>>>()?.into_iter().all(|t| t),
        (Value::Matrix(x), Value::Matrix(y)) => {
            x.rows == y.rows && x.cols == y.cols && x.data.iter().zip(&y.data).map(|(p, q)| p.sub(q).map(|d| d.is_zero())).collect::<KResult<Vec<_>>>()?.into_iter().all(|t| t)
        }
        (Value::Sym(x), Value::Sym(y)) => x.to_source() == y.to_source(),
        _ => false,
    })
}

fn matrix_pow(m: &Matrix, k: i64, cancel: &AtomicBool) -> KResult<Matrix> {
    if m.rows != m.cols {
        return Err(Diagnostic::eval("matrix power needs a square matrix"));
    }
    let base = if k < 0 { linalg::inverse(m)? } else { m.clone() };
    let mut e = k.unsigned_abs();
    let mut acc = linalg::identity(m.rows)?;
    let mut b = base;
    while e > 0 {
        if e & 1 == 1 {
            acc = linalg::matmul(&acc, &b, cancel)?;
        }
        e >>= 1;
        if e > 0 {
            b = linalg::matmul(&b, &b, cancel)?;
        }
    }
    Ok(acc)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + (a[i - 1] != b[j - 1]) as usize);
        }
        prev = cur;
    }
    prev[b.len()]
}

pub fn plot_json(p: &PlotSpec) -> Json {
    json!({
        "type": p.kind,
        "title": p.title,
        "xLabel": p.x_label,
        "yLabel": p.y_label,
        "yOffset": p.y_offset,
        "series": p.series.iter().map(|s| json!({
            "label": s.label,
            "x": s.x.iter().map(|v| v.tagged()).collect::<Vec<_>>(),
            "y": s.y.iter().map(|v| v.tagged()).collect::<Vec<_>>(),
            "xDisplay": s.x_display,
            "yDisplay": s.y_display,
        })).collect::<Vec<_>>(),
    })
}

impl Interp {
    pub fn family_for_mode(&self) -> Family {
        match self.mode {
            Mode::Exact => Family::Exact,
            Mode::Arbitrary => Family::Big,
            Mode::Fast => Family::Fast,
        }
    }
}
