# Eigenform precision contract

All rules below are implemented in one place: `crates/eigenform-kernel/src/num.rs` (promotion
and arithmetic) and `bigf.rs` (arbitrary-precision reals).

## Modes

| Mode | Literals | Scalars | Shown as |
| --- | --- | --- | --- |
| **Exact** | `0.1` is exactly `1/10`; integers are unbounded | Gaussian rationals combined with square-root radicals (`sqrt(2)/2`, `1/3 + 2*sqrt(2)*i`); anything else stays an unevaluated expression (`sin(1)`, `pi`) | `Rational (exact)`, `Algebraic (exact radicals)`, `Symbolic` |
| **Arbitrary** | decimal/scientific text is parsed *directly* at the working precision (no binary64 round-trip); integers stay exact | base-10 floats with `precision + 12` guard digits | `BigFloat[p]`, `Complex BigFloat[p]` |
| **Fast** | IEEE-754 binary64 | `f64`, complex `f64` | `f64 (binary64)` |

`with_precision(p) { … }` runs a block in Arbitrary mode at `p` digits. A cell may override the
notebook mode and precision. *Display digits* only affect formatting; they never change what is
computed or stored.

## Promotion

| lhs \ rhs | Exact | BigFloat[q] | f64 |
| --- | --- | --- | --- |
| Exact | Exact | BigFloat[q] | f64 |
| BigFloat[p] | BigFloat[p] | BigFloat[min(p, q)] | **error** |
| f64 | f64 | **error** | f64 |

* Mixing arbitrary precision with binary64 is refused with a hint. The user must write
  `fast(x)` (accept binary64) or `bigfloat("…")` / `N(x, digits)` (stay high precision).
* `bigfloat(x)` of a binary64 value is refused: digits lost in the double cannot be recovered.
* Real ⊕ complex → complex.
* Numerical-only operations (`eigh`) evaluate exact input at the notebook working precision;
  exact inputs carry no uncertainty, so nothing is lost.

## Provenance and significance

* A BigFloat carries `prec`, the number of significant digits it **claims**.
* Products and quotients: `prec = min(p, q)`.
* Sums and differences track absolute uncertainty, so `1.000…001 − 1` keeps only the digits
  that survive cancellation. In the 1e-80 example the eigenvalues have 100 digits; their
  difference `2e-80` is labelled `BigFloat[20]` — exactly the digits that are meaningful.
* `exp` loses `log10|x|` digits of relative accuracy and the label reflects it.
* Raising the precision later never increases a value's `prec`.

## Error vocabulary

| Term | Meaning in Eigenform |
| --- | --- |
| working precision | digits the kernel computes with (`precision` + guard digits) |
| claimed precision `prec` | digits the value is labelled with after significance tracking |
| solver tolerance | convergence threshold of an iterative method (Jacobi: off-diagonal ≤ ‖A‖·10^(−working digits)) |
| residual | measured `‖A v − λ v‖`; compute it explicitly (see the fixtures) |
| certified | **not claimed by any operation yet.** No result carries a rigorous error bound; ball arithmetic is planned. |

## Singularities and domain errors

* Exact and BigFloat division by zero, `log(0)`, `0^-n`, poles of `tan`: `domain` diagnostic with a source span.
* binary64 follows IEEE-754 (`Infinity`, `NaN`) and shows the value literally.
* Limits: |decimal exponent| ≤ 10^12, precision ≤ 100 000 digits, integer powers ≤ 10^6,
  exact powers ≤ 64 Mbit, call depth ≤ 400, dense results ≤ 5·10^7 elements. Exceeding any is a
  `limit` diagnostic.

## Serialization

Values cross IPC, files and clipboard as tagged JSON (`docs/ipc-contract.md`). BigFloats use
`canonical()` — every stored digit in scientific notation — so `parse(canonical(x)) == x`
exactly (tested). JSON numbers appear only for metadata and plot display coordinates.
