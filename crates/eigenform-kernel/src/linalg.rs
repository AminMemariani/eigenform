//! Dense linear algebra over `Num` matrices.
//!
//! * Products keep operand order (operators never commute implicitly).
//! * Exact matrices use exact elimination; inexact ones use partial pivoting.
//! * `eigh` is a cyclic Jacobi eigensolver that runs either in binary64 or at an arbitrary
//!   decimal working precision (precision + guard digits). Complex Hermitian matrices are
//!   embedded as the real symmetric matrix [[A, −B], [B, A]].
//!
//! Basis / subsystem order: `kron(A, B)` puts A on the most-significant index, so
//! `ket("01")` = |0⟩⊗|1⟩ = e₁ and subsystem 0 is the leftmost factor.

use crate::bigf::{ctx_digits, BigF};
use crate::error::{Diagnostic, KResult};
use crate::num::{Family, Num};
use crate::value::Matrix;
use dashu_base::{Abs, SquareRoot};
use crate::exact::{Surd, GQ};
use dashu_float::DBig;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Zero;
use std::sync::atomic::{AtomicBool, Ordering};

/// Elements beyond which a dense result must be requested explicitly.
pub const MAX_DENSE_ELEMENTS: usize = 50_000_000;

pub fn check_dense(rows: usize, cols: usize) -> KResult<()> {
    match rows.checked_mul(cols) {
        Some(n) if n <= MAX_DENSE_ELEMENTS => Ok(()),
        _ => Err(Diagnostic::limit(format!("a dense {rows}×{cols} result exceeds the {MAX_DENSE_ELEMENTS}-element workspace budget"))
            .with_hint("use a sparse representation or reduce the dimension")),
    }
}

fn shape_err(op: &str, a: &Matrix, b: &Matrix) -> Diagnostic {
    Diagnostic::eval(format!("shape mismatch in {op}: {}×{} and {}×{}", a.rows, a.cols, b.rows, b.cols))
}

fn all_fast(m: &Matrix) -> bool {
    m.data.iter().all(|x| x.family() == Family::Fast)
}

pub fn matmul(a: &Matrix, b: &Matrix, cancel: &AtomicBool) -> KResult<Matrix> {
    if a.cols != b.rows {
        return Err(shape_err("matrix product", a, b).with_hint("the inner dimensions must agree; use .* for elementwise products"));
    }
    check_dense(a.rows, b.cols)?;
    if all_fast(a) && all_fast(b) {
        return Ok(matmul_c64(a, b));
    }
    if let (Some(x), Some(y)) = (gaussian_ints(a), gaussian_ints(b)) {
        return matmul_gaussian_int(a, b, &x, &y, cancel);
    }
    let mut data = Vec::with_capacity(a.rows * b.cols);
    for i in 0..a.rows {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::eval::cancelled());
        }
        for j in 0..b.cols {
            let mut acc = Num::int(0);
            for k in 0..a.cols {
                let p = a.get(i, k).mul(b.get(k, j))?;
                acc = acc.add(&p)?;
            }
            data.push(acc);
        }
    }
    Ok(Matrix::new(a.rows, b.cols, data))
}

/// Entries as Gaussian integers (re, im), if every entry is one.
fn gaussian_ints(m: &Matrix) -> Option<Vec<(BigInt, BigInt)>> {
    m.data
        .iter()
        .map(|x| match x {
            Num::Exact(s) => {
                let g = s.as_gq()?;
                (g.re.is_integer() && g.im.is_integer()).then(|| (g.re.to_integer(), g.im.to_integer()))
            }
            _ => None,
        })
        .collect()
}

/// Exact kernel for Gaussian-integer matrices: plain big-integer arithmetic, no gcd reductions.
fn matmul_gaussian_int(a: &Matrix, b: &Matrix, x: &[(BigInt, BigInt)], y: &[(BigInt, BigInt)], cancel: &AtomicBool) -> KResult<Matrix> {
    let (n, kk, m) = (a.rows, a.cols, b.cols);
    let mut data = Vec::with_capacity(n * m);
    for i in 0..n {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::eval::cancelled());
        }
        for j in 0..m {
            let (mut re, mut im) = (BigInt::zero(), BigInt::zero());
            for k in 0..kk {
                let (p, q) = &x[i * kk + k];
                let (r, s) = &y[k * m + j];
                if !q.is_zero() || !s.is_zero() {
                    re += p * r - q * s;
                    im += p * s + q * r;
                } else {
                    re += p * r;
                }
            }
            data.push(Num::Exact(Surd::from_gq(GQ { re: BigRational::from_integer(re), im: BigRational::from_integer(im) })));
        }
    }
    Ok(Matrix::new(n, m, data))
}

