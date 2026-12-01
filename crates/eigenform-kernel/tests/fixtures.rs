//! Scientific acceptance fixtures, run through the same `run_cell` entry point the desktop
//! app and CLI use. Reference values are computed independently (closed forms or plain f64
//! loops written here), not by the kernel under test.

use eigenform_kernel::bigf::BigF;
use eigenform_kernel::eval::Mode;
use eigenform_kernel::num::Num;
use eigenform_kernel::{notebook, run_cell_threaded, EvalSettings};
use serde_json::Value as Json;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn run(src: &str, mode: Mode, precision: u32) -> Json {
    let r = run_cell_threaded("t".into(), src.into(), EvalSettings { mode, precision, display_digits: 30 }, Arc::new(AtomicBool::new(false)));
    serde_json::to_value(&r).unwrap()
}

fn ok(src: &str, mode: Mode, precision: u32) -> Vec<Json> {
    let r = run(src, mode, precision);
    assert_eq!(r["ok"], true, "cell failed: {src}\n{}", r["error"]);
    r["outputs"].as_array().unwrap().clone()
}

fn last_value(src: &str, mode: Mode, precision: u32) -> Json {
    let outs = ok(src, mode, precision);
    outs.iter().rev().find(|o| o["kind"] == "value").expect("a value output")["value"].clone()
}

fn is_true(src: &str, mode: Mode) {
    assert_eq!(last_value(src, mode, 100), serde_json::json!({"t": "bool", "v": true}), "{src}");
}

fn big_of(j: &Json) -> BigF {
    match Num::from_tagged(j).unwrap() {
        Num::Big(b) => b,
        other => panic!("expected bigfloat, got {:?}", other.type_label()),
    }
}

// ---------------------------------------------------------------- literal parsing & persistence

#[test]
fn exact_literals() {
    assert_eq!(last_value("0.1 + 0.2", Mode::Exact, 80), serde_json::json!({"t": "rational", "num": "3", "den": "10"}));
    assert_eq!(last_value("(10^100 + 1) - 10^100", Mode::Exact, 80), serde_json::json!({"t": "int", "v": "1"}));
    is_true("0.1 + 0.2 == 3/10", Mode::Exact);
}

#[test]
fn extreme_exponents_at_100_digits() {
    let outs = ok("let a = bigfloat(\"1e-10000\")\nlet b = bigfloat(\"1e10000\")\ndisplay(a, b)\na*b - 1", Mode::Arbitrary, 100);
    let a = big_of(&outs[0]["value"]);
    let b = big_of(&outs[1]["value"]);
    assert!(!a.is_zero() && !b.is_zero());
    assert_eq!(a.exp10(), -10000);
    assert_eq!(b.exp10(), 10000);
    let d = big_of(&outs[2]["value"]);
    assert!(d.is_zero() || d.exp10() < -95);
    // tagged round trip of the original operands is lossless
    for o in &outs[..2] {
        let back = Num::from_tagged(&o["value"]).unwrap().tagged();
        assert_eq!(back, o["value"]);
    }
    // literal source text is parsed directly in arbitrary mode
    let outs = ok("1e-10000 * 1e10000", Mode::Arbitrary, 100);
    let p = big_of(&outs[0]["value"]);
    assert!(p.sub(&BigF::one(100)).is_zero() || p.sub(&BigF::one(100)).exp10() < -95);
}

#[test]
fn precision_presets() {
    for p in [50u32, 100, 500] {
        let v = last_value("sqrt(bigfloat(\"2\"))", Mode::Arbitrary, p);
        let r = big_of(&v);
        assert_eq!(r.prec, p);
        let resid = r.mul(&r).sub(&BigF::from_i64(2, p)).abs();
        assert!(resid.is_zero() || resid.exp10() < -(p as i64) + 2, "p={p}");
    }
}

// ---------------------------------------------------------------- nearly degenerate levels

