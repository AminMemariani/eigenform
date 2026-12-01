//! Arbitrary-precision decimal reals.
//!
//! `BigF` wraps a base-10 `dashu_float::DBig`. `prec` is the number of significant decimal
//! digits the value is *claimed* to carry; the stored significand always keeps `GUARD` extra
//! digits so chained operations do not erode the claimed digits. Cancellation in addition and
//! subtraction lowers `prec` (significance tracking), so raising the working precision later
//! can never manufacture digits that were lost.

use crate::error::{Diagnostic, KResult};
use dashu_base::{Abs, SquareRoot};
use dashu_float::DBig;
use dashu_int::IBig;
use num_bigint::{BigInt, Sign};
use num_rational::BigRational;
use std::cell::RefCell;
use std::collections::HashMap;
use std::str::FromStr;

/// Guard digits carried beyond the claimed precision.
pub const GUARD: usize = 12;
/// Largest supported decimal exponent magnitude. Beyond this we report a limit instead of
/// silently overflowing or exhausting memory.
pub const MAX_EXP10: i64 = 1_000_000_000_000;
pub const MAX_PRECISION: u32 = 100_000;

#[derive(Clone, Debug)]
pub struct BigF {
    pub v: DBig,
    pub prec: u32,
}

pub fn ctx_digits(prec: u32) -> usize {
    prec as usize + GUARD
}

pub fn bigint_to_ibig(b: &BigInt) -> IBig {
    let (sign, bytes) = b.to_bytes_le();
    let mag = dashu_int::UBig::from_le_bytes(&bytes);
    match sign {
        Sign::Minus => -IBig::from(mag),
        _ => IBig::from(mag),
    }
}

pub fn ibig_to_bigint(i: &IBig) -> BigInt {
    let neg = *i < IBig::ZERO;
    let mag: dashu_int::UBig = if neg { (-i.clone()).try_into().unwrap() } else { i.clone().try_into().unwrap() };
    let bytes = mag.to_le_bytes();
    let m = BigInt::from_bytes_le(Sign::Plus, &bytes);
    if neg { -m } else { m }
}

/// Split a decimal/scientific literal into (significand, exponent10) exactly.
pub fn parse_decimal_parts(s: &str) -> Option<(BigInt, i64)> {
    let s = s.trim().replace('_', "");
    let (mant, exp) = match s.find(['e', 'E']) {
        Some(k) => (&s[..k], s[k + 1..].parse::<i64>().ok()?),
        None => (&s[..], 0),
    };
    let (neg, mant) = match mant.strip_prefix('-') {
        Some(m) => (true, m),
        None => (false, mant.strip_prefix('+').unwrap_or(mant)),
    };
    let (ip, fp) = match mant.find('.') {
        Some(k) => (&mant[..k], &mant[k + 1..]),
        None => (mant, ""),
    };
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    if !ip.chars().all(|c| c.is_ascii_digit()) || !fp.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{ip}{fp}");
    let mut sig = BigInt::from_str(if digits.is_empty() { "0" } else { &digits }).ok()?;
    if neg {
        sig = -sig;
    }
    Some((sig, exp.checked_sub(fp.len() as i64)?))
}

/// Exact rational value of a decimal literal (Exact mode: `0.1` is exactly 1/10).
pub fn decimal_to_rational(s: &str) -> Option<BigRational> {
    let (sig, e) = parse_decimal_parts(s)?;
    if e.unsigned_abs() > 1_000_000 {
        return None;
    }
    let ten = BigInt::from(10);
    Some(if e >= 0 {
        BigRational::from_integer(sig * num_traits::pow(ten, e as usize))
    } else {
        BigRational::new(sig, num_traits::pow(ten, (-e) as usize))
    })
}

fn exp10_of(v: &DBig) -> i64 {
    // decimal exponent of the leading digit: value = d.ddd × 10^k
    let r = v.repr();
    if r.is_zero() {
        return 0;
    }
    r.exponent() as i64 + r.digits() as i64 - 1
}