/// binary64 kernel: i-k-j loop over split real/imag arrays.
fn matmul_c64(a: &Matrix, b: &Matrix) -> Matrix {
    let complex = a.data.iter().chain(b.data.iter()).any(|x| x.is_complex());
    let split = |m: &Matrix| -> (Vec<f64>, Vec<f64>) { m.data.iter().map(|x| x.to_f64_pair()).unzip() };
    let (ar, ai) = split(a);
    let (br, bi) = split(b);
    let (n, kk, m) = (a.rows, a.cols, b.cols);
    let mut cr = vec![0.0; n * m];
    let mut ci = vec![0.0; n * m];
    for i in 0..n {
        for k in 0..kk {
            let (xr, xi) = (ar[i * kk + k], ai[i * kk + k]);
            let row_r = &br[k * m..(k + 1) * m];
            let row_i = &bi[k * m..(k + 1) * m];
            let out_r = &mut cr[i * m..(i + 1) * m];
            if complex {
                let out_i = &mut ci[i * m..(i + 1) * m];
                for j in 0..m {
                    out_r[j] += xr * row_r[j] - xi * row_i[j];
                    out_i[j] += xr * row_i[j] + xi * row_r[j];
                }
            } else {
                for j in 0..m {
                    out_r[j] += xr * row_r[j];
                }
            }
        }
    }
    let data = if complex { cr.into_iter().zip(ci).map(|(r, i)| Num::C(r, i)).collect() } else { cr.into_iter().map(Num::F).collect() };
    Matrix::new(n, m, data)
}

pub fn elementwise(a: &Matrix, b: &Matrix, op: &str, f: impl Fn(&Num, &Num) -> KResult<Num>) -> KResult<Matrix> {
    if a.rows != b.rows || a.cols != b.cols {
        return Err(shape_err(op, a, b));
    }
    let data = a.data.iter().zip(&b.data).map(|(x, y)| f(x, y)).collect::<KResult<Vec<_>>>()?;
    Ok(Matrix::new(a.rows, a.cols, data))
}

pub fn map(a: &Matrix, f: impl Fn(&Num) -> KResult<Num>) -> KResult<Matrix> {
    Ok(Matrix::new(a.rows, a.cols, a.data.iter().map(f).collect::<KResult<Vec<_>>>()?))
}

pub fn transpose(a: &Matrix) -> Matrix {
    Matrix::from_fn(a.cols, a.rows, |r, c| Ok(a.get(c, r).clone())).unwrap()
}
pub fn adjoint(a: &Matrix) -> Matrix {
    Matrix::from_fn(a.cols, a.rows, |r, c| Ok(a.get(c, r).conj())).unwrap()
}
pub fn identity(n: usize) -> KResult<Matrix> {
    check_dense(n, n)?;
    Matrix::from_fn(n, n, |r, c| Ok(Num::int((r == c) as i64)))
}
pub fn trace(a: &Matrix) -> KResult<Num> {
    if a.rows != a.cols {
        return Err(Diagnostic::eval(format!("trace needs a square matrix, got {}×{}", a.rows, a.cols)));
    }
    (0..a.rows).try_fold(Num::int(0), |acc, i| acc.add(a.get(i, i)))
}

pub fn kron(a: &Matrix, b: &Matrix) -> KResult<Matrix> {
    let (r, c) = (a.rows.saturating_mul(b.rows), a.cols.saturating_mul(b.cols));
    check_dense(r, c)?;
    Matrix::from_fn(r, c, |i, j| a.get(i / b.rows, j / b.cols).mul(b.get(i % b.rows, j % b.cols)))
}

fn div_exact(a: &Num, b: &Num) -> KResult<Num> {
    a.div(b)?.ok_or_else(|| {
        Diagnostic::unsupported("exact division has no closed form for these radicals")
            .with_hint("evaluate numerically with N(A, digits) or fast(A)")
    })
}

