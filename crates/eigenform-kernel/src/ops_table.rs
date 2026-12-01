//! Searchable operation / precision support table shown in the app's Reference panel.

use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct OperationRow {
    pub name: &'static str,
    pub signature: &'static str,
    pub description: &'static str,
    pub modes: &'static [&'static str],
    pub dense: bool,
    pub sparse: bool,
    pub example: &'static str,
}

const ALL: &[&str] = &["exact", "arbitrary", "fast"];
const NUMERIC: &[&str] = &["arbitrary", "fast"];

macro_rules! row {
    ($n:expr, $s:expr, $d:expr, $m:expr, $dense:expr, $ex:expr) => {
        OperationRow { name: $n, signature: $s, description: $d, modes: $m, dense: $dense, sparse: false, example: $ex }
    };
}

pub fn table() -> Vec<OperationRow> {
    vec![
        row!("+ − / ^", "a + b, a - b, a / b, a ^ n", "Scalar arithmetic with the promotion rules in docs/precision-contract.md", ALL, false, "(10^100 + 1) - 10^100"),
        row!("*", "A * B", "Matrix / operator product (order preserved). Scalar × matrix scales.", ALL, true, "[[0,1],[1,0]] * [[0,-i],[i,0]]"),
        row!(".*  ./", "A .* B, A ./ B", "Elementwise (Hadamard) product and division", ALL, true, "[[1,2],[3,4]] .* [[1,0],[0,1]]"),
        row!("with_precision", "with_precision(digits) { … }", "Run a block in arbitrary-precision mode at the given decimal working precision", ALL, false, "with_precision(100) { sqrt(2) * 1.0 }"),
        row!("bigfloat", "bigfloat(\"text\", digits = p)", "Parse decimal/scientific text directly at working precision (no binary64 round trip)", ALL, false, "bigfloat(\"1e-10000\") * bigfloat(\"1e10000\")"),
        row!("N", "N(x, digits)", "Numerical value of an exact or symbolic expression at the given precision", ALL, false, "N(sqrt(2), 50)"),
        row!("fast", "fast(x)", "Explicit conversion to machine binary64 (lossy)", ALL, true, "fast(1/3)"),
        row!("exact", "exact(x)", "Exact rational value of an inexact number's stored digits", ALL, true, "exact(bigfloat(\"0.125\"))"),
        row!("sqrt exp log sin cos tan", "sqrt(x) …", "Elementary functions; exact results when a closed form exists (radicals), otherwise unevaluated in Exact mode", ALL, true, "sqrt(12)"),
        row!("abs conj re im", "abs(z), conj(z), re(z), im(z)", "Complex parts and modulus", ALL, true, "abs(3 + 4*i)"),
        row!("transpose dagger", "transpose(A), dagger(A)", "Transpose and conjugate transpose", ALL, true, "dagger([[1, i], [0, 1]])"),
        row!("trace det", "trace(A), det(A)", "Trace; determinant by elimination (exact in Exact mode)", ALL, true, "det([[2, 1], [1, 3]])"),
        row!("solve inv", "solve(A, b), inv(A)", "Linear solve Ax = b (use this instead of inv(A)*b); singular systems are reported", ALL, true, "solve([[2, 1], [1, 3]], [1, 2])"),
        row!("kron", "kron(A, B, …)", "Kronecker / tensor product; first factor is the most significant index", ALL, true, "kron(ket(0), ket(1))"),
        row!("identity zeros", "identity(n), zeros(r, c)", "Constructors", ALL, true, "identity(3)"),
        row!("eigh", "eigh(H) → {values, vectors}", "Hermitian eigensystem by cyclic Jacobi at arbitrary precision or binary64; ascending eigenvalues, eigenvectors as columns. Exact input is evaluated at the notebook precision.", NUMERIC, true, "eigh([[2, 1], [1, 2]]).values"),
        row!("ket bra", "ket(\"01\"), ket(n, dim = d)", "Computational basis states (big-endian: leftmost digit = subsystem 0)", ALL, false, "ket(01)"),
        row!("inner outer", "inner(a, b), outer(a, b)", "⟨a|b⟩ (conjugates a) and |a⟩⟨b|", ALL, true, "inner([1, i]/sqrt(2), [1, i]/sqrt(2))"),
        row!("expect", "expect(O, ψ)", "Expectation value ⟨ψ|O|ψ⟩/⟨ψ|ψ⟩", ALL, true, "expect([[0,-i],[i,0]], (ket(0) + i*ket(1))/sqrt(2))"),
        row!("commutator", "commutator(A, B)", "AB − BA", ALL, true, "commutator([[0,1],[1,0]], [[0,-i],[i,0]])"),
        row!("normalize density", "normalize(ψ), density(ψ)", "Normalised state and |ψ⟩⟨ψ|", ALL, true, "density(normalize([1, 1]))"),
        row!("partial_trace", "partial_trace(ρ or ψ, keep, dims = [2, 2])", "Partial trace keeping the listed subsystems", ALL, true, "partial_trace((ket(00) + ket(11))/sqrt(2), 0)"),
        row!("map fold filter", "map(f, xs), fold(f, init, xs), filter(p, xs)", "Functional list operations with closures", ALL, false, "fold(fn(a, b) => a + b, 0, map(fn(x) => x^2, range(5)))"),
        row!("sort sum len range", "sort(xs), sum(xs), len(xs), range(a, b)", "List utilities", ALL, false, "sum(range(101))"),
        row!("record", "record(name = value, …)", "Key-value record; fields via r.name", ALL, false, "record(mass = 1, charge = -1).charge"),
        row!("hold substitute evaluate", "hold(expr), substitute(h, a = 3), evaluate(h)", "Held (unevaluated) expressions and scope-respecting substitution", ALL, false, "evaluate(substitute(hold(a*x), a = 3, x = 2))"),
        row!("scatter line", "scatter(xs, ys, y_offset = c, x_label, y_label, title)", "2D plot; offsets are subtracted at working precision before conversion to display coordinates", ALL, false, "scatter([0, 1, 2], [0, 1, 4], y_label = \"y\")"),
        row!("plot", "plot(f, a, b, samples = 400)", "Sample a function; domain errors and poles become gaps (no line across a pole)", ALL, false, "plot(fn(x) => 1/x, -1, 1)"),
        row!("precision type", "precision(x), type(x)", "Inspect a value's precision and scalar type", ALL, false, "precision(N(pi, 30))"),
    ]
}