impl BigF {
    pub fn from_dbig(v: DBig, prec: u32) -> Self {
        let v = v.with_precision(ctx_digits(prec)).value();
        BigF { v, prec }
    }

    pub fn zero(prec: u32) -> Self {
        Self::from_dbig(DBig::ZERO, prec)
    }
    pub fn one(prec: u32) -> Self {
        Self::from_dbig(DBig::ONE, prec)
    }
    pub fn from_i64(n: i64, prec: u32) -> Self {
        Self::from_dbig(DBig::from(n), prec)
    }

    pub fn parse(s: &str, prec: u32) -> KResult<Self> {
        let (sig, e) = parse_decimal_parts(s).ok_or_else(|| {
            Diagnostic::eval(format!("'{s}' is not a decimal number")).with_hint("use digits with an optional '.', and an optional exponent such as 1e-80")
        })?;
        if e.abs() > MAX_EXP10 {
            return Err(Diagnostic::limit(format!("decimal exponent {e} exceeds the supported range ±{MAX_EXP10}")));
        }
        let v = DBig::from_parts(bigint_to_ibig(&sig), e as isize);
        let out = Self::from_dbig(v, prec);
        out.check()?;
        Ok(out)
    }

    pub fn from_rational(r: &BigRational, prec: u32) -> Self {
        let n = DBig::from(bigint_to_ibig(r.numer())).with_precision(ctx_digits(prec)).value();
        let d = DBig::from(bigint_to_ibig(r.denom())).with_precision(ctx_digits(prec)).value();
        Self::from_dbig(n / d, prec)
    }

    pub fn from_f64(x: f64, prec: u32) -> Self {
        // Exact binary value of the double, then rounded to the requested decimal precision.
        let s = format!("{x:e}");
        Self::parse(&s, prec).unwrap_or_else(|_| Self::zero(prec))
    }

    /// Exact decimal → rational conversion of the stored value.
    pub fn to_rational(&self) -> BigRational {
        let r = self.v.repr();
        let sig = ibig_to_bigint(r.significand());
        let e = r.exponent();
        let ten = BigInt::from(10);
        if e >= 0 {
            BigRational::from_integer(sig * num_traits::pow(ten, e as usize))
        } else {
            BigRational::new(sig, num_traits::pow(ten, (-e) as usize))
        }
    }

    pub fn check(&self) -> KResult<()> {
        if !self.v.repr().is_finite() {
            return Err(Diagnostic::domain("arbitrary-precision overflow to infinity"));
        }
        let e = exp10_of(&self.v);
        if e.abs() > MAX_EXP10 {
            return Err(Diagnostic::limit(format!("decimal exponent {e} exceeds the supported range ±{MAX_EXP10}")));
        }
        Ok(())
    }

    pub fn is_zero(&self) -> bool {
        self.v.repr().is_zero()
    }
    pub fn is_negative(&self) -> bool {
        self.v.repr().sign() == dashu_base::Sign::Negative && !self.is_zero()
    }
    pub fn exp10(&self) -> i64 {
        exp10_of(&self.v)
    }

    fn ctx(&self, other: &BigF) -> u32 {
        self.prec.min(other.prec)
    }