/// Choose pivot row in column `col` starting at `from`.
fn pivot(m: &[Vec<Num>], col: usize, from: usize) -> KResult<Option<usize>> {
    let exact = m.iter().all(|r| r.iter().all(|x| x.family() == Family::Exact));
    if exact {
        return Ok((from..m.len()).find(|&r| !m[r][col].is_zero()));
    }
    let mut best: Option<(usize, f64)> = None;
    for (r, row) in m.iter().enumerate().skip(from) {
        let (re, im) = row[col].to_f64_pair();
        let mag = re.hypot(im);
        let mag = if mag == 0.0 && !row[col].is_zero() { f64::MIN_POSITIVE } else { mag };
        if best.map(|(_, b)| mag > b).unwrap_or(mag > 0.0) {
            best = Some((r, mag));
        }
    }
    Ok(best.map(|(r, _)| r))
}

/// Determinant by Gaussian elimination (exact for exact input).
// Row updates read the pivot row while writing another row, so index loops are clearer.
#[allow(clippy::needless_range_loop)]
pub fn det(a: &Matrix) -> KResult<Num> {
    if a.rows != a.cols {
        return Err(Diagnostic::eval(format!("det needs a square matrix, got {}×{}", a.rows, a.cols)));
    }
    let n = a.rows;
    let mut m: Vec<Vec<Num>> = (0..n).map(|r| (0..n).map(|c| a.get(r, c).clone()).collect()).collect();
    let mut d = Num::int(1);
    for col in 0..n {
        let Some(p) = pivot(&m, col, col)? else { return Ok(zero_like(a)) };
        if p != col {
            m.swap(p, col);
            d = d.neg();
        }
        let pv = m[col][col].clone();
        d = d.mul(&pv)?;
        for r in col + 1..n {
            if m[r][col].is_zero() {
                continue;
            }
            let f = div_exact(&m[r][col], &pv)?;
            for c in col..n {
                let t = f.mul(&m[col][c])?;
                m[r][c] = m[r][c].sub(&t)?;
            }
        }
    }
    Ok(d)
}

fn zero_like(a: &Matrix) -> Num {
    match a.data.first().map(|x| x.family()) {
        Some(Family::Fast) => Num::F(0.0),
        Some(Family::Big) => Num::Big(BigF::zero(a.data[0].precision().unwrap())),
        _ => Num::int(0),
    }
}

/// Solve A X = B for square, nonsingular A (B may have several columns).
#[allow(clippy::needless_range_loop)]
pub fn solve(a: &Matrix, b: &Matrix) -> KResult<Matrix> {
    if a.rows != a.cols {
        return Err(Diagnostic::unsupported(format!("solve needs a square A, got {}×{}", a.rows, a.cols)).with_hint("least squares (lstsq) is planned for milestone 2"));
    }
    if b.rows != a.rows {
        return Err(shape_err("solve", a, b));
    }
    let n = a.rows;
    let k = b.cols;
    let mut m: Vec<Vec<Num>> = (0..n).map(|r| (0..n).map(|c| a.get(r, c).clone()).chain((0..k).map(|c| b.get(r, c).clone())).collect()).collect();
    for col in 0..n {
        let p = pivot(&m, col, col)?.ok_or_else(|| Diagnostic::domain("matrix is singular").with_hint("check for linearly dependent rows; det(A) == 0"))?;
        m.swap(p, col);
        let pv = m[col][col].clone();
        for r in 0..n {
            if r == col || m[r][col].is_zero() {
                continue;
            }
            let f = div_exact(&m[r][col], &pv)?;
            for c in col..n + k {
                let t = f.mul(&m[col][c])?;
                m[r][c] = m[r][c].sub(&t)?;
            }
        }
    }
    Matrix::from_fn(n, k, |r, c| div_exact(&m[r][n + c], &m[r][r]))
}

pub fn inverse(a: &Matrix) -> KResult<Matrix> {
    solve(a, &identity(a.rows)?)
}

