//! Exact scalars: finite sums  Σ cₖ·√rₖ  with Gaussian-rational coefficients cₖ ∈ ℚ(i)
//! and squarefree positive integer radicands rₖ (r = 1 is the rational part).
//!
//! This ring is closed under +, −, ×, and covers the radicals that appear in quantum
//! states (1/√2, √3/2, …). Division is supported when the divisor is a single term
//! or `a + b√r`; other divisions fall back to an unevaluated symbolic expression.

use crate::bigf::BigF;
use num_bigint::{BigInt, BigUint};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::collections::BTreeMap;

/// Gaussian rational a + b·i.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GQ {
    pub re: BigRational,
    pub im: BigRational,
}

impl GQ {
    pub fn real(r: BigRational) -> Self {
        GQ { re: r, im: BigRational::zero() }
    }
    pub fn int(n: i64) -> Self {
        Self::real(BigRational::from_integer(n.into()))
    }
    pub fn zero() -> Self {
        Self::int(0)
    }
    pub fn one() -> Self {
        Self::int(1)
    }
    pub fn i() -> Self {
        GQ { re: BigRational::zero(), im: BigRational::one() }
    }
    pub fn is_zero(&self) -> bool {
        self.re.is_zero() && self.im.is_zero()
    }
    pub fn is_real(&self) -> bool {
        self.im.is_zero()
    }
    pub fn add(&self, o: &GQ) -> GQ {
        GQ { re: &self.re + &o.re, im: &self.im + &o.im }
    }
    pub fn sub(&self, o: &GQ) -> GQ {
        GQ { re: &self.re - &o.re, im: &self.im - &o.im }
    }
    pub fn mul(&self, o: &GQ) -> GQ {
        // Avoid four rational products (each reduces by gcd) when either side is real.
        if self.im.is_zero() {
            return GQ { re: &self.re * &o.re, im: &self.re * &o.im };
        }
        if o.im.is_zero() {
            return GQ { re: &self.re * &o.re, im: &self.im * &o.re };
        }
        GQ { re: &self.re * &o.re - &self.im * &o.im, im: &self.re * &o.im + &self.im * &o.re }
    }
    pub fn scale(&self, r: &BigRational) -> GQ {
        GQ { re: &self.re * r, im: &self.im * r }
    }
    pub fn neg(&self) -> GQ {
        GQ { re: -&self.re, im: -&self.im }
    }
    pub fn conj(&self) -> GQ {
        GQ { re: self.re.clone(), im: -&self.im }
    }
    pub fn norm2(&self) -> BigRational {
        &self.re * &self.re + &self.im * &self.im
    }
    pub fn inv(&self) -> Option<GQ> {
        if self.is_zero() {
            return None;
        }
        let n = self.norm2();
        Some(GQ { re: &self.re / &n, im: -&self.im / &n })
    }
    pub fn div(&self, o: &GQ) -> Option<GQ> {
        Some(self.mul(&o.inv()?))
    }
}