#[test]
fn nearly_degenerate_levels() {
    let nb = &notebook::examples()[0];
    let src = nb["cells"].as_array().unwrap().iter().find(|c| c["id"] == "cell-gap").unwrap()["source"].as_str().unwrap().to_string();
    let outs = ok(&src, Mode::Arbitrary, 80);
    let gap = big_of(&outs[0]["value"]);
    let want = BigF::parse("2e-80", 100).unwrap();
    let rel = gap.sub(&want).div(&want).unwrap().to_f64().abs();
    assert!(rel < 1e-15, "gap {} rel {rel}", gap.canonical());

    let plot = &outs[1]["plot"];
    assert_eq!(plot["yLabel"], "E − 1");
    let yd = plot["series"][0]["yDisplay"].as_array().unwrap();
    let (y0, y1) = (yd[0].as_f64().unwrap(), yd[1].as_f64().unwrap());
    assert!(y0 < 0.0 && y1 > 0.0, "points on opposite sides of zero: {y0} {y1}");
    assert!((y0 + 1e-80).abs() < 1e-94 && (y1 - 1e-80).abs() < 1e-94);
    // exported data keeps both energies at full precision
    let ys = plot["series"][0]["y"].as_array().unwrap();
    let e0 = big_of(&ys[0]);
    let e1 = big_of(&ys[1]);
    let one = BigF::one(100);
    let d = BigF::parse("1e-80", 100).unwrap();
    assert!(e0.sub(&one.sub(&d)).abs().exp10() < -95 || e0.sub(&one.sub(&d)).is_zero());
    assert!(e1.sub(&one.add(&d)).abs().exp10() < -95 || e1.sub(&one.add(&d)).is_zero());
}

#[test]
fn binary64_cannot_resolve_the_gap() {
    let v = last_value("let H = fast([[1, 1e-80], [1e-80, 1]])\nlet E = eigh(H).values\nE[1] - E[0]", Mode::Exact, 80);
    assert_eq!(v["t"], "f64");
    assert!(v["v"].as_str().unwrap().parse::<f64>().unwrap().abs() < 1e-79);
}

// ---------------------------------------------------------------- matrices & quantum

#[test]
fn rectangular_complex_product_matches_reference() {
    // A: 2×3, B: 3×2 with complex entries; reference by explicit loops in f64.
    let a = [[(1.0, 2.0), (0.0, -1.0), (3.0, 0.5)], [(-2.0, 0.0), (1.5, 1.0), (0.0, 0.0)]];
    let b = [[(0.5, 0.0), (1.0, -1.0)], [(2.0, 3.0), (0.0, 1.0)], [(-1.0, 0.0), (4.0, 2.0)]];
    let fmt = |m: &[[(f64, f64); 3]; 2]| -> String {
        let rows: Vec<String> = m.iter().map(|r| format!("[{}]", r.iter().map(|(x, y)| format!("({x} + {y}*i)")).collect::<Vec<_>>().join(", "))).collect();
        format!("[{}]", rows.join(", "))
    };
    let fmtb = |m: &[[(f64, f64); 2]; 3]| -> String {
        let rows: Vec<String> = m.iter().map(|r| format!("[{}]", r.iter().map(|(x, y)| format!("({x} + {y}*i)")).collect::<Vec<_>>().join(", "))).collect();
        format!("[{}]", rows.join(", "))
    };
    let src = format!("{} * {}", fmt(&a), fmtb(&b));
    for mode in [Mode::Exact, Mode::Arbitrary, Mode::Fast] {
        let v = last_value(&src, mode, 50);
        assert_eq!(v["rows"], 2);
        assert_eq!(v["cols"], 2);
        for i in 0..2 {
            for j in 0..2 {
                let (mut re, mut im) = (0.0, 0.0);
                for k in 0..3 {
                    let (p, q) = a[i][k];
                    let (r, s) = b[k][j];
                    re += p * r - q * s;
                    im += p * s + q * r;
                }
                let got = Num::from_tagged(&v["data"][i * 2 + j]).unwrap().to_f64_pair();
                assert!((got.0 - re).abs() < 1e-12 && (got.1 - im).abs() < 1e-12, "{mode:?} ({i},{j}) {got:?} vs ({re},{im})");
            }
        }
    }
    // shape mismatch is diagnosed
    let r = run("[[1, 2]] * [[1, 2]]", Mode::Exact, 50);
    assert_eq!(r["ok"], false);
    assert!(r["error"]["message"].as_str().unwrap().contains("shape mismatch"));
}

