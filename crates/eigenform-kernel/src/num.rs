//! Scalar numbers and the **single** definition of mixed-mode promotion.
//!
//! Promotion table (see also docs/precision-contract.md):
//!
//! | lhs \ rhs    | Exact            | BigFloat[q]        | f64                     |
//! |--------------|------------------|--------------------|-------------------------|
//! | Exact        | Exact            | BigFloat[q]        | f64                     |
//! | BigFloat[p]  | BigFloat[p]      | BigFloat[min(p,q)] | **error** (explicit `fast()` / `bigfloat()` required) |
//! | f64          | f64              | **error**          | f64                     |
//!
//! Real and complex combine to complex. Exact inputs carry no uncertainty, so converting
//! them to BigFloat at precision q loses nothing; inexact inputs keep their own precision
//! (a result can never claim more digits than its least precise input).
//!
//! Singularities: exact and BigFloat division by zero is a domain error. f64 follows IEEE-754
//! (±inf / NaN) and the result is flagged as non-finite in its display.

use crate::bigf::BigF;
use crate::error::{Diagnostic, KResult};
use crate::exact::{Surd, GQ};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use serde_json::{json, Value as Json};
use std::cmp::Ordering;

#[derive(Clone, Debug)]
pub enum Num {
    Exact(Surd),
    Big(BigF),
    BigC(BigF, BigF),
    F(f64),
    C(f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Exact,
    Big,
    Fast,
}

pub fn mixing_error() -> Diagnostic {
    Diagnostic::domain("cannot mix arbitrary-precision and machine (binary64) numbers implicitly")
        .with_hint("convert explicitly: fast(x) to accept binary64, or bigfloat(\"…\") / N(x, digits) to stay high precision")
}

impl Num {
    pub fn int(n: i64) -> Num {
        Num::Exact(Surd::from_int(n.into()))
    }
    pub fn rational(r: BigRational) -> Num {
        Num::Exact(Surd::from_rational(r))
    }
    pub fn i() -> Num {
        Num::Exact(Surd::i())
    }
    pub fn family(&self) -> Family {
        match self {
            Num::Exact(_) => Family::Exact,
            Num::Big(_) | Num::BigC(..) => Family::Big,
            Num::F(_) | Num::C(..) => Family::Fast,
        }
    }
    pub fn precision(&self) -> Option<u32> {
        match self {
            Num::Big(b) => Some(b.prec),
            Num::BigC(a, b) => Some(a.prec.min(b.prec)),
            _ => None,
        }
    }
    pub fn is_complex(&self) -> bool {
        match self {
            Num::Exact(s) => !s.is_real(),
            Num::BigC(..) | Num::C(..) => true,
            _ => false,
        }
    }
    pub fn is_zero(&self) -> bool {
        match self {
            Num::Exact(s) => s.is_zero(),
            Num::Big(b) => b.is_zero(),
            Num::BigC(a, b) => a.is_zero() && b.is_zero(),
            Num::F(x) => *x == 0.0,
            Num::C(a, b) => *a == 0.0 && *b == 0.0,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Num::Exact(s) => s.as_integer()?.to_i64(),
            Num::F(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => Some(*x as i64),
            Num::Big(b) => {
                let r = b.to_rational();
                if r.is_integer() { r.to_integer().to_i64() } else { None }
            }
            _ => None,
        }
    }

    // ---------- conversions ----------

    pub fn to_big(&self, prec: u32) -> KResult<Num> {
        Ok(match self {
            Num::Exact(s) => {
                let (re, im) = s.to_bigf(prec);
                if s.is_real() { Num::Big(re) } else { Num::BigC(re, im) }
            }
            Num::Big(b) => Num::Big(BigF { v: b.v.clone(), prec: b.prec.min(prec) }),
            Num::BigC(a, b) => Num::BigC(BigF { v: a.v.clone(), prec: a.prec.min(prec) }, BigF { v: b.v.clone(), prec: b.prec.min(prec) }),
            // Binary64 values are exact binary fractions; precision cannot exceed ~16 digits.
            Num::F(x) => Num::Big(BigF::from_f64(*x, prec.min(16))),
            Num::C(a, b) => Num::BigC(BigF::from_f64(*a, prec.min(16)), BigF::from_f64(*b, prec.min(16))),
        })
    }
    pub fn to_fast(&self) -> Num {
        match self {
            Num::Exact(s) => {
                let (re, im) = s.to_f64();
                if s.is_real() { Num::F(re) } else { Num::C(re, im) }
            }
            Num::Big(b) => Num::F(b.to_f64()),
            Num::BigC(a, b) => Num::C(a.to_f64(), b.to_f64()),
            other => other.clone(),
        }
    }
    pub fn to_f64_pair(&self) -> (f64, f64) {
        match self.to_fast() {
            Num::F(x) => (x, 0.0),
            Num::C(a, b) => (a, b),
            _ => unreachable!(),
        }
    }
    fn to_bigc(&self) -> (BigF, BigF) {
        match self {
            Num::Big(b) => (b.clone(), BigF::zero(b.prec)),
            Num::BigC(a, b) => (a.clone(), b.clone()),
            _ => unreachable!("to_bigc on non-big"),
        }
    }
    fn to_c(&self) -> (f64, f64) {
        match self {
            Num::F(x) => (*x, 0.0),
            Num::C(a, b) => (*a, *b),
            _ => unreachable!(),
        }
    }

    /// Bring two numbers into a common family following the promotion table.
    pub fn unify(a: &Num, b: &Num) -> KResult<(Num, Num)> {
        use Family::*;
        Ok(match (a.family(), b.family()) {
            (Exact, Exact) | (Big, Big) | (Fast, Fast) => (a.clone(), b.clone()),
            (Exact, Big) => (a.to_big(b.precision().unwrap())?, b.clone()),
            (Big, Exact) => (a.clone(), b.to_big(a.precision().unwrap())?),
            (Exact, Fast) => (a.to_fast(), b.clone()),
            (Fast, Exact) => (a.clone(), b.to_fast()),
            (Big, Fast) | (Fast, Big) => return Err(mixing_error()),
        })
    }

    // ---------- arithmetic ----------

    pub fn add(&self, o: &Num) -> KResult<Num> {
        let (a, b) = Num::unify(self, o)?;
        Ok(match (&a, &b) {
            (Num::Exact(x), Num::Exact(y)) => Num::Exact(x.add(y)),
            (Num::Big(x), Num::Big(y)) => Num::Big(x.add(y)),
            (Num::F(x), Num::F(y)) => Num::F(x + y),
            _ if a.family() == Family::Big => {
                let ((p, q), (r, s)) = (a.to_bigc(), b.to_bigc());
                Num::BigC(p.add(&r), q.add(&s))
            }
            _ => {
                let ((p, q), (r, s)) = (a.to_c(), b.to_c());
                Num::C(p + r, q + s)
            }
        })
    }
    pub fn neg(&self) -> Num {
        match self {
            Num::Exact(x) => Num::Exact(x.neg()),
            Num::Big(x) => Num::Big(x.neg()),
            Num::BigC(a, b) => Num::BigC(a.neg(), b.neg()),
            Num::F(x) => Num::F(-x),
            Num::C(a, b) => Num::C(-a, -b),
        }
    }
    pub fn sub(&self, o: &Num) -> KResult<Num> {
        let (a, b) = Num::unify(self, o)?;
        Ok(match (&a, &b) {
            (Num::Exact(x), Num::Exact(y)) => Num::Exact(x.sub(y)),
            (Num::Big(x), Num::Big(y)) => Num::Big(x.sub(y)),
            (Num::F(x), Num::F(y)) => Num::F(x - y),
            _ if a.family() == Family::Big => {
                let ((p, q), (r, s)) = (a.to_bigc(), b.to_bigc());
                Num::BigC(p.sub(&r), q.sub(&s))
            }
            _ => {
                let ((p, q), (r, s)) = (a.to_c(), b.to_c());
                Num::C(p - r, q - s)
            }
        })
    }
    pub fn mul(&self, o: &Num) -> KResult<Num> {
        let (a, b) = Num::unify(self, o)?;
        Ok(match (&a, &b) {
            (Num::Exact(x), Num::Exact(y)) => Num::Exact(x.mul(y)),
            (Num::Big(x), Num::Big(y)) => Num::Big(x.mul(y)),
            (Num::F(x), Num::F(y)) => Num::F(x * y),
            _ if a.family() == Family::Big => {
                let ((p, q), (r, s)) = (a.to_bigc(), b.to_bigc());
                if q.is_zero() {
                    Num::BigC(p.mul(&r), p.mul(&s))
                } else if s.is_zero() {
                    Num::BigC(p.mul(&r), q.mul(&r))
                } else {
                    Num::BigC(p.mul(&r).sub(&q.mul(&s)), p.mul(&s).add(&q.mul(&r)))
                }
            }
            _ => {
                let ((p, q), (r, s)) = (a.to_c(), b.to_c());
                Num::C(p * r - q * s, p * s + q * r)
            }
        })
    }
    /// Division. `Ok(None)` means the exact quotient has no closed form in the exact ring
    /// (the caller keeps it as an unevaluated expression).
    pub fn div(&self, o: &Num) -> KResult<Option<Num>> {
        let (a, b) = Num::unify(self, o)?;
        if b.is_zero() && b.family() != Family::Fast {
            return Err(Diagnostic::domain("division by zero").with_hint("check the denominator; poles are not evaluated in Exact or BigFloat mode"));
        }
        Ok(Some(match (&a, &b) {
            (Num::Exact(x), Num::Exact(y)) => match y.inv() {
                Some(inv) => Num::Exact(x.mul(&inv)),
                None => return Ok(None),
            },
            (Num::Big(x), Num::Big(y)) => Num::Big(x.div(y)?),
            (Num::F(x), Num::F(y)) => Num::F(x / y),
            _ if a.family() == Family::Big => {
                let ((p, q), (r, s)) = (a.to_bigc(), b.to_bigc());
                if s.is_zero() {
                    Num::BigC(p.div(&r)?, q.div(&r)?)
                } else {
                    let d = r.mul(&r).add(&s.mul(&s));
                    Num::BigC(p.mul(&r).add(&q.mul(&s)).div(&d)?, q.mul(&r).sub(&p.mul(&s)).div(&d)?)
                }
            }
            _ => {
                let ((p, q), (r, s)) = (a.to_c(), b.to_c());
                let d = r * r + s * s;
                Num::C((p * r + q * s) / d, (q * r - p * s) / d)
            }
        }))
    }

    /// Power. `Ok(None)`: no closed exact form.
    pub fn pow(&self, e: &Num) -> KResult<Option<Num>> {
        // integer exponent: exact repeated squaring in every family
        if let Some(n) = e.as_i64() {
            return self.powi(n).map(Some);
        }
        match (self, e) {
            (Num::Exact(x), Num::Exact(y)) => {
                // rational exponent with denominator 2: sqrt
                if let Some(r) = y.as_rational() {
                    if *r.denom() == BigInt::from(2) {
                        if let Some(root) = x.sqrt() {
                            let n = r.numer().to_i64().ok_or_else(|| Diagnostic::limit("exponent too large"))?;
                            return Ok(root.pow_int(n).map(Num::Exact));
                        }
                    }
                }
                Ok(None)
            }
            _ => {
                let (a, b) = Num::unify(self, e)?;
                // z^w = exp(w ln z), principal branch
                if let (Num::Big(x), Num::Big(y)) = (&a, &b) {
                    if !x.is_negative() {
                        if x.is_zero() {
                            return Ok(Some(Num::Big(BigF::zero(x.prec.min(y.prec)))));
                        }
                        return Ok(Some(Num::Big(y.mul(&x.ln()?).exp()?)));
                    }
                }
                if let (Num::F(x), Num::F(y)) = (&a, &b) {
                    if *x >= 0.0 {
                        return Ok(Some(Num::F(x.powf(*y))));
                    }
                }
                let l = a.ln()?.ok_or_else(|| Diagnostic::domain("logarithm undefined"))?;
                Ok(Some(b.mul(&l)?.exp()?.unwrap()))
            }
        }
    }

    pub fn powi(&self, n: i64) -> KResult<Num> {
        if n.unsigned_abs() > 1_000_000 {
            return Err(Diagnostic::limit(format!("integer exponent {n} exceeds the supported bound 10^6")));
        }
        match self {
            Num::Exact(x) => {
                if x.is_zero() && n < 0 {
                    return Err(Diagnostic::domain("0 raised to a negative power"));
                }
                // size guard: estimate result bits
                if let Some(r) = x.as_rational() {
                    let bits = r.numer().bits().max(r.denom().bits()) as u128 * n.unsigned_abs() as u128;
                    if bits > 64_000_000 {
                        return Err(Diagnostic::limit("exact power would exceed the 64-Mbit integer size budget").with_hint("use N(x, digits) for a high-precision approximation"));
                    }
                }
                x.pow_int(n).map(Num::Exact).ok_or_else(|| Diagnostic::unsupported("exact inverse not representable"))
            }
            Num::Big(b) => Ok(Num::Big(b.powi(n)?)),
            Num::F(x) => Ok(Num::F(x.powi(n as i32))),
            _ => {
                // complex: binary exponentiation via mul
                let mut acc = match self.family() {
                    Family::Big => Num::Big(BigF::one(self.precision().unwrap())),
                    _ => Num::F(1.0),
                };
                let mut b = self.clone();
                let mut e = n.unsigned_abs();
                while e > 0 {
                    if e & 1 == 1 {
                        acc = acc.mul(&b)?;
                    }
                    e >>= 1;
                    if e > 0 {
                        b = b.mul(&b)?;
                    }
                }
                if n < 0 {
                    let one = match acc.family() {
                        Family::Big => Num::Big(BigF::one(acc.precision().unwrap())),
                        _ => Num::F(1.0),
                    };
                    one.div(&acc).map(|o| o.unwrap())
                } else {
                    Ok(acc)
                }
            }
        }
    }

    pub fn conj(&self) -> Num {
        match self {
            Num::Exact(x) => Num::Exact(x.conj()),
            Num::BigC(a, b) => Num::BigC(a.clone(), b.neg()),
            Num::C(a, b) => Num::C(*a, -b),
            o => o.clone(),
        }
    }
    pub fn re(&self) -> Num {
        match self {
            Num::Exact(x) => Num::Exact(x.re()),
            Num::BigC(a, _) => Num::Big(a.clone()),
            Num::C(a, _) => Num::F(*a),
            o => o.clone(),
        }
    }
    pub fn im(&self) -> Num {
        match self {
            Num::Exact(x) => Num::Exact(x.im()),
            Num::BigC(_, b) => Num::Big(b.clone()),
            Num::Big(b) => Num::Big(BigF::zero(b.prec)),
            Num::C(_, b) => Num::F(*b),
            Num::F(_) => Num::F(0.0),
        }
    }
    /// |z|²  (exact for exact inputs)
    pub fn abs2(&self) -> KResult<Num> {
        self.mul(&self.conj()).map(|n| n.re())
    }

    pub fn abs(&self) -> KResult<Option<Num>> {
        match self {
            Num::Exact(x) => {
                if x.is_real() {
                    if let Some(r) = x.as_rational() {
                        return Ok(Some(Num::rational(r.abs())));
                    }
                    let s = self.sign_real()?;
                    return Ok(Some(if s == Ordering::Less { self.neg() } else { self.clone() }));
                }
                Ok(self.abs2()?.sqrt_exact())
            }
            Num::Big(b) => Ok(Some(Num::Big(b.abs()))),
            Num::BigC(a, b) => Ok(Some(Num::Big(a.mul(a).add(&b.mul(b)).sqrt()?))),
            Num::F(x) => Ok(Some(Num::F(x.abs()))),
            Num::C(a, b) => Ok(Some(Num::F(a.hypot(*b)))),
        }
    }

    fn sqrt_exact(&self) -> Option<Num> {
        match self {
            Num::Exact(x) => x.sqrt().map(Num::Exact),
            _ => None,
        }
    }

    /// Sign of a real number (exact values compared numerically at 60 digits; exact zero is exact).
    pub fn sign_real(&self) -> KResult<Ordering> {
        Ok(match self {
            Num::Exact(x) => {
                if x.is_zero() {
                    Ordering::Equal
                } else if let Some(r) = x.as_rational() {
                    r.cmp(&BigRational::zero())
                } else {
                    let (re, _) = x.to_bigf(60);
                    if re.is_negative() { Ordering::Less } else { Ordering::Greater }
                }
            }
            Num::Big(b) => {
                if b.is_zero() { Ordering::Equal } else if b.is_negative() { Ordering::Less } else { Ordering::Greater }
            }
            Num::F(x) => x.partial_cmp(&0.0).ok_or_else(|| Diagnostic::domain("comparison with NaN"))?,
            _ => return Err(Diagnostic::domain("complex numbers are not ordered").with_hint("compare abs(z) or re(z) instead")),
        })
    }

    pub fn cmp_real(&self, o: &Num) -> KResult<Ordering> {
        self.sub(o)?.sign_real()
    }

    pub fn sqrt(&self) -> KResult<Option<Num>> {
        match self {
            Num::Exact(_) => Ok(self.sqrt_exact()),
            Num::Big(b) if !b.is_negative() => Ok(Some(Num::Big(b.sqrt()?))),
            Num::Big(b) => Ok(Some(Num::BigC(BigF::zero(b.prec), b.neg().sqrt()?))),
            Num::F(x) if *x >= 0.0 => Ok(Some(Num::F(x.sqrt()))),
            Num::F(x) => Ok(Some(Num::C(0.0, (-x).sqrt()))),
            Num::BigC(a, b) => {
                // principal sqrt: r = |z|, re = sqrt((r+a)/2), im = sign(b) sqrt((r-a)/2)
                let r = a.mul(a).add(&b.mul(b)).sqrt()?;
                let two = BigF::from_i64(2, a.prec);
                let re = r.add(a).div(&two)?.abs().sqrt()?;
                let mut im = r.sub(a).div(&two)?.abs().sqrt()?;
                if b.is_negative() {
                    im = im.neg();
                }
                Ok(Some(Num::BigC(re, im)))
            }
            Num::C(a, b) => {
                let r = a.hypot(*b);
                let re = ((r + a) / 2.0).sqrt();
                let im = ((r - a) / 2.0).sqrt().copysign(*b);
                Ok(Some(Num::C(re, im)))
            }
        }
    }

    pub fn exp(&self) -> KResult<Option<Num>> {
        match self {
            Num::Exact(x) if x.is_zero() => Ok(Some(Num::int(1))),
            Num::Exact(_) => Ok(None),
            Num::Big(b) => Ok(Some(Num::Big(b.exp()?))),
            Num::BigC(a, b) => {
                let m = a.exp()?;
                let (s, c) = b.sin_cos()?;
                Ok(Some(Num::BigC(m.mul(&c), m.mul(&s))))
            }
            Num::F(x) => Ok(Some(Num::F(x.exp()))),
            Num::C(a, b) => {
                let m = a.exp();
                Ok(Some(Num::C(m * b.cos(), m * b.sin())))
            }
        }
    }

    pub fn ln(&self) -> KResult<Option<Num>> {
        match self {
            Num::Exact(x) if x.as_rational().map(|r| r == BigRational::from_integer(1.into())).unwrap_or(false) => Ok(Some(Num::int(0))),
            Num::Exact(x) if x.is_zero() => Err(Diagnostic::domain("log(0) is a singularity")),
            Num::Exact(_) => Ok(None),
            Num::Big(b) if !b.is_negative() => Ok(Some(Num::Big(b.ln()?))),
            Num::Big(b) => Num::BigC(b.clone(), BigF::zero(b.prec)).ln(),
            Num::BigC(a, b) => {
                let r = a.mul(a).add(&b.mul(b)).sqrt()?;
                Ok(Some(Num::BigC(r.ln()?, BigF::atan2(b, a))))
            }
            Num::F(x) if *x >= 0.0 => Ok(Some(Num::F(x.ln()))),
            Num::F(x) => Ok(Some(Num::C(x.abs().ln(), std::f64::consts::PI))),
            Num::C(a, b) => Ok(Some(Num::C(a.hypot(*b).ln(), b.atan2(*a)))),
        }
    }

    pub fn sin_cos(&self) -> KResult<Option<(Num, Num)>> {
        match self {
            Num::Exact(x) if x.is_zero() => Ok(Some((Num::int(0), Num::int(1)))),
            Num::Exact(_) => Ok(None),
            Num::Big(b) => {
                let (s, c) = b.sin_cos()?;
                Ok(Some((Num::Big(s), Num::Big(c))))
            }
            Num::F(x) => Ok(Some((Num::F(x.sin()), Num::F(x.cos())))),
            _ => {
                // sin z = (e^{iz} - e^{-iz})/2i, cos z = (e^{iz}+e^{-iz})/2
                let iz = self.mul(&Num::i())?;
                let e1 = iz.exp()?.unwrap();
                let e2 = iz.neg().exp()?.unwrap();
                let two = Num::int(2);
                let two_i = Num::Exact(Surd::from_gq(GQ { re: BigRational::zero(), im: BigRational::from_integer(2.into()) }));
                let s = e1.sub(&e2)?.div(&two_i)?.unwrap();
                let c = e1.add(&e2)?.div(&two)?.unwrap();
                Ok(Some((s, c)))
            }
        }
    }

    // ---------- presentation ----------

    pub fn type_label(&self) -> String {
        match self {
            Num::Exact(s) => {
                if s.as_integer().is_some() {
                    "Integer (exact)".into()
                } else if s.as_rational().is_some() {
                    "Rational (exact)".into()
                } else if s.as_gq().is_some() {
                    "Complex rational (exact)".into()
                } else {
                    "Algebraic (exact radicals)".into()
                }
            }
            Num::Big(b) => format!("BigFloat[{}]", b.prec),
            Num::BigC(a, b) => format!("Complex BigFloat[{}]", a.prec.min(b.prec)),
            Num::F(_) => "f64 (binary64)".into(),
            Num::C(..) => "Complex f64 (binary64)".into(),
        }
    }

    pub fn display(&self, digits: u32) -> String {
        match self {
            Num::Exact(s) => s.to_text(),
            Num::Big(b) => b.display(digits),
            Num::BigC(a, b) => complex_text(a.display(digits), b.display(digits), a.is_zero(), b.is_negative()),
            Num::F(x) => fmt_f64(*x, digits),
            Num::C(a, b) => complex_text(fmt_f64(*a, digits), fmt_f64(b.abs(), digits), *a == 0.0, *b < 0.0),
        }
    }

    pub fn latex(&self, digits: u32) -> String {
        match self {
            Num::Exact(s) => s.to_latex(),
            Num::Big(b) => b.latex(digits),
            Num::BigC(a, b) => complex_latex(a.latex(digits), b.abs().latex(digits), a.is_zero(), b.is_negative()),
            Num::F(x) => sci_latex(&fmt_f64(*x, digits)),
            Num::C(a, b) => complex_latex(sci_latex(&fmt_f64(*a, digits)), sci_latex(&fmt_f64(b.abs(), digits)), *a == 0.0, *b < 0.0),
        }
    }

    /// Tagged, lossless serialization (see docs/ipc-contract.md).
    pub fn tagged(&self) -> Json {
        match self {
            Num::Exact(s) => {
                if let Some(g) = s.as_gq() {
                    if g.is_real() {
                        return rational_tag(&g.re);
                    }
                    return json!({"t": "complex_exact", "re": rational_tag(&g.re), "im": rational_tag(&g.im)});
                }
                json!({"t": "symbolic", "expr": s.to_text()})
            }
            Num::Big(b) => json!({"t": "bigfloat", "v": b.canonical(), "prec": b.prec}),
            Num::BigC(a, b) => json!({"t": "bigcomplex", "re": a.canonical(), "im": b.canonical(), "prec": a.prec.min(b.prec)}),
            Num::F(x) => json!({"t": "f64", "v": f64_repr(*x)}),
            Num::C(a, b) => json!({"t": "c64", "re": f64_repr(*a), "im": f64_repr(*b)}),
        }
    }

    pub fn from_tagged(j: &Json) -> KResult<Num> {
        let bad = || Diagnostic::eval(format!("malformed tagged number: {j}"));
        let t = j.get("t").and_then(|t| t.as_str()).ok_or_else(bad)?;
        let s = |k: &str| j.get(k).and_then(|v| v.as_str()).ok_or_else(bad);
        let prec = || j.get("prec").and_then(|p| p.as_u64()).map(|p| p as u32).ok_or_else(bad);
        Ok(match t {
            "int" => Num::Exact(Surd::from_int(s("v")?.parse::<BigInt>().map_err(|_| bad())?)),
            "rational" => {
                let n: BigInt = s("num")?.parse().map_err(|_| bad())?;
                let d: BigInt = s("den")?.parse().map_err(|_| bad())?;
                if d.is_zero() {
                    return Err(bad());
                }
                Num::rational(BigRational::new(n, d))
            }
            "complex_exact" => {
                let re = Num::from_tagged(j.get("re").ok_or_else(bad)?)?;
                let im = Num::from_tagged(j.get("im").ok_or_else(bad)?)?;
                re.add(&im.mul(&Num::i())?)?
            }
            "bigfloat" => Num::Big(BigF::parse(s("v")?, prec()?)?),
            "bigcomplex" => Num::BigC(BigF::parse(s("re")?, prec()?)?, BigF::parse(s("im")?, prec()?)?),
            "f64" => Num::F(parse_f64(s("v")?).ok_or_else(bad)?),
            "c64" => Num::C(parse_f64(s("re")?).ok_or_else(bad)?, parse_f64(s("im")?).ok_or_else(bad)?),
            _ => return Err(bad()),
        })
    }
}

fn rational_tag(r: &BigRational) -> Json {
    if r.is_integer() {
        json!({"t": "int", "v": r.numer().to_string()})
    } else {
        json!({"t": "rational", "num": r.numer().to_string(), "den": r.denom().to_string()})
    }
}

pub fn f64_repr(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else {
        format!("{x:e}")
    }
}
fn parse_f64(s: &str) -> Option<f64> {
    match s {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => s.parse().ok(),
    }
}

pub fn fmt_f64(x: f64, digits: u32) -> String {
    if !x.is_finite() {
        return f64_repr(x);
    }
    if x == 0.0 {
        return "0".into();
    }
    // shortest round-trip, then limited to the requested significant digits
    let b = BigF::parse(&format!("{x:e}"), 17).unwrap();
    b.display(digits.min(17))
}

fn sci_latex(s: &str) -> String {
    match s.split_once('e') {
        Some((m, e)) => format!("{m} \\times 10^{{{e}}}"),
        None => s.to_string(),
    }
}

fn complex_text(re: String, im_abs_or_signed: String, re_zero: bool, im_neg: bool) -> String {
    let im = im_abs_or_signed.trim_start_matches('-').to_string();
    if re_zero {
        format!("{}{}*i", if im_neg { "-" } else { "" }, im)
    } else {
        format!("{} {} {}*i", re, if im_neg { "-" } else { "+" }, im)
    }
}
fn complex_latex(re: String, im: String, re_zero: bool, im_neg: bool) -> String {
    let im = im.trim_start_matches('-').to_string();
    if re_zero {
        format!("{}{}\\,i", if im_neg { "-" } else { "" }, im)
    } else {
        format!("{} {} {}\\,i", re, if im_neg { "-" } else { "+" }, im)
    }
}