/// Split n into (s, r) with n = s²·r. Trial division up to a bound; the cofactor is
/// tested for being a perfect square. For enormous radicands with large repeated prime
/// factors the result is still a correct identity, merely not fully reduced.
pub fn square_part(n: &BigUint) -> (BigUint, BigUint) {
    let mut s = BigUint::one();
    let mut r = BigUint::one();
    let mut m = n.clone();
    let mut p = 2u64;
    while p <= 100_000 {
        let pb = BigUint::from(p);
        if &pb * &pb > m {
            break;
        }
        let mut count = 0;
        while (&m % &pb).is_zero() {
            m /= &pb;
            count += 1;
        }
        for _ in 0..count / 2 {
            s *= &pb;
        }
        if count % 2 == 1 {
            r *= &pb;
        }
        p += if p == 2 { 1 } else { 2 };
    }
    let root = m.sqrt();
    if &root * &root == m {
        s *= root;
    } else {
        r *= m;
    }
    (s, r)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surd {
    /// radicand → coefficient; never contains zero coefficients.
    pub terms: BTreeMap<BigUint, GQ>,
}

impl Surd {
    pub fn zero() -> Self {
        Surd { terms: BTreeMap::new() }
    }
    pub fn from_gq(c: GQ) -> Self {
        let mut s = Self::zero();
        if !c.is_zero() {
            s.terms.insert(BigUint::one(), c);
        }
        s
    }
    pub fn from_rational(r: BigRational) -> Self {
        Self::from_gq(GQ::real(r))
    }
    pub fn from_int(n: BigInt) -> Self {
        Self::from_rational(BigRational::from_integer(n))
    }
    pub fn i() -> Self {
        Self::from_gq(GQ::i())
    }
    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }
    /// Pure Gaussian rational (no radicals)?
    pub fn as_gq(&self) -> Option<GQ> {
        match self.terms.len() {
            0 => Some(GQ::zero()),
            1 => self.terms.get(&BigUint::one()).cloned(),
            _ => None,
        }
    }
    pub fn as_rational(&self) -> Option<BigRational> {
        self.as_gq().filter(|g| g.is_real()).map(|g| g.re)
    }
    pub fn as_integer(&self) -> Option<BigInt> {
        self.as_rational().filter(|r| r.is_integer()).map(|r| r.to_integer())
    }
    pub fn is_real(&self) -> bool {
        self.terms.values().all(|c| c.is_real())
    }

    fn insert(&mut self, rad: BigUint, c: GQ) {
        let e = self.terms.entry(rad.clone()).or_insert_with(GQ::zero);
        *e = e.add(&c);
        if e.is_zero() {
            self.terms.remove(&rad);
        }
    }

    pub fn add(&self, o: &Surd) -> Surd {
        if o.is_zero() {
            return self.clone();
        }
        if self.is_zero() {
            return o.clone();
        }
        let mut r = self.clone();
        for (k, c) in &o.terms {
            r.insert(k.clone(), c.clone());
        }
        r
    }
    pub fn neg(&self) -> Surd {
        Surd { terms: self.terms.iter().map(|(k, c)| (k.clone(), c.neg())).collect() }
    }
    pub fn sub(&self, o: &Surd) -> Surd {
        self.add(&o.neg())
    }
    pub fn mul(&self, o: &Surd) -> Surd {
        // Fast path: plain Gaussian rationals (the overwhelmingly common case).
        if let (Some(a), Some(b)) = (self.as_gq(), o.as_gq()) {
            return Surd::from_gq(a.mul(&b));
        }
        let mut r = Surd::zero();
        for (ka, ca) in &self.terms {
            for (kb, cb) in &o.terms {
                // √a·√b = g·√((a/g)(b/g)) with g = gcd(a, b); stays squarefree if a, b are.
                let g = ka.gcd(kb);
                let rad = (ka / &g) * (kb / &g);
                let c = ca.mul(cb).scale(&BigRational::from_integer(BigInt::from(g)));
                r.insert(rad, c);
            }
        }
        r
    }
    pub fn conj(&self) -> Surd {
        Surd { terms: self.terms.iter().map(|(k, c)| (k.clone(), c.conj())).collect() }
    }
    pub fn re(&self) -> Surd {
        let mut r = Surd::zero();
        for (k, c) in &self.terms {
            r.insert(k.clone(), GQ::real(c.re.clone()));
        }
        r
    }
    pub fn im(&self) -> Surd {
        let mut r = Surd::zero();
        for (k, c) in &self.terms {
            r.insert(k.clone(), GQ::real(c.im.clone()));
        }
        r
    }

    /// Exact inverse when representable in this ring by a simple rationalisation.
    pub fn inv(&self) -> Option<Surd> {
        match self.terms.len() {
            0 => None,
            1 => {
                let (k, c) = self.terms.iter().next().unwrap();
                // 1/(c√k) = √k / (c·k)
                let ck = c.scale(&BigRational::from_integer(BigInt::from(k.clone())));
                let mut r = Surd::zero();
                r.insert(k.clone(), ck.inv()?);
                Some(r)
            }
            2 if self.terms.contains_key(&BigUint::one()) => {
                // (a + b√k)^-1 = (a − b√k)/(a² − b²k)
                let a = self.terms[&BigUint::one()].clone();
                let (k, b) = self.terms.iter().find(|(k, _)| !k.is_one()).unwrap();
                let den = a.mul(&a).sub(&b.mul(b).scale(&BigRational::from_integer(BigInt::from(k.clone()))));
                let dinv = den.inv()?;
                let mut r = Surd::zero();
                r.insert(BigUint::one(), a.mul(&dinv));
                r.insert(k.clone(), b.neg().mul(&dinv));
                Some(r)
            }
            _ => None,
        }
    }

    /// Exact square root of a rational (possibly negative) value.
    pub fn sqrt(&self) -> Option<Surd> {
        let q = self.as_rational()?;
        let neg = q.is_negative();
        let q = q.abs();
        // √(p/d) = √(p·d)/d
        let pd = (q.numer() * q.denom()).to_biguint()?;
        let (s, r) = square_part(&pd);
        let coef = BigRational::new(BigInt::from(s), q.denom().clone());
        let c = if neg { GQ { re: BigRational::zero(), im: coef } } else { GQ::real(coef) };
        let mut out = Surd::zero();
        out.insert(r, c);
        Some(out)
    }

    pub fn pow_int(&self, n: i64) -> Option<Surd> {
        let base = if n < 0 { self.inv()? } else { self.clone() };
        let mut e = n.unsigned_abs();
        let mut acc = Surd::from_int(1.into());
        let mut b = base;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.mul(&b);
            }
            e >>= 1;
            if e > 0 {
                b = b.mul(&b);
            }
        }
        Some(acc)
    }

    /// Numerical value (re, im) at `prec` digits.
    pub fn to_bigf(&self, prec: u32) -> (BigF, BigF) {
        let mut re = BigF::zero(prec);
        let mut im = BigF::zero(prec);
        for (k, c) in &self.terms {
            let root = if k.is_one() {
                BigF::one(prec)
            } else {
                BigF::from_rational(&BigRational::from_integer(BigInt::from(k.clone())), prec + 2).sqrt().unwrap()
            };
            re = re.add(&BigF::from_rational(&c.re, prec + 2).mul(&root));
            im = im.add(&BigF::from_rational(&c.im, prec + 2).mul(&root));
        }
        // Exact inputs carry no uncertainty: restore the requested precision label.
        re.prec = prec;
        im.prec = prec;
        (re, im)
    }

    pub fn to_f64(&self) -> (f64, f64) {
        let mut re = 0.0;
        let mut im = 0.0;
        for (k, c) in &self.terms {
            let root = k.to_f64().unwrap_or(f64::INFINITY).sqrt();
            re += c.re.to_f64().unwrap_or(f64::NAN) * root;
            im += c.im.to_f64().unwrap_or(f64::NAN) * root;
        }
        (re, im)
    }

    // ---------------- formatting ----------------

    pub fn to_text(&self) -> String {
        self.render(false)
    }
    pub fn to_latex(&self) -> String {
        self.render(true)
    }

    fn render(&self, latex: bool) -> String {
        if self.terms.is_empty() {
            return "0".into();
        }
        // Split into real-coefficient and imaginary-coefficient term lists.
        let mut parts: Vec<(bool, String)> = Vec::new(); // (negative, body)
        for imag in [false, true] {
            for (k, c) in &self.terms {
                let coef = if imag { &c.im } else { &c.re };
                if coef.is_zero() {
                    continue;
                }
                let neg = coef.is_negative();
                let a = coef.abs();
                parts.push((neg, term_body(&a, k, imag, latex)));
            }
        }
        let mut s = String::new();
        for (idx, (neg, body)) in parts.iter().enumerate() {
            if idx == 0 {
                if *neg {
                    s.push('-');
                }
            } else {
                s.push_str(if *neg { " - " } else { " + " });
            }
            s.push_str(body);
        }
        s
    }
}

