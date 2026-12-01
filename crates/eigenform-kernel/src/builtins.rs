//! Builtin functions. Each entry is also described in `ops_table.rs`.

use crate::ast::{Arg, Expr, ExprKind, StmtKind};
use crate::bigf::{BigF, MAX_PRECISION};
use crate::error::{Diagnostic, KResult, Span};
use crate::eval::*;
use crate::linalg;
use crate::num::Num;
use crate::value::*;
use num_rational::BigRational;
use std::rc::Rc;

struct Args<'a> {
    name: &'a str,
    pos: Vec<Value>,
    kw: Vec<(String, Value)>,
}

impl<'a> Args<'a> {
    fn need(&self, n: usize, usage: &str) -> KResult<()> {
        if self.pos.len() < n {
            return Err(Diagnostic::eval(format!("{} expects at least {n} argument(s)", self.name)).with_hint(format!("usage: {usage}")));
        }
        Ok(())
    }
    fn get(&self, i: usize) -> &Value {
        &self.pos[i]
    }
    fn kw(&self, k: &str) -> Option<&Value> {
        self.kw.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    fn kw_str(&self, k: &str) -> KResult<Option<String>> {
        self.kw(k).map(|v| v.as_str().map(|s| s.to_string())).transpose()
    }
    fn check_kw(&self, allowed: &[&str]) -> KResult<()> {
        for (k, _) in &self.kw {
            if !allowed.contains(&k.as_str()) {
                return Err(Diagnostic::eval(format!("{} has no option '{k}'", self.name)).with_hint(if allowed.is_empty() { "this function takes no named options".to_string() } else { format!("options: {}", allowed.join(", ")) }));
            }
        }
        Ok(())
    }
}

fn int_arg(v: &Value, what: &str) -> KResult<i64> {
    v.as_num().ok().and_then(|n| n.as_i64()).ok_or_else(|| Diagnostic::eval(format!("{what} must be an integer")))
}

fn matrix_arg(v: &Value, what: &str) -> KResult<Rc<Matrix>> {
    match v {
        Value::Matrix(m) => Ok(m.clone()),
        Value::Num(n) => Ok(Rc::new(Matrix::new(1, 1, vec![n.clone()]))),
        other => Err(Diagnostic::eval(format!("{what} must be a matrix, got a {}", other.type_name())).with_hint("write matrices as nested lists: [[a, b], [c, d]]")),
    }
}

fn list_arg(v: &Value, what: &str) -> KResult<Rc<Vec<Value>>> {
    match v {
        Value::List(l) => Ok(l.clone()),
        Value::Matrix(m) => Ok(Rc::new((0..m.rows).map(|r| row_list(m, r)).collect())),
        other => Err(Diagnostic::eval(format!("{what} must be a list, got a {}", other.type_name()))),
    }
}

fn vec_arg(v: &Value, what: &str) -> KResult<Vec<Num>> {
    match v {
        Value::List(l) => list_nums(l),
        Value::Matrix(m) if m.cols == 1 || m.rows == 1 => Ok(m.data.clone()),
        other => Err(Diagnostic::eval(format!("{what} must be a vector (list of numbers), got a {}", other.type_name()))),
    }
}

fn num_list(v: Vec<Num>) -> Value {
    Value::List(Rc::new(v.into_iter().map(Value::Num).collect()))
}

fn sym_call(name: &str, args: &[Value], span: Span) -> KResult<Value> {
    let a = args.iter().map(|v| Ok(Arg { name: None, value: value_to_expr(v)? })).collect::<KResult<Vec<_>>>()?;
    Ok(Value::Sym(Rc::new(Expr { kind: ExprKind::Call(Box::new(Expr { kind: ExprKind::Ident(name.into()), span }), a), span })))
}

/// Apply a scalar function elementwise over lists / matrices.
fn map_value(v: &Value, f: &mut dyn FnMut(&Value) -> KResult<Value>) -> KResult<Value> {
    match v {
        Value::List(l) => Ok(Value::List(Rc::new(l.iter().map(|x| map_value(x, f)).collect::<KResult<Vec<_>>>()?))),
        Value::Matrix(m) => {
            let data = m.data.iter().map(|x| match f(&Value::Num(x.clone()))? {
                Value::Num(n) => Ok(n),
                _ => Err(Diagnostic::unsupported("result has no closed form; matrices hold numbers only").with_hint("apply N(…) first")),
            }).collect::<KResult<Vec<_>>>()?;
            Ok(Value::Matrix(Rc::new(Matrix::new(m.rows, m.cols, data))))
        }
        other => f(other),
    }
}

fn inner(a: &[Num], b: &[Num]) -> KResult<Num> {
    if a.len() != b.len() {
        return Err(Diagnostic::eval(format!("inner product of vectors with lengths {} and {}", a.len(), b.len())));
    }
    a.iter().zip(b).try_fold(Num::int(0), |acc, (x, y)| acc.add(&x.conj().mul(y)?))
}

fn outer(a: &[Num], b: &[Num]) -> KResult<Matrix> {
    linalg::check_dense(a.len(), b.len())?;
    Matrix::from_fn(a.len(), b.len(), |i, j| a[i].mul(&b[j].conj()))
}

fn as_operator(v: &Value) -> KResult<Rc<Matrix>> {
    match v {
        Value::List(l) => {
            let psi = list_nums(l)?;
            Ok(Rc::new(outer(&psi, &psi)?))
        }
        other => matrix_arg(other, "density matrix"),
    }
}

pub(crate) fn call(it: &mut Interp, name: &str, pos: Vec<Value>, kw: Vec<(String, Value)>, span: Span, _exprs: Option<&[Arg]>) -> R<Value> {
    let a = Args { name, pos, kw };
    Ok(call_inner(it, &a, span)?)
}

fn call_inner(it: &mut Interp, a: &Args, span: Span) -> KResult<Value> {
    let name = a.name;
    match name {
        "display" | "show" => {
            a.check_kw(&[])?;
            for v in &a.pos {
                it.emit_value(v);
            }
            Ok(Value::Null)
        }
        "print" => {
            a.check_kw(&[])?;
            let text = a.pos.iter().map(|v| v.display(it.digits)).collect::<Vec<_>>().join(" ");
            it.outputs.push(Output::Text { text });
            Ok(Value::Null)
        }
        "bigfloat" => {
            a.need(1, "bigfloat(\"1e-80\") or bigfloat(x)")?;
            a.check_kw(&["digits"])?;
            let p = match a.kw("digits") {
                Some(d) => int_arg(d, "digits")? as u32,
                None => it.prec,
            };
            match a.get(0) {
                Value::Str(s) => Ok(Value::Num(Num::Big(BigF::parse(s, p)?))),
                Value::Num(Num::F(_)) | Value::Num(Num::C(..)) => Err(Diagnostic::domain("bigfloat() of a binary64 value cannot recover digits lost in the double").with_hint("pass the decimal text instead, e.g. bigfloat(\"0.1\")")),
                Value::Num(n) => Ok(Value::Num(n.to_big(p)?)),
                other => Err(Diagnostic::eval(format!("bigfloat expects a string or number, got a {}", other.type_name()))),
            }
        }
        "N" => {
            a.need(1, "N(x) or N(x, digits)")?;
            let p = if a.pos.len() > 1 { int_arg(a.get(1), "digits")? } else { it.prec as i64 };
            if p < 1 || p > MAX_PRECISION as i64 {
                return Err(Diagnostic::eval(format!("digits must be between 1 and {MAX_PRECISION}")));
            }
            to_numeric(it, a.get(0), p as u32)
        }
        "fast" => {
            a.need(1, "fast(x)")?;
            to_fast(it, a.get(0))
        }
        "exact" => {
            a.need(1, "exact(x)")?;
            map_value(a.get(0), &mut |v| match v {
                Value::Num(Num::Big(b)) => Ok(Value::Num(Num::rational(b.to_rational()))),
                Value::Num(Num::BigC(x, y)) => Ok(Value::Num(Num::rational(x.to_rational()).add(&Num::rational(y.to_rational()).mul(&Num::i())?)?)),
                Value::Num(Num::F(x)) => Ok(Value::Num(Num::rational(BigRational::from_float(*x).ok_or_else(|| Diagnostic::domain("non-finite value has no exact form"))?))),
                other => Ok(other.clone()),
            })
        }
        "sqrt" | "exp" | "log" | "ln" | "sin" | "cos" | "tan" | "abs" | "conj" | "re" | "im" => {
            a.need(1, &format!("{name}(x)"))?;
            let fname = if name == "ln" { "log" } else { name };
            map_value(a.get(0), &mut |v| scalar_fn(fname, v, span))
        }
        "sort" => {
            a.need(1, "sort(list)")?;
            let l = list_arg(a.get(0), "sort argument")?;
            let mut items = l.as_ref().clone();
            let mut err = None;
            items.sort_by(|x, y| match (x, y) {
                (Value::Num(p), Value::Num(q)) => p.cmp_real(q).unwrap_or_else(|e| {
                    err.get_or_insert(e);
                    std::cmp::Ordering::Equal
                }),
                (Value::Str(p), Value::Str(q)) => p.cmp(q),
                _ => {
                    err.get_or_insert(Diagnostic::eval("sort needs real numbers or strings"));
                    std::cmp::Ordering::Equal
                }
            });
            if let Some(e) = err {
                return Err(e);
            }
            Ok(Value::List(Rc::new(items)))
        }
        "len" => {
            a.need(1, "len(x)")?;
            Ok(Value::int(match a.get(0) {
                Value::List(l) => l.len() as i64,
                Value::Matrix(m) => m.rows as i64,
                Value::Str(s) => s.chars().count() as i64,
                other => return Err(Diagnostic::eval(format!("a {} has no length", other.type_name()))),
            }))
        }
        "range" => {
            a.need(1, "range(n), range(a, b) or range(a, b, step)")?;
            let (lo, hi, st) = match a.pos.len() {
                1 => (0, int_arg(a.get(0), "n")?, 1),
                2 => (int_arg(a.get(0), "start")?, int_arg(a.get(1), "stop")?, 1),
                _ => (int_arg(a.get(0), "start")?, int_arg(a.get(1), "stop")?, int_arg(a.get(2), "step")?),
            };
            if st == 0 {
                return Err(Diagnostic::eval("range step must not be zero"));
            }
            let count = ((hi - lo) as f64 / st as f64).ceil().max(0.0) as usize;
            if count > 10_000_000 {
                return Err(Diagnostic::limit("range would produce more than 10^7 elements"));
            }
            Ok(Value::List(Rc::new((0..count).map(|k| Value::int(lo + k as i64 * st)).collect())))
        }
        "sum" => {
            a.need(1, "sum(list)")?;
            let l = list_arg(a.get(0), "sum argument")?;
            let mut acc = Value::int(0);
            for v in l.iter() {
                acc = it.binop(crate::ast::BinOp::Add, &acc, v)?;
            }
            Ok(acc)
        }
        "map" => {
            a.need(2, "map(f, list)")?;
            let l = list_arg(a.get(1), "map list")?;
            let f = a.get(0).clone();
            let out = l.iter().map(|x| it.call_value(&f, vec![x.clone()], span)).collect::<KResult<Vec<_>>>()?;
            Ok(list_or_matrix(out))
        }
        "filter" => {
            a.need(2, "filter(predicate, list)")?;
            let l = list_arg(a.get(1), "filter list")?;
            let f = a.get(0).clone();
            let mut out = vec![];
            for x in l.iter() {
                if it.call_value(&f, vec![x.clone()], span)?.truthy()? {
                    out.push(x.clone());
                }
            }
            Ok(Value::List(Rc::new(out)))
        }
        "fold" => {
            a.need(3, "fold(f, init, list)")?;
            let l = list_arg(a.get(2), "fold list")?;
            let f = a.get(0).clone();
            let mut acc = a.get(1).clone();
            for x in l.iter() {
                acc = it.call_value(&f, vec![acc, x.clone()], span)?;
            }
            Ok(acc)
        }
        "append" => {
            a.need(2, "append(list, x)")?;
            let mut l = list_arg(a.get(0), "append list")?.as_ref().clone();
            l.push(a.get(1).clone());
            Ok(Value::List(Rc::new(l)))
        }
        "reverse" => {
            a.need(1, "reverse(list)")?;
            let mut l = list_arg(a.get(0), "reverse list")?.as_ref().clone();
            l.reverse();
            Ok(Value::List(Rc::new(l)))
        }
        "transpose" => {
            a.need(1, "transpose(A)")?;
            Ok(Value::Matrix(Rc::new(linalg::transpose(&*matrix_arg(a.get(0), "A")?))))
        }
        "dagger" | "adjoint" => {
            a.need(1, "dagger(A)")?;
            match a.get(0) {
                Value::List(l) => Ok(num_list(list_nums(l)?.iter().map(|x| x.conj()).collect())),
                v => Ok(Value::Matrix(Rc::new(linalg::adjoint(&*matrix_arg(v, "A")?)))),
            }
        }
        "trace" => {
            a.need(1, "trace(A)")?;
            Ok(Value::Num(linalg::trace(&*matrix_arg(a.get(0), "A")?)?))
        }
        "det" => {
            a.need(1, "det(A)")?;
            Ok(Value::Num(linalg::det(&*matrix_arg(a.get(0), "A")?)?))
        }
        "inv" | "inverse" => {
            a.need(1, "inv(A)")?;
            Ok(Value::Matrix(Rc::new(linalg::inverse(&*matrix_arg(a.get(0), "A")?)?)))
        }
        "solve" => {
            a.need(2, "solve(A, b)")?;
            let m = matrix_arg(a.get(0), "A")?;
            match a.get(1) {
                Value::List(l) => Ok(num_list(linalg::solve(&m, &list_to_col(l)?)?.data)),
                v => Ok(Value::Matrix(Rc::new(linalg::solve(&m, &*matrix_arg(v, "B")?)?))),
            }
        }
        "kron" | "tensor" => {
            a.need(2, "kron(A, B, …)")?;
            let all_vec = a.pos.iter().all(|v| matches!(v, Value::List(_)));
            let mut acc = to_kron_matrix(a.get(0))?;
            for v in &a.pos[1..] {
                acc = linalg::kron(&acc, &to_kron_matrix(v)?)?;
            }
            Ok(if all_vec { num_list(acc.data) } else { Value::Matrix(Rc::new(acc)) })
        }
        "identity" => {
            a.need(1, "identity(n)")?;
            Ok(Value::Matrix(Rc::new(linalg::identity(int_arg(a.get(0), "n")?.max(0) as usize)?)))
        }
        "zeros" => {
            a.need(1, "zeros(rows, cols)")?;
            let r = int_arg(a.get(0), "rows")?.max(0) as usize;
            let c = if a.pos.len() > 1 { int_arg(a.get(1), "cols")?.max(0) as usize } else { r };
            linalg::check_dense(r, c)?;
            Ok(Value::Matrix(Rc::new(Matrix::new(r, c, vec![Num::int(0); r * c]))))
        }
        "eigh" | "eigvalsh" => {
            a.need(1, &format!("{name}(H)"))?;
            let m = matrix_arg(a.get(0), "H")?;
            let e = linalg::eigh(&m, it.prec, &it.cancel)?;
            let prec_label = e.values.first().and_then(|v| v.precision()).map(|p| format!("{p} digits")).unwrap_or_else(|| "binary64".into());
            if name == "eigvalsh" {
                return Ok(num_list(e.values));
            }
            Ok(Value::Record(Rc::new(vec![
                ("values".into(), num_list(e.values)),
                ("vectors".into(), Value::Matrix(Rc::new(e.vectors))),
                ("method".into(), Value::str("cyclic Jacobi (Hermitian)")),
                ("precision".into(), Value::str(&prec_label)),
                ("sweeps".into(), Value::int(e.sweeps as i64)),
            ])))
        }
        "norm" => {
            a.need(1, "norm(v)")?;
            let v: Vec<Num> = match a.get(0) {
                Value::Matrix(m) => m.data.clone(),
                other => vec_arg(other, "v")?,
            };
            let s = inner(&v, &v)?.re();
            scalar_fn("sqrt", &Value::Num(s), span)
        }
        "shape" => {
            a.need(1, "shape(x)")?;
            Ok(match a.get(0) {
                Value::Matrix(m) => Value::List(Rc::new(vec![Value::int(m.rows as i64), Value::int(m.cols as i64)])),
                Value::List(l) => Value::List(Rc::new(vec![Value::int(l.len() as i64)])),
                _ => Value::List(Rc::new(vec![])),
            })
        }
        "ket" | "bra" => {
            a.need(1, "ket(\"01\") or ket(n, dim = d)")?;
            a.check_kw(&["dim"])?;
            let dim = match a.kw("dim") {
                Some(d) => int_arg(d, "dim")?,
                None => 2,
            };
            if !(2..=36).contains(&dim) {
                return Err(Diagnostic::eval("dim must be between 2 and 36"));
            }
            let digits: Vec<i64> = match a.get(0) {
                Value::Str(s) => s.chars().map(|c| c.to_digit(dim as u32).map(|d| d as i64).ok_or_else(|| Diagnostic::eval(format!("'{c}' is not a valid digit for dimension {dim}")))).collect::<KResult<_>>()?,
                v => vec![int_arg(v, "basis index")?],
            };
            if digits.iter().any(|d| *d < 0 || *d >= dim) {
                return Err(Diagnostic::eval(format!("basis index out of range for dimension {dim}")));
            }
            let n = (dim as usize).checked_pow(digits.len() as u32).filter(|n| *n <= 1 << 26).ok_or_else(|| Diagnostic::limit("state vector too large"))?;
            let idx = digits.iter().fold(0usize, |acc, d| acc * dim as usize + *d as usize);
            let zero = if it.mode == Mode::Fast { Num::F(0.0) } else { Num::int(0) };
            let one = if it.mode == Mode::Fast { Num::F(1.0) } else { Num::int(1) };
            Ok(num_list((0..n).map(|k| if k == idx { one.clone() } else { zero.clone() }).collect()))
        }
        "inner" => {
            a.need(2, "inner(a, b)  — conjugates a")?;
            Ok(Value::Num(inner(&vec_arg(a.get(0), "a")?, &vec_arg(a.get(1), "b")?)?))
        }
        "outer" => {
            a.need(2, "outer(a, b) = |a⟩⟨b|")?;
            Ok(Value::Matrix(Rc::new(outer(&vec_arg(a.get(0), "a")?, &vec_arg(a.get(1), "b")?)?)))
        }
        "density" => {
            a.need(1, "density(psi)")?;
            let psi = vec_arg(a.get(0), "psi")?;
            Ok(Value::Matrix(Rc::new(outer(&psi, &psi)?)))
        }
        "expect" => {
            a.need(2, "expect(O, psi) = ⟨ψ|O|ψ⟩/⟨ψ|ψ⟩")?;
            let op = matrix_arg(a.get(0), "O")?;
            let psi = vec_arg(a.get(1), "psi")?;
            let opsi = linalg::matmul(&op, &Matrix::new(psi.len(), 1, psi.clone()), &it.cancel)?;
            let num = inner(&psi, &opsi.data)?;
            let den = inner(&psi, &psi)?;
            Ok(Value::Num(div_num(&num, &den)?))
        }
        "commutator" => {
            a.need(2, "commutator(A, B) = AB − BA")?;
            let x = matrix_arg(a.get(0), "A")?;
            let y = matrix_arg(a.get(1), "B")?;
            let ab = linalg::matmul(&x, &y, &it.cancel)?;
            let ba = linalg::matmul(&y, &x, &it.cancel)?;
            Ok(Value::Matrix(Rc::new(linalg::elementwise(&ab, &ba, "-", |p, q| p.sub(q))?)))
        }
        "normalize" => {
            a.need(1, "normalize(psi)")?;
            let psi = vec_arg(a.get(0), "psi")?;
            let n2 = inner(&psi, &psi)?.re();
            if n2.is_zero() {
                return Err(Diagnostic::domain("cannot normalize the zero vector"));
            }
            let n = match scalar_fn("sqrt", &Value::Num(n2), span)? {
                Value::Num(n) => n,
                _ => return Err(Diagnostic::unsupported("norm has no closed form").with_hint("use N(psi) first")),
            };
            Ok(num_list(psi.iter().map(|x| div_num(x, &n)).collect::<KResult<_>>()?))
        }
        "partial_trace" => {
            a.need(2, "partial_trace(rho_or_psi, keep, dims = [2, 2])")?;
            a.check_kw(&["dims"])?;
            let rho = as_operator(a.get(0))?;
            let keep: Vec<usize> = match a.get(1) {
                Value::List(l) => l.iter().map(|v| int_arg(v, "subsystem").map(|x| x as usize)).collect::<KResult<_>>()?,
                v => vec![int_arg(v, "subsystem")? as usize],
            };
            let dims: Vec<usize> = match a.kw("dims") {
                Some(Value::List(l)) => l.iter().map(|v| int_arg(v, "dimension").map(|x| x as usize)).collect::<KResult<_>>()?,
                Some(_) => return Err(Diagnostic::eval("dims must be a list such as [2, 2]")),
                None => {
                    let n = rho.rows;
                    if !n.is_power_of_two() || n < 2 {
                        return Err(Diagnostic::eval("cannot infer qubit subsystems").with_hint("pass dims = [d1, d2, …]"));
                    }
                    vec![2; n.trailing_zeros() as usize]
                }
            };
            Ok(Value::Matrix(Rc::new(linalg::partial_trace(&rho, &keep, &dims)?)))
        }
        "scatter" | "line" => {
            a.need(2, &format!("{name}(xs, ys, y_offset = …, x_label = …, y_label = …)"))?;
            a.check_kw(&["y_offset", "x_offset", "x_label", "y_label", "title", "label"])?;
            let xs = list_arg(a.get(0), "xs")?;
            let ys = list_arg(a.get(1), "ys")?;
            if xs.len() != ys.len() {
                return Err(Diagnostic::eval(format!("xs has {} values but ys has {}", xs.len(), ys.len())));
            }
            let yoff = a.kw("y_offset").map(|v| v.as_num().cloned()).transpose()?;
            let xoff = a.kw("x_offset").map(|v| v.as_num().cloned()).transpose()?;
            let series = PlotSeries {
                label: a.kw_str("label")?,
                x_display: xs.iter().map(|v| to_display(v, xoff.as_ref())).collect::<KResult<_>>()?,
                y_display: ys.iter().map(|v| to_display(v, yoff.as_ref())).collect::<KResult<_>>()?,
                x: xs.as_ref().clone(),
                y: ys.as_ref().clone(),
            };
            let off_text = |o: &Option<Num>| o.as_ref().map(|n| n.display(n.precision().unwrap_or(it.prec)));
            let y_label = a.kw_str("y_label")?.or_else(|| off_text(&yoff).map(|t| format!("y − {t}")));
            Ok(Value::Plot(Rc::new(PlotSpec {
                kind: name.to_string(),
                title: a.kw_str("title")?,
                x_label: a.kw_str("x_label")?.or_else(|| off_text(&xoff).map(|t| format!("x − {t}"))),
                y_label,
                y_offset: off_text(&yoff),
                series: vec![series],
            })))
        }
        "plot" => {
            a.need(3, "plot(f, a, b, samples = 400)")?;
            a.check_kw(&["samples", "x_label", "y_label", "title", "label"])?;
            let f = a.get(0).clone();
            let n = match a.kw("samples") {
                Some(s) => int_arg(s, "samples")?,
                None => 400,
            };
            if !(2..=200_000).contains(&n) {
                return Err(Diagnostic::eval("samples must be between 2 and 200000"));
            }
            let lo = a.get(1).as_num()?.clone();
            let hi = a.get(2).as_num()?.clone();
            let step = div_num(&hi.sub(&lo)?, &Num::int(n - 1))?;
            let mut xs = vec![];
            let mut ys = vec![];
            let mut xd = vec![];
            let mut yd = vec![];
            for k in 0..n {
                let x = lo.add(&step.mul(&Num::int(k))?)?;
                let y = match it.call_value(&f, vec![Value::Num(x.clone())], span) {
                    Ok(v @ Value::Num(_)) => v,
                    Ok(Value::Sym(e)) => to_numeric(it, &Value::Sym(e), it.prec.min(30))?,
                    Ok(other) => return Err(Diagnostic::eval(format!("plot function returned a {}", other.type_name()))),
                    Err(d) if d.kind == crate::error::DiagKind::Domain => Value::Null,
                    Err(d) => return Err(d),
                };
                let ydv = if matches!(y, Value::Null) { None } else { to_display(&y, None)? };
                // pole detection: sign flip between two large-magnitude samples → insert a gap
                if let (Some(prev), Some(cur)) = (yd.last().copied().flatten(), ydv) {
                    let prev: f64 = prev;
                    if prev.signum() != cur.signum() && (cur - prev).abs() > 1e3 * (1.0 + prev.abs().min(cur.abs())) {
                        xs.push(Value::Null);
                        ys.push(Value::Null);
                        xd.push(None);
                        yd.push(None);
                    }
                }
                xd.push(Some(x.to_f64_pair().0));
                xs.push(Value::Num(x));
                yd.push(ydv);
                ys.push(y);
            }
            Ok(Value::Plot(Rc::new(PlotSpec {
                kind: "line".into(),
                title: a.kw_str("title")?,
                x_label: a.kw_str("x_label")?,
                y_label: a.kw_str("y_label")?,
                y_offset: None,
                series: vec![PlotSeries { label: a.kw_str("label")?, x: xs, y: ys, x_display: xd, y_display: yd }],
            })))
        }
        "record" => Ok(Value::Record(Rc::new(a.kw.clone()))),
        "substitute" => {
            a.need(1, "substitute(hold(expr), name = value, …)")?;
            let Value::Sym(e) = a.get(0) else {
                return Err(Diagnostic::eval("substitute expects a held expression").with_hint("wrap it: hold(a*x)"));
            };
            let mut out = (**e).clone();
            for (k, v) in &a.kw {
                out = subst(&out, k, &value_to_expr(v)?);
            }
            Ok(Value::Sym(Rc::new(out)))
        }
        "evaluate" => {
            a.need(1, "evaluate(hold(expr))")?;
            match a.get(0) {
                Value::Sym(e) => it.eval_held(e),
                v => Ok(v.clone()),
            }
        }
        "precision" => {
            a.need(1, "precision(x)")?;
            Ok(match a.get(0) {
                Value::Num(n) => match n.precision() {
                    Some(p) => Value::int(p as i64),
                    None if n.family() == crate::num::Family::Exact => Value::str("exact"),
                    None => Value::str("binary64"),
                },
                _ => Value::Null,
            })
        }
        "type" => {
            a.need(1, "type(x)")?;
            Ok(Value::str(&a.get(0).type_label()))
        }
        _ => Err(Diagnostic::unsupported(format!("'{name}' is not implemented"))),
    }
}

fn to_kron_matrix(v: &Value) -> KResult<Matrix> {
    match v {
        Value::List(l) => list_to_col(l),
        other => Ok((*matrix_arg(other, "kron operand")?).clone()),
    }
}

/// Display coordinate: subtract the offset at working precision first, then convert.
fn to_display(v: &Value, offset: Option<&Num>) -> KResult<Option<f64>> {
    let n = match v {
        Value::Num(n) => n.clone(),
        Value::Null => return Ok(None),
        other => return Err(Diagnostic::eval(format!("cannot plot a {}", other.type_name())).with_hint("plot coordinates must be real numbers")),
    };
    if n.is_complex() && !n.im().is_zero() {
        return Err(Diagnostic::domain("cannot plot a complex value on a real axis").with_hint("plot re(y), im(y) or abs(y)"));
    }
    let n = n.re();
    let d = match offset {
        Some(o) => n.sub(o)?,
        None => n,
    };
    let f = d.to_f64_pair().0;
    Ok(if f.is_finite() { Some(f) } else { None })
}

fn scalar_fn(name: &str, v: &Value, span: Span) -> KResult<Value> {
    let n = match v {
        Value::Num(n) => n,
        Value::Sym(_) => return sym_call(name, std::slice::from_ref(v), span),
        other => return Err(Diagnostic::eval(format!("{name} is not defined for a {}", other.type_name()))),
    };
    let r = match name {
        "sqrt" => n.sqrt()?,
        "exp" => n.exp()?,
        "log" => n.ln()?,
        "sin" => n.sin_cos()?.map(|(s, _)| s),
        "cos" => n.sin_cos()?.map(|(_, c)| c),
        "tan" => match n.sin_cos()? {
            Some((s, c)) => {
                if c.is_zero() {
                    return Err(Diagnostic::domain("tan has a pole here"));
                }
                s.div(&c)?
            }
            None => None,
        },
        "abs" => n.abs()?,
        "conj" => Some(n.conj()),
        "re" => Some(n.re()),
        "im" => Some(n.im()),
        _ => unreachable!(),
    };
    match r {
        Some(n) => Ok(Value::Num(n)),
        None => sym_call(name, std::slice::from_ref(v), span),
    }
}

fn to_numeric(it: &mut Interp, v: &Value, p: u32) -> KResult<Value> {
    match v {
        Value::Sym(e) => {
            let (om, op) = (it.mode, it.prec);
            it.mode = Mode::Arbitrary;
            it.prec = p;
            let r = it.eval_held(e);
            it.mode = om;
            it.prec = op;
            let r = r?;
            if let Value::Sym(_) = r {
                return Err(Diagnostic::unsupported("expression could not be evaluated numerically"));
            }
            to_numeric(it, &r, p)
        }
        Value::Num(n) => Ok(Value::Num(n.to_big(p)?)),
        Value::List(_) | Value::Matrix(_) => map_value(v, &mut |x| to_numeric(it, x, p)),
        other => Ok(other.clone()),
    }
}

fn to_fast(it: &mut Interp, v: &Value) -> KResult<Value> {
    match v {
        Value::Sym(e) => {
            let om = it.mode;
            it.mode = Mode::Fast;
            let r = it.eval_held(e);
            it.mode = om;
            to_fast(it, &r?)
        }
        Value::Num(n) => Ok(Value::Num(n.to_fast())),
        Value::List(_) | Value::Matrix(_) => map_value(v, &mut |x| to_fast(it, x)),
        other => Ok(other.clone()),
    }
}

/// Capture-avoiding substitution: does not descend into lambdas that rebind `name`.
pub fn subst(e: &Expr, name: &str, with: &Expr) -> Expr {
    let s = |x: &Expr| Box::new(subst(x, name, with));
    let kind = match &e.kind {
        ExprKind::Ident(n) if n == name => return with.clone(),
        ExprKind::List(items) => ExprKind::List(items.iter().map(|x| subst(x, name, with)).collect()),
        ExprKind::Neg(x) => ExprKind::Neg(s(x)),
        ExprKind::Not(x) => ExprKind::Not(s(x)),
        ExprKind::Binary(op, l, r) => ExprKind::Binary(*op, s(l), s(r)),
        ExprKind::Call(f, args) => ExprKind::Call(s(f), args.iter().map(|a| Arg { name: a.name.clone(), value: subst(&a.value, name, with) }).collect()),
        ExprKind::Index(x, i) => ExprKind::Index(s(x), s(i)),
        ExprKind::Field(x, f) => ExprKind::Field(s(x), f.clone()),
        ExprKind::Lambda(ps, b) if !ps.iter().any(|p| p == name) => ExprKind::Lambda(ps.clone(), s(b)),
        ExprKind::If(c, t, el) => ExprKind::If(s(c), s(t), el.as_ref().map(|x| s(x))),
        ExprKind::Hold(x) => ExprKind::Hold(s(x)),
        ExprKind::Block(stmts) => {
            // stop at a shadowing `let`
            let mut out = vec![];
            let mut shadowed = false;
            for st in stmts {
                if shadowed {
                    out.push(st.clone());
                    continue;
                }
                let kind = match &st.kind {
                    StmtKind::Let(n, x) => {
                        let k = StmtKind::Let(n.clone(), subst(x, name, with));
                        shadowed = n == name;
                        k
                    }
                    StmtKind::Expr(x) => StmtKind::Expr(subst(x, name, with)),
                    other => other.clone(),
                };
                out.push(crate::ast::Stmt { kind, span: st.span });
            }
            ExprKind::Block(out)
        }
        other => other.clone(),
    };
    Expr { kind, span: e.span }
}