const PAULI: &str = "let X = [[0, 1], [1, 0]]\nlet Y = [[0, -i], [i, 0]]\nlet Z = [[1, 0], [0, -1]]\n";

#[test]
fn quantum_identities_exact() {
    is_true(&format!("{PAULI}X*Y - Y*X == 2*i*Z"), Mode::Exact);
    is_true(&format!("{PAULI}Y*X - X*Y == -2*i*Z"), Mode::Exact); // order matters
    assert_eq!(last_value(&format!("{PAULI}expect(Y, (ket(0) + i*ket(1))/sqrt(2))"), Mode::Exact, 80), serde_json::json!({"t": "int", "v": "1"}));
    // dropping the conjugation would give a different answer: ⟨ψ|ψ⟩ with no conj = 0
    assert_eq!(last_value("let psi = (ket(0) + i*ket(1))/sqrt(2)\ninner(psi, psi)", Mode::Exact, 80), serde_json::json!({"t": "int", "v": "1"}));
    is_true("let b = (ket(00) + ket(11))/sqrt(2)\npartial_trace(b, 0) == identity(2)/2 && partial_trace(b, 1) == identity(2)/2", Mode::Exact);
    is_true("partial_trace(ket(01), 0) == [[1, 0], [0, 0]] && partial_trace(ket(01), 1) == [[0, 0], [0, 1]]", Mode::Exact);
    is_true("kron(ket(0), ket(1)) == ket(01)", Mode::Exact);
}

#[test]
fn quantum_identities_numeric() {
    let v = last_value(&format!("{PAULI}with_precision(60) {{ expect(Y, (ket(0) + i*ket(1))/sqrt(bigfloat(\"2\"))) }}"), Mode::Exact, 60);
    let (re, im) = Num::from_tagged(&v).unwrap().to_f64_pair();
    assert!((re - 1.0).abs() < 1e-50 && im.abs() < 1e-50);
}

#[test]
fn hermitian_eigen_residuals() {
    // residual check because eigenvector phase is arbitrary
    let src = "let H = [[2, 1 - i, 0], [1 + i, 3, i], [0, -i, 1]]\nlet r = eigh(H)\nlet V = r.vectors\nlet D = [[r.values[0], 0, 0], [0, r.values[1], 0], [0, 0, r.values[2]]]\nH*V - V*D";
    let v = last_value(src, Mode::Arbitrary, 60);
    for x in v["data"].as_array().unwrap() {
        let (a, b) = Num::from_tagged(x).unwrap().to_f64_pair();
        assert!(a.hypot(b) < 1e-50, "residual {a} {b}");
    }
    let r = run("eigh([[1, 2], [3, 4]])", Mode::Exact, 50);
    assert_eq!(r["error"]["kind"], "domain");
}

#[test]
fn linear_solve_and_diagnostics() {
    assert_eq!(last_value("solve([[2, 1], [1, 3]], [1, 2])", Mode::Exact, 50)["items"][0], serde_json::json!({"t": "rational", "num": "1", "den": "5"}));
    let r = run("solve([[1, 2], [2, 4]], [1, 2])", Mode::Exact, 50);
    assert!(r["error"]["message"].as_str().unwrap().contains("singular"));
    assert_eq!(last_value("det([[1, 2], [3, 4]])", Mode::Exact, 50), serde_json::json!({"t": "int", "v": "-2"}));
}

// ---------------------------------------------------------------- roots

#[test]
fn sqrt2_at_100_digits() {
    is_true("with_precision(100) { let r = sqrt(bigfloat(\"2\"))\n abs(r*r - 2) < bigfloat(\"1e-95\") }", Mode::Exact);
}

// ---------------------------------------------------------------- language

