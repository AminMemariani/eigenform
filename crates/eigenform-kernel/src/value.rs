//! Runtime values of the expression language.

use crate::ast::Expr;
use crate::error::{Diagnostic, KResult};
use crate::eval::Scope;
use crate::num::Num;
use serde_json::{json, Value as Json};
use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

/// Dense, row-major matrix of scalars.
#[derive(Clone, Debug)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
    pub data: Vec<Num>,
}

impl Matrix {
    pub fn new(rows: usize, cols: usize, data: Vec<Num>) -> Self {
        debug_assert_eq!(rows * cols, data.len());
        Matrix { rows, cols, data }
    }
    pub fn get(&self, r: usize, c: usize) -> &Num {
        &self.data[r * self.cols + c]
    }
    pub fn from_fn(rows: usize, cols: usize, mut f: impl FnMut(usize, usize) -> KResult<Num>) -> KResult<Self> {
        let mut data = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                data.push(f(r, c)?);
            }
        }
        Ok(Matrix { rows, cols, data })
    }
    pub fn type_label(&self) -> String {
        let fam = self.data.iter().map(|n| n.type_label()).fold(String::new(), |acc, l| {
            // pick the "widest" label for summary
            if acc.is_empty() || l.starts_with("Complex") || (l.starts_with("BigFloat") && !acc.starts_with("Complex")) { l } else { acc }
        });
        format!("Matrix {}×{} {}", self.rows, self.cols, fam)
    }
}

pub struct Closure {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub body: Expr,
    pub env: Rc<RefCell<Scope>>,
}

#[derive(Clone, Debug)]
pub struct PlotSeries {
    pub label: Option<String>,
    pub x: Vec<Value>,
    pub y: Vec<Value>,
    pub x_display: Vec<Option<f64>>,
    pub y_display: Vec<Option<f64>>,
}

#[derive(Clone, Debug)]
pub struct PlotSpec {
    pub kind: String,
    pub title: Option<String>,
    pub x_label: Option<String>,
    pub y_label: Option<String>,
    pub y_offset: Option<String>,
    pub series: Vec<PlotSeries>,
}

#[derive(Clone)]
pub enum Value {
    Num(Num),
    /// Unevaluated expression (no closed form, or held by the user).
    Sym(Rc<Expr>),
    Bool(bool),
    Str(Rc<str>),
    Null,
    List(Rc<Vec<Value>>),
    Matrix(Rc<Matrix>),
    Record(Rc<Vec<(String, Value)>>),
    Func(Rc<Closure>),
    Builtin(Rc<str>),
    Plot(Rc<PlotSpec>),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display(20))
    }
}

