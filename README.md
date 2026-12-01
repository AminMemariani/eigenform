# Eigenform

An offline scientific notebook for quantum physicists, built with Tauri 2 and Rust.
Exact arithmetic, arbitrary decimal precision, and fast binary64 share one evaluator;
the desktop app and the headless CLI run the same kernel.

## Install (scientists)

**macOS (Apple Silicon):** open `Eigenform_<version>_aarch64.dmg`, drag **Eigenform** to
Applications, and launch it. Local builds are unsigned: on first launch, right-click → **Open**.
Then click **Try a quantum example**. No terminal, account, or internet connection is needed.

Windows, Linux, and Intel-Mac installers are produced by CI (`.github/workflows/build.yml`) but
have **not been exercised yet** (see Status).

## Develop

Prerequisites: Rust ≥ 1.80, Node ≥ 20, and the [Tauri system prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install            # if NODE_ENV=production is set, add: --include=dev
npm run tauri dev      # one command: Vite + desktop app with hot reload
```

| Task | Command |
| --- | --- |
| Kernel + fixture tests | `cargo test --workspace` |
| Frontend type-check, build, tests | `npm run build && npm test` |
| macOS app + DMG | `npm run tauri build -- --bundles app,dmg` |
| Headless evaluation | `cargo run -p eigenform-cli -- eval "0.1 + 0.2" --mode exact` |
| Run a notebook headless | `cargo run -p eigenform-cli -- run examples/qubit-toolkit.eigen.json` |

## Layout

| Path | Contents |
| --- | --- |
| `crates/eigenform-kernel` | lexer, parser, expression model, exact / BigFloat / f64 numbers, linear algebra, Hermitian eigensolver, quantum helpers, plots, notebook format, kernel session |
| `crates/eigenform-cli` | headless `eigenform` binary |
| `src-tauri` | desktop shell: IPC commands, capabilities (dialogs only) |
| `src` | React + TypeScript notebook UI, SVG plots, matrix inspector |
| `examples` | bundled notebooks |
| `docs/precision-contract.md` | modes, promotion, significance tracking, limits |
| `docs/ipc-contract.md` | tagged value encoding and IPC commands |

## The language in one screen

```text
0.1 + 0.2                           # Exact mode → 3/10
with_precision(100) { sqrt(bigfloat("2")) }
let X = [[0, 1], [1, 0]]            # matrices are nested lists
X * Y - Y * X                       # * = operator product (order kept), .* = elementwise
eigh(H).values                      # Hermitian eigenvalues, ascending
partial_trace((ket(00) + ket(11))/sqrt(2), 0)   # → [[1/2, 0], [0, 1/2]] exactly
fn f(x) => x^2;  map(f, range(5));  fold(fn(a, b) => a + b, 0, [1, 2, 3])
record(mass = 1, energy = fn(v) => v^2 / 2).energy(3)
evaluate(substitute(hold(a*x), a = 3, x = 2))   # → 6
scatter(xs, ys, y_offset = e0, y_label = "E − 1")
plot(fn(x) => 1/x, -1, 1)           # no line across the pole
```

Zero-based indexing. Basis order is big-endian: `ket("01") = |0⟩⊗|1⟩`, and `kron(A, B)` puts A on
subsystem 0. Natural units (ℏ = 1) unless stated. The full operation / precision support table
is in the app under **Reference**.

## Status (milestone 1 of 5)

Proven on **macOS 27 / Apple Silicon only**:

| Milestone-1 requirement | Evidence |
| --- | --- |
| Install and launch | `Eigenform.app` (9.5 MB) and DMG (4 MB) built with `npm run tauri build`; launched, welcome screen shown |
| Example → result + figure in ≤ 3 actions | **Try a quantum example** (1 click) showed `2 × 10⁻⁸⁰` and the offset scatter at ±1e-80 inside the installed app |
| Exact and high-precision arithmetic | fixtures `exact_literals`, `extreme_exponents_at_100_digits`, `precision_presets` (50/100/500) |
| Matrix products | `rectangular_complex_product_matches_reference` (exact, BigFloat, f64 vs. independent loops) |
| Save / reopen without precision loss | `atomic_roundtrip_preserves_digits`, `canonical_roundtrip`; v0 → v1 migration test |
| Quantum identities | Pauli commutator, ⟨Y⟩ = 1, Bell partial trace = I/2, `ket(01)` reductions — all exact |
| Cancel and continue | `cancel_running_job_then_continue` (kernel session) |

**Not done yet** (later milestones): symbolic calculus (differentiate/integrate/series/solve),
ODE / quadrature / root / optimisation solvers, LU/QR/SVD/least squares, sparse matrices and
tensors, interactive controls (`interact`) and the Bloch-sphere notebook, 3D plots, PDF export,
rigorous (certified) error bounds, the curated data catalog, Python/C/R/SQL/HTTP bridges,
HTML/endpoint publishing, signed and notarized releases, and installers tested on Windows, Linux,
and Intel Macs.