/// Partial trace keeping the subsystems in `keep` (indices into `dims`, 0 = leftmost factor).
pub fn partial_trace(rho: &Matrix, keep: &[usize], dims: &[usize]) -> KResult<Matrix> {
    let total: usize = dims.iter().product();
    if rho.rows != total || rho.cols != total {
        return Err(Diagnostic::eval(format!("partial_trace: density matrix is {}×{} but dims {:?} imply {}×{}", rho.rows, rho.cols, dims, total, total)));
    }
    if let Some(&bad) = keep.iter().find(|&&k| k >= dims.len()) {
        return Err(Diagnostic::eval(format!("partial_trace: subsystem {bad} does not exist (there are {})", dims.len())));
    }
    let traced: Vec<usize> = (0..dims.len()).filter(|i| !keep.contains(i)).collect();
    let kd: usize = keep.iter().map(|&i| dims[i]).product();
    let td: usize = traced.iter().map(|&i| dims[i]).product();
    // strides in the full index (row-major, leftmost most significant)
    let mut stride = vec![1usize; dims.len()];
    for i in (0..dims.len().saturating_sub(1)).rev() {
        stride[i] = stride[i + 1] * dims[i + 1];
    }
    let compose = |sub: &[usize], mut idx: usize| -> usize {
        // decode idx into the digits of the subsystems listed in `sub`
        let mut full = 0;
        for &s in sub.iter().rev() {
            full += (idx % dims[s]) * stride[s];
            idx /= dims[s];
        }
        full
    };
    Matrix::from_fn(kd, kd, |a, b| {
        let mut acc = Num::int(0);
        for t in 0..td {
            let ti = compose(&traced, t);
            acc = acc.add(rho.get(compose(keep, a) + ti, compose(keep, b) + ti))?;
        }
        Ok(acc)
    })
}

// ------------------------------------------------------------------------------------------
// Hermitian eigensolver
// ------------------------------------------------------------------------------------------

trait JReal: Clone {
    fn zero(&self) -> Self;
    fn one(&self) -> Self;
    fn add(&self, o: &Self) -> Self;
    fn sub(&self, o: &Self) -> Self;
    fn mul(&self, o: &Self) -> Self;
    fn div(&self, o: &Self) -> Self;
    fn sqrt(&self) -> Self;
    fn abs(&self) -> Self;
    fn lt(&self, o: &Self) -> bool;
    fn is_neg(&self) -> bool;
    fn eps(&self) -> Self;
}

impl JReal for f64 {
    fn zero(&self) -> Self { 0.0 }
    fn one(&self) -> Self { 1.0 }
    fn add(&self, o: &Self) -> Self { self + o }
    fn sub(&self, o: &Self) -> Self { self - o }
    fn mul(&self, o: &Self) -> Self { self * o }
    fn div(&self, o: &Self) -> Self { self / o }
    fn sqrt(&self) -> Self { f64::sqrt(*self) }
    fn abs(&self) -> Self { f64::abs(*self) }
    fn lt(&self, o: &Self) -> bool { self < o }
    fn is_neg(&self) -> bool { *self < 0.0 }
    fn eps(&self) -> Self { f64::EPSILON }
}

/// DBig at a fixed working precision (in digits).
#[derive(Clone)]
struct D(DBig, usize);
impl D {
    fn new(v: DBig, w: usize) -> D {
        D(v.with_precision(w).value(), w)
    }
}
impl JReal for D {
    fn zero(&self) -> Self { D::new(DBig::ZERO, self.1) }
    fn one(&self) -> Self { D::new(DBig::ONE, self.1) }
    fn add(&self, o: &Self) -> Self { D::new(self.0.clone() + o.0.clone(), self.1) }
    fn sub(&self, o: &Self) -> Self { D::new(self.0.clone() - o.0.clone(), self.1) }
    fn mul(&self, o: &Self) -> Self { D::new(self.0.clone() * o.0.clone(), self.1) }
    fn div(&self, o: &Self) -> Self { D::new(self.0.clone() / o.0.clone(), self.1) }
    fn sqrt(&self) -> Self { if self.0.repr().is_zero() { self.clone() } else { D::new(self.0.sqrt(), self.1) } }
    fn abs(&self) -> Self { D(self.0.clone().abs(), self.1) }
    fn lt(&self, o: &Self) -> bool { self.0 < o.0 }
    fn is_neg(&self) -> bool { self.0 < DBig::ZERO }
    fn eps(&self) -> Self {
        D::new(DBig::from_parts(1.into(), -(self.1 as isize) + 2), self.1)
    }
}