    pub fn add(&self, o: &BigF) -> BigF {
        self.addsub(o, false)
    }
    pub fn sub(&self, o: &BigF) -> BigF {
        self.addsub(o, true)
    }
    fn addsub(&self, o: &BigF, sub: bool) -> BigF {
        let work = ctx_digits(self.prec.max(o.prec));
        let a = self.v.clone().with_precision(work).value();
        let b = o.v.clone().with_precision(work).value();
        let r = if sub { a - b } else { a + b };
        // Significance tracking: absolute uncertainty is dominated by the less accurate operand.
        let acc = |x: &BigF| if x.is_zero() { i64::MIN / 4 } else { x.exp10() - x.prec as i64 };
        let abs_err_exp = acc(self).max(acc(o));
        let prec = if r.repr().is_zero() || abs_err_exp == i64::MIN / 4 {
            self.ctx(o)
        } else {
            let p = exp10_of(&r) - abs_err_exp;
            p.clamp(0, self.prec.max(o.prec) as i64) as u32
        };
        BigF::from_dbig(r, prec.max(1))
    }
    pub fn mul(&self, o: &BigF) -> BigF {
        let p = self.ctx(o);
        BigF::from_dbig(self.v.clone() * o.v.clone(), p)
    }
    pub fn div(&self, o: &BigF) -> KResult<BigF> {
        if o.is_zero() {
            return Err(Diagnostic::domain("division by zero"));
        }
        let p = self.ctx(o);
        let a = self.v.clone().with_precision(ctx_digits(p)).value();
        Ok(BigF::from_dbig(a / o.v.clone(), p))
    }
    pub fn neg(&self) -> BigF {
        BigF { v: -self.v.clone(), prec: self.prec }
    }
    pub fn abs(&self) -> BigF {
        BigF { v: self.v.clone().abs(), prec: self.prec }
    }
    pub fn sqrt(&self) -> KResult<BigF> {
        if self.is_negative() {
            return Err(Diagnostic::domain("square root of a negative real").with_hint("use a complex value, e.g. sqrt(x + 0*i)"));
        }
        if self.is_zero() {
            return Ok(self.clone());
        }
        Ok(BigF::from_dbig(self.v.sqrt(), self.prec))
    }
    pub fn exp(&self) -> KResult<BigF> {
        if self.exp10() > 15 {
            return Err(Diagnostic::limit("exp argument too large for the supported exponent range"));
        }
        // exp amplifies absolute error of the argument: relative error of result ≈ |x|·10^-p
        let lost = self.exp10().max(0) as u32;
        Ok(BigF::from_dbig(self.v.exp(), self.prec.saturating_sub(lost).max(1)))
    }
    pub fn ln(&self) -> KResult<BigF> {
        if self.is_negative() || self.is_zero() {
            return Err(Diagnostic::domain("logarithm of a non-positive real").with_hint("log is defined for x > 0 on the reals; use a complex argument for the principal branch"));
        }
        Ok(BigF::from_dbig(self.v.ln(), self.prec))
    }
    pub fn powi(&self, n: i64) -> KResult<BigF> {
        if n < 0 {
            return BigF::one(self.prec).div(&self.powi(-n)?);
        }
        let r = BigF::from_dbig(self.v.powi(IBig::from(n)), self.prec);
        r.check()?;
        Ok(r)
    }
    pub fn to_f64(&self) -> f64 {
        self.v.to_f64().value()
    }