impl Value {
    pub fn int(n: i64) -> Value {
        Value::Num(Num::int(n))
    }
    pub fn str(s: &str) -> Value {
        Value::Str(Rc::from(s))
    }
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Num(_) => "number",
            Value::Sym(_) => "symbolic expression",
            Value::Bool(_) => "boolean",
            Value::Str(_) => "string",
            Value::Null => "null",
            Value::List(_) => "list",
            Value::Matrix(_) => "matrix",
            Value::Record(_) => "record",
            Value::Func(_) | Value::Builtin(_) => "function",
            Value::Plot(_) => "plot",
        }
    }
    pub fn as_num(&self) -> KResult<&Num> {
        match self {
            Value::Num(n) => Ok(n),
            other => Err(Diagnostic::eval(format!("expected a number, got a {}", other.type_name()))),
        }
    }
    pub fn as_str(&self) -> KResult<&str> {
        match self {
            Value::Str(s) => Ok(s),
            other => Err(Diagnostic::eval(format!("expected a string, got a {}", other.type_name()))),
        }
    }
    pub fn field(&self, name: &str) -> Option<Value> {
        match self {
            Value::Record(fs) => fs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()),
            _ => None,
        }
    }
    pub fn truthy(&self) -> KResult<bool> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(Diagnostic::eval(format!("expected true/false, got a {}", other.type_name()))),
        }
    }

    pub fn type_label(&self) -> String {
        match self {
            Value::Num(n) => n.type_label(),
            Value::Matrix(m) => m.type_label(),
            Value::List(l) => {
                let inner = l.first().map(|v| v.type_label()).unwrap_or_default();
                format!("List[{}] {}", l.len(), inner)
            }
            Value::Sym(_) => "Symbolic (unevaluated)".into(),
            other => other.type_name().to_string(),
        }
    }

    pub fn display(&self, digits: u32) -> String {
        match self {
            Value::Num(n) => n.display(digits),
            Value::Sym(e) => e.to_source(),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.to_string(),
            Value::Null => "null".into(),
            Value::List(items) => {
                let mut s = String::from("[");
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    if i >= 200 {
                        let _ = write!(s, "… ({} more)", items.len() - i);
                        break;
                    }
                    s.push_str(&v.display(digits));
                }
                s.push(']');
                s
            }
            Value::Matrix(m) => {
                let mut s = String::from("[");
                for r in 0..m.rows.min(50) {
                    if r > 0 {
                        s.push_str(",\n ");
                    }
                    s.push('[');
                    for c in 0..m.cols.min(50) {
                        if c > 0 {
                            s.push_str(", ");
                        }
                        s.push_str(&m.get(r, c).display(digits));
                    }
                    if m.cols > 50 {
                        s.push_str(", …");
                    }
                    s.push(']');
                }
                if m.rows > 50 {
                    s.push_str(",\n …");
                }
                s.push(']');
                s
            }
            Value::Record(fs) => {
                let parts: Vec<String> = fs.iter().map(|(k, v)| format!("{k}: {}", v.display(digits))).collect();
                format!("{{{}}}", parts.join(", "))
            }
            Value::Func(c) => format!("fn {}({})", c.name.clone().unwrap_or_default(), c.params.join(", ")),
            Value::Builtin(n) => format!("builtin {n}"),
            Value::Plot(p) => format!("<{} plot>", p.kind),
        }
    }

    pub fn latex(&self, digits: u32) -> String {
        match self {
            Value::Num(n) => n.latex(digits),
            Value::Sym(e) => format!("\\texttt{{{}}}", latex_escape(&e.to_source())),
            Value::Bool(b) => format!("\\text{{{b}}}"),
            Value::Str(s) => format!("\\text{{{}}}", latex_escape(s)),
            Value::Null => "\\text{null}".into(),
            Value::List(items) if items.len() <= 64 => {
                format!("\\left[{}\\right]", items.iter().map(|v| v.latex(digits)).collect::<Vec<_>>().join(",\\ "))
            }
            Value::Matrix(m) if m.rows * m.cols <= 400 => {
                let mut s = String::from("\\begin{pmatrix}");
                for r in 0..m.rows {
                    if r > 0 {
                        s.push_str(" \\\\ ");
                    }
                    let row: Vec<String> = (0..m.cols).map(|c| m.get(r, c).latex(digits)).collect();
                    s.push_str(&row.join(" & "));
                }
                s.push_str("\\end{pmatrix}");
                s
            }
            Value::Record(fs) if fs.len() <= 16 => {
                let parts: Vec<String> = fs.iter().map(|(k, v)| format!("\\text{{{}}}: {}", latex_escape(k), v.latex(digits))).collect();
                format!("\\left\\{{{}\\right\\}}", parts.join(",\\ "))
            }
            other => format!("\\text{{{}}}", latex_escape(&other.type_label())),
        }
    }

    pub fn tagged(&self) -> Json {
        match self {
            Value::Num(n) => n.tagged(),
            Value::Sym(e) => json!({"t": "symbolic", "expr": e.to_source()}),
            Value::Bool(b) => json!({"t": "bool", "v": b}),
            Value::Str(s) => json!({"t": "str", "v": s.as_ref()}),
            Value::Null => json!({"t": "null"}),
            Value::List(items) => json!({"t": "list", "items": items.iter().map(|v| v.tagged()).collect::<Vec<_>>()}),
            Value::Matrix(m) => json!({"t": "matrix", "rows": m.rows, "cols": m.cols, "data": m.data.iter().map(|v| v.tagged()).collect::<Vec<_>>()}),
            Value::Record(fs) => json!({"t": "record", "fields": fs.iter().map(|(k, v)| json!([k, v.tagged()])).collect::<Vec<_>>()}),
            Value::Func(_) | Value::Builtin(_) => json!({"t": "str", "v": self.display(20)}),
            Value::Plot(_) => json!({"t": "str", "v": "<plot>"}),
        }
    }

    /// Inverse of `tagged` for data values (functions/plots are not round-tripped).
    pub fn from_tagged(j: &Json) -> KResult<Value> {
        let t = j.get("t").and_then(|t| t.as_str()).unwrap_or("");
        Ok(match t {
            "bool" => Value::Bool(j["v"].as_bool().unwrap_or(false)),
            "str" => Value::str(j["v"].as_str().unwrap_or("")),
            "null" => Value::Null,
            "symbolic" => {
                let src = j["expr"].as_str().unwrap_or("");
                let prog = crate::parser::parse(src)?;
                match prog.stmts.into_iter().next().map(|s| s.kind) {
                    Some(crate::ast::StmtKind::Expr(e)) => Value::Sym(Rc::new(e)),
                    _ => return Err(Diagnostic::eval("malformed symbolic value")),
                }
            }
            "list" => Value::List(Rc::new(j["items"].as_array().map(|a| a.iter().map(Value::from_tagged).collect::<KResult<Vec<_>>>()).transpose()?.unwrap_or_default())),
            "matrix" => {
                let rows = j["rows"].as_u64().unwrap_or(0) as usize;
                let cols = j["cols"].as_u64().unwrap_or(0) as usize;
                let data = j["data"].as_array().ok_or_else(|| Diagnostic::eval("matrix without data"))?.iter().map(Num::from_tagged).collect::<KResult<Vec<_>>>()?;
                if data.len() != rows * cols {
                    return Err(Diagnostic::eval("matrix data length does not match its shape"));
                }
                Value::Matrix(Rc::new(Matrix::new(rows, cols, data)))
            }
            "record" => Value::Record(Rc::new(
                j["fields"].as_array().unwrap_or(&vec![]).iter().map(|p| Ok((p[0].as_str().unwrap_or("").to_string(), Value::from_tagged(&p[1])?))).collect::<KResult<Vec<_>>>()?,
            )),
            _ => Value::Num(Num::from_tagged(j)?),
        })
    }
}

fn latex_escape(s: &str) -> String {
    s.replace('\\', "\\textbackslash{}").replace('{', "\\{").replace('}', "\\}").replace('_', "\\_").replace('#', "\\#").replace('%', "\\%").replace('&', "\\&").replace('$', "\\$").replace('^', "\\^{}")
}