/// Cyclic Jacobi on a real symmetric matrix (row-major, n×n). Returns (eigenvalues, V columns, sweeps).
fn jacobi<T: JReal>(mut a: Vec<T>, n: usize, cancel: &AtomicBool) -> KResult<(Vec<T>, Vec<T>, usize)> {
    let z = a[0].zero();
    let one = a[0].one();
    let mut v: Vec<T> = (0..n * n).map(|i| if i / n == i % n { one.clone() } else { z.clone() }).collect();
    let fro = a.iter().fold(z.clone(), |acc, x| acc.add(&x.mul(x))).sqrt();
    let tol = fro.mul(&z.eps());
    let two = one.add(&one);
    for sweep in 0..100 {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::eval::cancelled());
        }
        let mut rotated = false;
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p * n + q].clone();
                if !tol.lt(&apq.abs()) {
                    continue;
                }
                rotated = true;
                let theta = a[q * n + q].sub(&a[p * n + p]).div(&two.mul(&apq));
                let at = theta.abs();
                let mut t = one.div(&at.add(&at.mul(&at).add(&one).sqrt()));
                if theta.is_neg() {
                    t = z.sub(&t);
                }
                let c = one.div(&t.mul(&t).add(&one).sqrt());
                let s = t.mul(&c);
                for k in 0..n {
                    let (akp, akq) = (a[k * n + p].clone(), a[k * n + q].clone());
                    a[k * n + p] = c.mul(&akp).sub(&s.mul(&akq));
                    a[k * n + q] = s.mul(&akp).add(&c.mul(&akq));
                    let (vkp, vkq) = (v[k * n + p].clone(), v[k * n + q].clone());
                    v[k * n + p] = c.mul(&vkp).sub(&s.mul(&vkq));
                    v[k * n + q] = s.mul(&vkp).add(&c.mul(&vkq));
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p * n + k].clone(), a[q * n + k].clone());
                    a[p * n + k] = c.mul(&apk).sub(&s.mul(&aqk));
                    a[q * n + k] = s.mul(&apk).add(&c.mul(&aqk));
                }
            }
        }
        if !rotated {
            let vals = (0..n).map(|i| a[i * n + i].clone()).collect();
            return Ok((vals, v, sweep));
        }
    }
    Err(Diagnostic::eval("Jacobi eigensolver did not converge in 100 sweeps").with_hint("check that the matrix is Hermitian and finite"))
}

pub struct Eigh {
    pub values: Vec<Num>,
    /// eigenvectors as columns
    pub vectors: Matrix,
    pub sweeps: usize,
}