    /// Canonical round-trip string: every stored digit, scientific notation.
    pub fn canonical(&self) -> String {
        let r = self.v.repr();
        let sig = ibig_to_bigint(r.significand());
        if sig == BigInt::from(0) {
            return "0".into();
        }
        let (neg, digits) = {
            let s = sig.to_string();
            match s.strip_prefix('-') {
                Some(d) => (true, d.to_string()),
                None => (false, s),
            }
        };
        let digits = digits.trim_end_matches('0');
        let trailing = sig.to_string().trim_start_matches('-').len() - digits.len();
        let e10 = r.exponent() as i64 + trailing as i64 + digits.len() as i64 - 1;
        let mant = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.to_string() };
        format!("{}{}e{}", if neg { "-" } else { "" }, mant, e10)
    }

    /// Human display with `digits` significant digits (never more than the claimed precision).
    pub fn display(&self, digits: u32) -> String {
        let d = digits.min(self.prec).max(1) as usize;
        if self.is_zero() {
            return "0".into();
        }
        let rounded = self.v.clone().with_precision(d).value();
        let tmp = BigF { v: rounded, prec: d as u32 };
        let c = tmp.canonical();
        let (mant, e) = c.split_once('e').unwrap();
        let e: i64 = e.parse().unwrap();
        if (-6..21).contains(&e) {
            // plain notation
            let (neg, m) = match mant.strip_prefix('-') {
                Some(m) => (true, m),
                None => (false, mant),
            };
            let ds: String = m.chars().filter(|c| *c != '.').collect();
            let s = if e >= 0 {
                let e = e as usize;
                if ds.len() > e + 1 { format!("{}.{}", &ds[..e + 1], &ds[e + 1..]) } else { format!("{}{}", ds, "0".repeat(e + 1 - ds.len())) }
            } else {
                format!("0.{}{}", "0".repeat((-e - 1) as usize), ds)
            };
            format!("{}{}", if neg { "-" } else { "" }, s)
        } else {
            format!("{mant}e{e}")
        }
    }

    pub fn latex(&self, digits: u32) -> String {
        let s = self.display(digits);
        match s.split_once('e') {
            Some((m, e)) => format!("{m} \\times 10^{{{e}}}"),
            None => s,
        }
    }

    // ---- transcendental helpers ----

    pub fn pi(prec: u32) -> BigF {
        thread_local! {
            static CACHE: RefCell<HashMap<u32, DBig>> = RefCell::new(HashMap::new());
        }
        let v = CACHE.with(|c| {
            if let Some(v) = c.borrow().get(&prec) {
                return v.clone();
            }
            let work = ctx_digits(prec) + 10;
            // Machin: pi = 16 atan(1/5) - 4 atan(1/239)
            let at = |inv: i64| -> DBig {
                let x = (DBig::ONE.with_precision(work).value()) / DBig::from(inv);
                atan_series(&x, work)
            };
            let v = DBig::from(16) * at(5) - DBig::from(4) * at(239);
            c.borrow_mut().insert(prec, v.clone());
            v
        });
        BigF::from_dbig(v, prec)
    }

    /// sin and cos with argument reduction modulo 2π.
    pub fn sin_cos(&self) -> KResult<(BigF, BigF)> {
        let e = self.exp10().max(0);
        if e > 10_000 {
            return Err(Diagnostic::limit("trigonometric argument too large to reduce accurately"));
        }
        // extra digits for reduction by multiples of 2π
        let work_prec = self.prec + e as u32 + 5;
        let work = ctx_digits(work_prec);
        let two_pi = BigF::pi(work_prec).v * DBig::from(2);
        let x = self.v.clone().with_precision(work).value();
        let k = (x.clone() / two_pi.clone()).round();
        let r = x - k * two_pi;
        let (s, c) = sin_cos_series(&r, work);
        let p = self.prec.saturating_sub(e as u32).max(1);
        Ok((BigF::from_dbig(s, p), BigF::from_dbig(c, p)))
    }

    pub fn atan(&self) -> BigF {
        let work = ctx_digits(self.prec) + 5;
        let mut x = self.v.clone().with_precision(work).value();
        // reduce: atan(x) = 2 atan(x / (1 + sqrt(1 + x^2))) until |x| < 0.1
        let mut doublings = 0u32;
        let tenth = DBig::from_str("0.1").unwrap();
        while x.clone().abs() > tenth {
            let one = DBig::ONE.with_precision(work).value();
            x = x.clone() / (one.clone() + (one + x.clone() * x.clone()).sqrt());
            doublings += 1;
        }
        let mut r = atan_series(&x, work);
        for _ in 0..doublings {
            r *= DBig::from(2);
        }
        BigF::from_dbig(r, self.prec)
    }

    /// Principal argument of (x, y) = atan2(y, x).
    pub fn atan2(y: &BigF, x: &BigF) -> BigF {
        let p = y.prec.min(x.prec);
        let pi = BigF::pi(p);
        if x.is_zero() {
            if y.is_zero() {
                return BigF::zero(p);
            }
            let h = BigF::from_dbig(pi.v / DBig::from(2), p);
            return if y.is_negative() { h.neg() } else { h };
        }
        let a = y.div(x).unwrap().atan();
        if !x.is_negative() {
            a
        } else if y.is_negative() {
            a.sub(&pi)
        } else {
            a.add(&pi)
        }
    }
}