#[test]
fn language_features() {
    // substitution into a held expression, then sampling
    assert_eq!(last_value("let p = hold(a*x)\nlet q = substitute(p, a = 3)\nevaluate(substitute(q, x = 2))", Mode::Exact, 50), serde_json::json!({"t": "int", "v": "6"}));
    // closures, records, loops, conditionals, fold
    let src = "let particle = record(mass = 2, energy = fn(v) => 2 * v^2 / 2)\nlet scale = 10\nlet f = fn(v) => particle.energy(v) * scale\nlet es = map(f, [1, 2, 3])\nlet total = 0\nfor e in es { total = total + e }\nif total > 100 { total } else { -1 }";
    assert_eq!(last_value(src, Mode::Exact, 50), serde_json::json!({"t": "int", "v": "140"}));
    assert_eq!(last_value("fold(fn(a, b) => a + b, 0, map(fn(x) => x^2, range(5)))", Mode::Exact, 50), serde_json::json!({"t": "int", "v": "30"}));
    assert_eq!(last_value("fn fact(n) { if n <= 1 { 1 } else { n * fact(n - 1) } }\nfact(30)", Mode::Exact, 50), serde_json::json!({"t": "int", "v": "265252859812191058636308480000000"}));
    // substitution respects scope: the lambda parameter x is not replaced
    let v = last_value("substitute(hold(fn(x) => x + y), x = 5, y = 1)", Mode::Exact, 50);
    assert_eq!(v["expr"], "fn(x) => x + 1");
}

#[test]
fn diagnostics_have_spans_and_hints() {
    let r = run("let alpha = 1\nalpah + 1", Mode::Exact, 50);
    assert_eq!(r["error"]["span"]["start"], 14);
    assert!(r["error"]["hint"].as_str().unwrap().contains("alpha"));
    let r = run("bigfloat(\"1.5\") + fast(1)", Mode::Exact, 50);
    assert!(r["error"]["hint"].as_str().unwrap().contains("fast"));
    let r = run("fn f(n) => f(n + 1)\nf(0)", Mode::Exact, 50);
    assert_eq!(r["error"]["kind"], "limit");
    let r = run("1/0", Mode::Exact, 50);
    assert_eq!(r["error"]["kind"], "domain");
}

#[test]
fn cancellation_leaves_kernel_usable() {
    let flag = Arc::new(AtomicBool::new(true));
    let r = run_cell_threaded("c".into(), "let k = 0\nwhile true { k = k + 1 }".into(), EvalSettings::default(), flag);
    assert_eq!(r.error.unwrap().kind, eigenform_kernel::error::DiagKind::Cancelled);
    assert_eq!(last_value("1 + 1", Mode::Exact, 50), serde_json::json!({"t": "int", "v": "2"}));
}

#[test]
fn pole_is_not_bridged() {
    let outs = ok("plot(fn(x) => 1/x, -1, 1, samples = 201)", Mode::Fast, 16);
    let yd = outs[0]["plot"]["series"][0]["yDisplay"].as_array().unwrap();
    assert!(yd.iter().any(|v| v.is_null()), "expected a gap at the pole");
    // also in exact mode (x = 0 sampled exactly → domain error → gap)
    let outs = ok("plot(fn(x) => 1/x, -1, 1, samples = 21)", Mode::Exact, 16);
    let yd = outs[0]["plot"]["series"][0]["yDisplay"].as_array().unwrap();
    assert!(yd[10].is_null());
}

#[test]
fn bundled_examples_run() {
    for nb in notebook::examples() {
        let s = &nb["settings"];
        for c in nb["cells"].as_array().unwrap() {
            if c["kind"] != "code" {
                continue;
            }
            let mode: Mode = serde_json::from_value(c["settings"].get("mode").cloned().unwrap_or(s["mode"].clone())).unwrap();
            let r = run(c["source"].as_str().unwrap(), mode, s["precision"].as_u64().unwrap() as u32);
            assert_eq!(r["ok"], true, "{} / {}: {}", nb["title"], c["id"], r["error"]);
        }
    }
}