fn is_hermitian(a: &Matrix) -> KResult<bool> {
    for i in 0..a.rows {
        for j in i..a.cols {
            let d = a.get(i, j).sub(&a.get(j, i).conj())?;
            if d.is_zero() {
                continue;
            }
            if d.family() == Family::Exact {
                return Ok(false);
            }
            // inexact: allow a difference at the level of the working precision
            let (x, y) = d.to_f64_pair();
            let (p, q) = a.get(i, j).to_f64_pair();
            let scale = p.hypot(q).max(1e-300);
            let rel = x.hypot(y) / scale;
            let tol = match d.precision() { Some(pr) => 10f64.powi(-(pr as i32).min(300) + 2), None => 1e-12 };
            if rel > tol {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Hermitian eigensystem. Exact input is evaluated at `prec` digits (arbitrary precision);
/// binary64 input uses the binary64 kernel. Eigenvalues are returned in ascending order.
pub fn eigh(a: &Matrix, prec: u32, cancel: &AtomicBool) -> KResult<Eigh> {
    if a.rows != a.cols {
        return Err(Diagnostic::eval(format!("eigh needs a square matrix, got {}×{}", a.rows, a.cols)));
    }
    if a.rows == 0 {
        return Err(Diagnostic::eval("eigh of an empty matrix"));
    }
    if !is_hermitian(a)? {
        return Err(Diagnostic::domain("eigh requires a Hermitian (self-adjoint) matrix").with_hint("check that A == dagger(A); a general eigensolver is planned for milestone 2"));
    }
    let n = a.rows;
    if n > 2000 {
        return Err(Diagnostic::limit("dense eigh is limited to 2000×2000 in this build"));
    }
    let fast = a.data.iter().any(|x| x.family() == Family::Fast);
    if fast && a.data.iter().any(|x| x.family() == Family::Big) {
        return Err(crate::num::mixing_error());
    }
    let complex = a.data.iter().any(|x| x.is_complex());
    // effective precision: min of input precisions (exact entries count as `prec`)
    let p = a.data.iter().filter_map(|x| x.precision()).min().unwrap_or(prec).min(prec.max(a.data.iter().filter_map(|x| x.precision()).max().unwrap_or(prec)));
    let p = if a.data.iter().all(|x| x.family() == Family::Exact) { prec } else { p };
    let m = if complex { 2 * n } else { n };

    // Build the real symmetric problem.
    let entry = |i: usize, j: usize| -> (Num, Num) {
        let z = a.get(i, j);
        (z.re(), z.im())
    };
    let build = |re_of: &dyn Fn(&Num) -> KResult<Num>| -> KResult<Vec<Num>> {
        let mut out = Vec::with_capacity(m * m);
        for r in 0..m {
            for c in 0..m {
                let v = if !complex {
                    a.get(r, c).clone()
                } else {
                    let (ri, ci) = (r % n, c % n);
                    let (re, im) = entry(ri, ci);
                    match (r < n, c < n) {
                        (true, true) | (false, false) => re,
                        (true, false) => im.neg(),
                        (false, true) => im,
                    }
                };
                out.push(re_of(&v)?);
            }
        }
        Ok(out)
    };

    if fast {
        let mm = build(&|x| Ok(x.to_fast()))?;
        let arr: Vec<f64> = mm.iter().map(|x| x.to_f64_pair().0).collect();
        let (vals, v, sweeps) = jacobi(arr, m, cancel)?;
        let (vl, vecs_f) = pick(&vals, &v, m, n, complex, |x| *x);
        let values: Vec<Num> = vl.into_iter().map(Num::F).collect();
        let vectors = Matrix::from_fn(n, n, |r, c| {
            let (re, im) = vecs_f[c][r];
            Ok(if complex { Num::C(re, im) } else { Num::F(re) })
        })?;
        return Ok(Eigh { values, vectors, sweeps });
    }
    let work = ctx_digits(p) + 4;
    let mm = build(&|x| x.to_big(p))?;
    let arr: Vec<D> = mm
        .iter()
        .map(|x| match x {
            Num::Big(b) => D::new(b.v.clone(), work),
            Num::BigC(re, _) => D::new(re.v.clone(), work),
            _ => unreachable!(),
        })
        .collect();
    let (vals, v, sweeps) = jacobi(arr, m, cancel)?;
    let to_b = |d: &D| BigF::from_dbig(d.0.clone(), p);
    let (vl, vc) = pick(&vals, &v, m, n, complex, |d: &D| d.0.to_f64().value());
    let vecs_b: Vec<Vec<(BigF, BigF)>> = vc.iter().map(|col| col.iter().map(|(re, im)| (to_b(re), to_b(im))).collect()).collect();
    let values: Vec<Num> = vl.iter().map(|d| Num::Big(to_b(d))).collect();
    let vectors = Matrix::from_fn(n, n, |r, c| {
        let (re, im) = &vecs_b[c][r];
        Ok(if complex { Num::BigC(re.clone(), im.clone()) } else { Num::Big(re.clone()) })
    })?;
    Ok(Eigh { values, vectors, sweeps })
}

/// Sort eigenpairs ascending and, for the complex embedding, select n of the 2n
/// (each eigenvalue appears twice; choose a linearly independent complex set).
#[allow(clippy::type_complexity)]
fn pick<T: JReal>(vals: &[T], v: &[T], m: usize, n: usize, complex: bool, to_f: impl Fn(&T) -> f64) -> (Vec<T>, Vec<Vec<(T, T)>>) {
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&i, &j| {
        if vals[i].lt(&vals[j]) {
            std::cmp::Ordering::Less
        } else if vals[j].lt(&vals[i]) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let z = vals[0].zero();
    if !complex {
        let values = order.iter().map(|&i| vals[i].clone()).collect();
        let vecs = order.iter().map(|&c| (0..n).map(|r| (v[r * m + c].clone(), z.clone())).collect()).collect();
        return (values, vecs);
    }
    // complex: column [u; w] ↦ u + i w ; greedy Gram–Schmidt selection (binary64 test)
    let mut chosen_vals = Vec::new();
    let mut chosen: Vec<Vec<(T, T)>> = Vec::new();
    let mut basis_f: Vec<Vec<(f64, f64)>> = Vec::new();
    for &c in &order {
        if chosen.len() == n {
            break;
        }
        let col: Vec<(T, T)> = (0..n).map(|r| (v[r * m + c].clone(), v[(r + n) * m + c].clone())).collect();
        let mut f: Vec<(f64, f64)> = col.iter().map(|(a, b)| (to_f(a), to_f(b))).collect();
        for b in &basis_f {
            // proj coefficient <b, f>
            let (mut pr, mut pi) = (0.0, 0.0);
            for (x, y) in b.iter().zip(&f) {
                pr += x.0 * y.0 + x.1 * y.1;
                pi += x.0 * y.1 - x.1 * y.0;
            }
            for (k, x) in b.iter().enumerate() {
                f[k].0 -= pr * x.0 - pi * x.1;
                f[k].1 -= pr * x.1 + pi * x.0;
            }
        }
        let nrm = f.iter().map(|x| x.0 * x.0 + x.1 * x.1).sum::<f64>().sqrt();
        if nrm < 0.5 {
            continue; // the partner [-w; u] of an already chosen vector
        }
        basis_f.push(f.iter().map(|x| (x.0 / nrm, x.1 / nrm)).collect());
        // normalise the high-precision vector too (its norm is 1 for an isolated eigenvalue)
        chosen_vals.push(vals[c].clone());
        chosen.push(col);
    }
    (chosen_vals, chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bigf::BigF;

    fn big(s: &str, p: u32) -> Num {
        Num::Big(BigF::parse(s, p).unwrap())
    }

    #[test]
    fn nearly_degenerate_100_digits() {
        let c = AtomicBool::new(false);
        let h = Matrix::new(2, 2, vec![big("1", 100), big("1e-80", 100), big("1e-80", 100), big("1", 100)]);
        let e = eigh(&h, 100, &c).unwrap();
        let gap = e.values[1].sub(&e.values[0]).unwrap();
        let rel = gap.sub(&big("2e-80", 100)).unwrap().div(&big("2e-80", 100)).unwrap().unwrap();
        let (r, _) = rel.to_f64_pair();
        assert!(r.abs() < 1e-15, "gap {}", gap.display(30));
        assert!(e.values[0].display(100).starts_with("0.9999999999"));
    }

    #[test]
    fn complex_hermitian_pauli_y() {
        let c = AtomicBool::new(false);
        let y = Matrix::new(2, 2, vec![Num::int(0), Num::i().neg(), Num::i(), Num::int(0)]);
        let e = eigh(&y, 50, &c).unwrap();
        assert_eq!(e.values.len(), 2);
        assert!(e.values[0].display(20) == "-1" && e.values[1].display(20) == "1", "{:?}", e.values.iter().map(|v| v.display(20)).collect::<Vec<_>>());
        // residual check ||Y v - λ v|| for each column
        for k in 0..2 {
            for r in 0..2 {
                let mut acc = Num::int(0);
                for j in 0..2 {
                    acc = acc.add(&y.get(r, j).mul(e.vectors.get(j, k)).unwrap()).unwrap();
                }
                let res = acc.sub(&e.values[k].mul(e.vectors.get(r, k)).unwrap()).unwrap();
                let (a, b) = res.to_f64_pair();
                assert!(a.hypot(b) < 1e-40);
            }
        }
    }

    #[test]
    fn fast_eigh_3x3() {
        let c = AtomicBool::new(false);
        let m = Matrix::new(3, 3, [2., -1., 0., -1., 2., -1., 0., -1., 2.].iter().map(|x| Num::F(*x)).collect());
        let e = eigh(&m, 16, &c).unwrap();
        let want = [2.0 - 2f64.sqrt(), 2.0, 2.0 + 2f64.sqrt()];
        for (v, w) in e.values.iter().zip(want) {
            assert!((v.to_f64_pair().0 - w).abs() < 1e-12);
        }
    }

    #[test]
    fn exact_det_and_solve() {
        let a = Matrix::new(2, 2, vec![Num::int(2), Num::int(1), Num::int(1), Num::int(3)]);
        assert_eq!(det(&a).unwrap().display(10), "5");
        let b = Matrix::new(2, 1, vec![Num::int(1), Num::int(2)]);
        let x = solve(&a, &b).unwrap();
        assert_eq!(x.get(0, 0).display(10), "1/5");
        assert_eq!(x.get(1, 0).display(10), "3/5");
        let s = Matrix::new(2, 2, vec![Num::int(1), Num::int(2), Num::int(2), Num::int(4)]);
        assert!(solve(&s, &b).is_err());
    }
}