fn atan_series(x: &DBig, work: usize) -> DBig {
    // atan x = x - x^3/3 + x^5/5 - ...
    let x = x.clone().with_precision(work).value();
    let x2 = x.clone() * x.clone();
    let mut term = x.clone();
    let mut sum = x;
    let mut n = 1i64;
    let eps_exp = -(work as i64) - 2;
    loop {
        term = -(term * x2.clone());
        n += 2;
        let t = term.clone() / DBig::from(n);
        if t.repr().is_zero() || exp10_of(&t) < exp10_of(&sum) + eps_exp {
            break;
        }
        sum += t;
        if n > 10_000_000 {
            break;
        }
    }
    sum
}

fn sin_cos_series(x: &DBig, work: usize) -> (DBig, DBig) {
    // Halve the argument k times, then use double-angle formulas to keep the series short.
    let k = 8u32;
    let mut y = x.clone().with_precision(work + 4).value();
    for _ in 0..k {
        y /= DBig::from(2);
    }
    let y2 = y.clone() * y.clone();
    let eps = -(work as i64) - 6;
    // sin series
    let mut s = y.clone();
    let mut t = y.clone();
    let mut n = 1i64;
    loop {
        t = -(t * y2.clone()) / DBig::from((n + 1) * (n + 2));
        n += 2;
        if t.repr().is_zero() || exp10_of(&t) < eps {
            break;
        }
        s += t.clone();
    }
    let mut c = DBig::ONE.with_precision(work + 4).value();
    let mut t = c.clone();
    let mut n = 0i64;
    loop {
        t = -(t * y2.clone()) / DBig::from((n + 1) * (n + 2));
        n += 2;
        if t.repr().is_zero() || exp10_of(&t) < eps {
            break;
        }
        c += t.clone();
    }
    for _ in 0..k {
        let s2 = DBig::from(2) * s.clone() * c.clone();
        let c2 = c.clone() * c.clone() - s.clone() * s.clone();
        s = s2;
        c = c2;
    }
    (s.with_precision(work).value(), c.with_precision(work).value())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_huge_and_tiny() {
        let a = BigF::parse("1e-10000", 100).unwrap();
        let b = BigF::parse("1e10000", 100).unwrap();
        assert!(!a.is_zero() && !b.is_zero());
        assert_eq!(a.exp10(), -10000);
        let p = a.mul(&b).sub(&BigF::one(100));
        assert!(p.is_zero() || p.exp10() < -95);
    }

    #[test]
    fn canonical_roundtrip() {
        for s in ["1e-80", "-3.14159265358979323846264338327950288419716939937510", "123456789012345678901234567890", "0.1"] {
            let a = BigF::parse(s, 100).unwrap();
            let b = BigF::parse(&a.canonical(), 100).unwrap();
            assert_eq!(a.v, b.v, "{s}");
        }
    }

    #[test]
    fn pi_digits() {
        let p = BigF::pi(60);
        assert!(p.display(50).starts_with("3.14159265358979323846264338327950288419716939937"));
    }

    #[test]
    fn sin_cos_identity() {
        let x = BigF::parse("1.234567", 100).unwrap();
        let (s, c) = x.sin_cos().unwrap();
        let one = s.mul(&s).add(&c.mul(&c));
        assert!(one.sub(&BigF::one(100)).abs().is_zero() || one.sub(&BigF::one(100)).exp10() < -95);
        assert!(s.display(15).starts_with("0.94400"));
    }

    #[test]
    fn cancellation_lowers_precision() {
        let a = BigF::parse("1.000000000000000000001", 30).unwrap();
        let b = BigF::one(30);
        let d = a.sub(&b);
        assert!(d.prec <= 10, "prec {}", d.prec);
    }

    #[test]
    fn display_forms() {
        assert_eq!(BigF::parse("2e-80", 100).unwrap().display(20), "2e-80");
        assert_eq!(BigF::parse("12.5", 100).unwrap().display(20), "12.5");
        assert_eq!(BigF::parse("0.001", 100).unwrap().display(20), "0.001");
    }
}