fn term_body(a: &BigRational, k: &BigUint, imag: bool, latex: bool) -> String {
    let num = a.numer();
    let den = a.denom();
    let rad = !k.is_one();
    let root = if latex { format!("\\sqrt{{{k}}}") } else { format!("sqrt({k})") };
    let unit = if imag { "i" } else { "" };
    // numerator factors
    let mut top: Vec<String> = Vec::new();
    if !num.is_one() || (!rad && !imag) {
        top.push(num.to_string());
    }
    if rad {
        top.push(root);
    }
    if imag {
        top.push(unit.to_string());
    }
    let topj = if latex { top.join(" ") } else { top.join("*") };
    if den.is_one() {
        topj
    } else if latex {
        format!("\\frac{{{}}}{{{}}}", topj, den)
    } else {
        format!("{}/{}", topj, den)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn q(n: i64, d: i64) -> Surd {
        Surd::from_rational(BigRational::new(n.into(), d.into()))
    }

    #[test]
    fn radicals() {
        let s2 = q(2, 1).sqrt().unwrap();
        assert_eq!(s2.mul(&s2), q(2, 1));
        let h = q(1, 1).mul(&s2.inv().unwrap()); // 1/√2
        assert_eq!(h.mul(&h), q(1, 2));
        assert_eq!(h.to_text(), "sqrt(2)/2");
        assert_eq!(q(12, 1).sqrt().unwrap().to_text(), "2*sqrt(3)");
        assert_eq!(q(-4, 1).sqrt().unwrap(), Surd::from_gq(GQ { re: BigRational::zero(), im: BigRational::from_integer(2.into()) }));
    }

    #[test]
    fn conjugate_rationalisation() {
        let s2 = q(2, 1).sqrt().unwrap();
        let x = q(1, 1).add(&s2); // 1 + √2
        assert_eq!(x.mul(&x.inv().unwrap()), q(1, 1));
    }

    #[test]
    fn format_complex() {
        let z = q(1, 2).add(&Surd::i().mul(&q(-3, 4)));
        assert_eq!(z.to_text(), "1/2 - 3*i/4");
    }
}
