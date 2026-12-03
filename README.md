<div align="center">

# Eigenform

**An offline scientific notebook for quantum physicists: exact, arbitrary-precision, and fast arithmetic in one kernel.**

[![build](https://github.com/AminMemariani/eigenform/actions/workflows/build.yml/badge.svg)](https://github.com/AminMemariani/eigenform/actions/workflows/build.yml)
![platform](https://img.shields.io/badge/tested-macOS%20Apple%20Silicon-blue)
![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green)
![status](https://img.shields.io/badge/status-milestone%201%20of%205-orange)

<img src="docs/images/example.png" alt="Eigenform resolving a 1e-80 energy splitting at 100 digits" width="820">

</div>

Eigenform is a desktop notebook (Tauri 2 + Rust + React) where you can write a Hamiltonian,
choose how numbers behave, and get results you can trust to the last digit you asked for.
It needs **no internet connection, account, API key, Python, or other runtime** after installation.

```text
with_precision(100) {
    let e0    = bigfloat("1")
    let delta = bigfloat("1e-80")
    let H = [[e0, delta], [delta, e0]]
    let E = sort(eigh(H).values)
    display(E[1] - E[0])                                     # → 2 × 10⁻⁸⁰
    scatter([0, 1], E, y_offset = e0, y_label = "E − 1")    # two points at ±1e-80
}
```

In ordinary double precision both eigenvalues round to 1 and the splitting vanishes; at 100 digits
the Hermitian eigensolver resolves it, and the plot subtracts the offset *before* converting to
screen coordinates, so the two points really appear on opposite sides of zero.

---

## Download

| Your computer | Download |
| --- | --- |
| **Mac** (Apple Silicon or Intel, macOS 11 or newer) | [**Eigenform-macOS.dmg**](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-macOS.dmg) |
| **Windows** 10 or 11 (64-bit) | [**Eigenform-Windows-Setup.exe**](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Windows-Setup.exe) |
| **Linux** (Ubuntu 22.04+, Debian 12+) | [Eigenform-Linux.deb](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Linux.deb) · [Eigenform-Linux.AppImage](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Linux.AppImage) |

Not sure what to do with the file? Follow [Install in a few clicks](#install-in-a-few-clicks) below.
All versions are on the [Releases page](https://github.com/AminMemariani/eigenform/releases).

---

## Contents

- [Download](#download)
- [Install in a few clicks](#install-in-a-few-clicks)
- [Features](#features)
- [Install for developers](#install-for-developers)
- [Quick start](#quick-start)
- [The language](#the-language)
- [Number modes and the precision contract](#number-modes-and-the-precision-contract)
- [Quantum conventions](#quantum-conventions)
- [Notebook files](#notebook-files)
- [Headless CLI](#headless-cli)
- [Development](#development)
- [Architecture](#architecture)
- [Testing](#testing)
- [Performance](#performance)
- [Roadmap and project status](#roadmap-and-project-status)
- [Troubleshooting](#troubleshooting)
- [Contributing](#contributing)
- [License](#license)

---

## Install in a few clicks

No programming knowledge is needed. Installing takes about two minutes and works without an
internet connection afterwards.

> **Why does my computer warn me?** Eigenform is free and not yet signed with a paid Apple or
> Microsoft certificate, so the first time you open it your computer asks whether you trust it.
> This happens only once. The steps below show exactly what to click.

### On a Mac

1. Download [**Eigenform-macOS.dmg**](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-macOS.dmg).
   One file works on any Mac running macOS 11 (Big Sur) or newer, with an Apple chip (M1, M2, M3, …) or an Intel chip.
2. Open your **Downloads** folder and double-click **Eigenform-macOS.dmg**. A window opens.
3. Drag the **Eigenform** icon onto the **Applications** folder in that window.
4. Close the window, then eject the disk: in Finder's sidebar, click the ⏏ button next to **Eigenform**.
5. Open **Applications** and double-click **Eigenform**.
6. The first time, macOS says it *"could not verify Eigenform"*. Click **Done** (not *Move to Trash*).
7. Open **System Settings** (Apple menu  → System Settings) → **Privacy & Security**. Scroll down
   to the message about Eigenform and click **Open Anyway**, then confirm with your password or
   Touch ID.
   *On macOS 14 or older you can instead right-click (or Control-click) Eigenform in Applications and choose **Open**.*
8. Eigenform opens. From now on it starts normally, like any other app.

### On Windows

1. Download [**Eigenform-Windows-Setup.exe**](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Windows-Setup.exe).
2. Open your **Downloads** folder and double-click **Eigenform-Windows-Setup.exe**.
3. If a blue window says *"Windows protected your PC"*, click **More info**, then **Run anyway**.
4. Click **Next** and then **Install**. No administrator password is needed: Eigenform installs
   just for your user account. If your computer lacks the Microsoft WebView2 component, the
   installer adds it automatically.
5. Click **Finish**. Eigenform is now in the **Start menu**: press the Windows key and type *Eigenform*.

### On Linux

- **Ubuntu or Debian:** download [Eigenform-Linux.deb](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Linux.deb)
  and double-click it to open it in your software center, then click **Install**. (Terminal
  alternative: `sudo apt install ./Eigenform-Linux.deb`.)
- **Any other distribution:** download [Eigenform-Linux.AppImage](https://github.com/AminMemariani/eigenform/releases/latest/download/Eigenform-Linux.AppImage),
  right-click it → **Properties** → **Permissions** → tick **Allow executing file as program**, then double-click it.

### First steps after installing

1. On the welcome screen, click **Try a quantum example**. Within a few seconds you see a
   calculation and a plot. If you do, everything works.
2. Click inside a grey code box, change a number, and press **Shift + Enter** to recalculate.
3. Use **Save** in the toolbar to keep your work.

### Updating and uninstalling

- **Update:** download the newest file from the links above and install it the same way; it replaces the old version. Your saved notebooks are not touched.
- **Uninstall on Mac:** drag **Eigenform** from Applications to the Trash.
- **Uninstall on Windows:** **Settings → Apps → Installed apps → Eigenform → Uninstall**.
- Your notebooks are ordinary files wherever you saved them, so uninstalling never deletes them.

### Something went wrong?

| What you see | What to do |
| --- | --- |
| Mac: *"Eigenform is damaged and can't be opened"* | Download the `.dmg` again (the file may have been cut off) and repeat the Mac steps. If the message stays, open the **Terminal** app, paste `xattr -cr /Applications/Eigenform.app`, press Return, and open Eigenform again. |
| Mac: no **Open Anyway** button in Privacy & Security | Try to open Eigenform once more first (step 5); the button appears for about an hour after that attempt. |
| Windows: no **Run anyway** button | Click **More info** first; the button only appears after that. Some company computers block unsigned apps. In that case, ask your IT department. |
| The app opens but the example shows an error | Click **Restart kernel** in the toolbar and try again. If it persists, please [open an issue](https://github.com/AminMemariani/eigenform/issues) with a screenshot. |

---

## Features

| Area | What you get |
| --- | --- |
| **Three number modes** | *Exact* (`0.1` is exactly 1/10, unbounded integers, exact radicals such as `sqrt(2)/2`), *Arbitrary precision* (decimal working precision you choose, such as 50, 100, 500, … up to 100 000 digits), and *Fast* binary64. The active mode and precision are shown next to every result. |
| **Honest precision** | Significance tracking: digits lost to cancellation are dropped from a value's label and never come back when you raise the precision. Mixing high-precision and binary64 values needs an explicit conversion. |
| **Linear algebra** | Matrix products that preserve operator order (`*`) and elementwise products (`.*`), transpose / conjugate transpose, trace, determinant, linear solve, inverse, Kronecker products, and a **Hermitian eigensolver (Jacobi) at any precision**, for real or complex matrices. |
| **Quantum toolkit** | `ket("01")`, inner and outer products, `expect`, `commutator`, `normalize`, `density`, and `partial_trace` with documented subsystem ordering. Results are exact when the input is exact. |
| **Language** | Functions, closures, `map`/`fold`/`filter`, `let` bindings, `if`/`for`/`while`, records with methods, held expressions with scope-respecting `substitute`, and helpful diagnostics with source spans and "did you mean…?" hints. |
| **Notebook UI** | Code and Markdown cells with KaTeX math, Shift+Enter to run, Stop and Restart kernel, a cancellable background kernel, stale-output marking, a command palette (⌘K), a searchable operation reference, a virtualized matrix inspector, and copy as text or LaTeX. |
| **Plots** | Scatter, line, and function plots; offset axes computed at working precision; poles drawn as gaps (no line across `1/x` at 0); a table view of the original values; export to SVG (physical size in mm), PNG (chosen DPI), and full-precision CSV. |
| **Files** | Versioned `.eigen.json` notebooks with stable cell IDs, atomic saves, autosave recovery, migration of older versions, and lossless storage of high-precision values. |
| **Same kernel everywhere** | The desktop app and the `eigenform` CLI call the same Rust evaluator. |

---

## Install for developers

Most people should use the [downloads above](#download). These options build Eigenform from source.

### Option 1: one command (macOS and Linux, builds from source)

```sh
curl -fsSL https://raw.githubusercontent.com/AminMemariani/eigenform/main/scripts/install.sh | bash
```

or, from a clone:

```sh
git clone https://github.com/AminMemariani/eigenform.git
cd eigenform
./scripts/install.sh          # or: make install
```

The script:

1. checks for **Rust** and **Node.js ≥ 20** (and WebKitGTK on Linux), offers to install Rust via
   rustup, and **asks before** running anything with `sudo`;
2. builds and installs the `eigenform` CLI into `~/.cargo/bin`;
3. builds the desktop app in release mode and installs it to
   - **macOS:** `~/Applications/Eigenform.app`
   - **Debian/Ubuntu:** the `.deb` package (asks for `sudo`), otherwise an AppImage in `~/.local/bin/eigenform-app`.

Options: `--prefix DIR` (install location), `--cli-only` (skip the desktop app), `--yes` (no prompts).
The first build takes about 3–5 minutes.

### Option 2: publish a new release (maintainers)

Pushing a version tag builds every installer in CI and publishes them under stable names, which
keeps the download links above pointing at the newest version:

```sh
# bump "version" in src-tauri/tauri.conf.json and package.json first
git tag v0.2.0 && git push origin v0.2.0
```

See [`.github/workflows/release.yml`](.github/workflows/release.yml). The macOS app is ad-hoc
signed and the Windows installer is unsigned; adding an Apple Developer ID and a Windows
code-signing certificate later removes the first-launch prompts.

### Option 3: manual build (any platform, including Windows)

1. Install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS
   (Windows: Microsoft C++ Build Tools and WebView2; Linux: `libwebkit2gtk-4.1-dev` and friends).
2. Install [Rust](https://rustup.rs) and [Node.js ≥ 20](https://nodejs.org).
3. Build:

```sh
git clone https://github.com/AminMemariani/eigenform.git
cd eigenform
npm ci --include=dev
npm run tauri build
```

Installers appear under `target/release/bundle/`.

---

## Quick start

<img src="docs/images/welcome.png" alt="Eigenform welcome screen" width="640">

1. Launch Eigenform and click **Try a quantum example**. The notebook runs and shows the
   2 × 10⁻⁸⁰ splitting and its plot.
2. Click a code cell, edit it, and press **Shift+Enter** to run it and move to the next cell.
3. Change **Mode** (Exact / Arbitrary precision / Fast) and **Precision** in the toolbar, or
   override them per cell from the cell's **⋯** menu. **Display digits** only changes formatting.
4. Open **Reference** for the searchable operation table; click an example to insert it.
5. **Save** writes a `.eigen.json` file. Reopening it shows the saved results immediately and
   does not run anything until you ask.

| Shortcut | Action |
| --- | --- |
| Shift+Enter | Run cell and move to the next |
| ⌘/Ctrl+Enter | Run cell in place |
| Alt+↑ / Alt+↓ | Previous / next cell |
| ⌘/Ctrl+K | Command palette |
| ⌘/Ctrl+S, ⇧⌘/Ctrl+S | Save, Save As |
| ⌘/Ctrl+Z (outside an editor) | Restore the last deleted cell |

Bundled examples (**Examples** menu):

- **Nearly degenerate energy levels:** the 100-digit eigenvalue problem shown above, plus the same matrix in binary64 for contrast.
- **Qubit toolkit:** Pauli algebra, ⟨Y⟩ for a complex state, Bell-state partial traces, and a two-spin spectrum.
- **Exact, arbitrary-precision and fast arithmetic:** `0.1 + 0.2`, `1e-10000 × 1e10000`, radicals, and a pole plotted without a false line.

---

## The language

```text
# numbers and modes
0.1 + 0.2                                  # Exact → 3/10
(10^100 + 1) - 10^100                      # Exact → 1
sqrt(12) * sqrt(3)                         # Exact → 6
with_precision(100) { sqrt(bigfloat("2")) }
N(pi, 60)                                  # 60-digit numerical value
fast(1/3)                                  # explicit binary64

# bindings, functions, control flow
let x = 3
fn square(v) => v^2
fn fact(n) { if n <= 1 { 1 } else { n * fact(n - 1) } }
let total = 0
for k in range(10) { total = total + k }
while total > 0 { total = total - 7 }

# functional style
map(fn(v) => v^2, range(5))                # [0, 1, 4, 9, 16]
fold(fn(a, b) => a + b, 0, [1, 2, 3])      # 6
filter(fn(v) => v > 1, [1, 2, 3])

# records with methods
let p = record(mass = 2, energy = fn(v) => v^2)
p.energy(3)

# held expressions and substitution
let h = hold(a*x)
evaluate(substitute(h, a = 3, x = 2))      # 6

# matrices: * is the operator product, .* is elementwise
let A = [[1, 2], [3, 4]]
A * A
A .* A
solve(A, [1, 2])                           # prefer solve over inv(A) * b
det(A)
eigh([[2, 1], [1, 2]]).values              # ascending eigenvalues

# plots
scatter([0, 1, 2], [0, 1, 4], y_label = "y")
plot(fn(x) => 1/x, -1, 1, samples = 201)   # pole becomes a gap
```

Rules worth knowing:

- Indexing is **zero-based**; `E[-1]` is the last element.
- `-2^2 == -4` (power binds tighter than unary minus); `^` is right-associative.
- Newlines end statements, except inside `()` / `[]` or after a binary operator.
- `#` and `//` start comments.
- `display(a, b, …)` shows intermediate values; the last expression of a cell is shown automatically.

The full list of operations, with the modes each supports, is in the app under **Reference**
(source: [`ops_table.rs`](crates/eigenform-kernel/src/ops_table.rs)).

---

## Number modes and the precision contract

| | Exact | Arbitrary precision | Fast |
| --- | --- | --- | --- |
| Literal `0.1` | exactly 1/10 | parsed from text at working precision | nearest binary64 |
| Scalars | Gaussian rationals + square-root radicals; otherwise kept unevaluated | decimal floats, precision + 12 guard digits | `f64`, complex `f64` |
| Label | `Rational (exact)`, `Algebraic (exact radicals)` | `BigFloat[p]` | `f64 (binary64)` |

Promotion: Exact combined with either inexact type becomes that type. BigFloat with BigFloat keeps
the **smaller** precision. **BigFloat with binary64 is an error**: convert explicitly with `fast(x)`
or stay precise with `bigfloat("…")` / `N(x, digits)`.

Every limit (exponent range ±10¹², precision ≤ 100 000 digits, recursion depth, dense size) produces
a clear `limit` diagnostic rather than a crash or a silent overflow. No result is currently labelled
*certified*; rigorous error bounds are on the roadmap.

Full details: [`docs/precision-contract.md`](docs/precision-contract.md).

---

## Quantum conventions

- **Basis order is big-endian:** `ket("01") = |0⟩ ⊗ |1⟩`, and `kron(A, B)` puts `A` on subsystem 0
  (the most significant index).
- `inner(a, b) = ⟨a|b⟩` conjugates the **first** argument; `outer(a, b) = |a⟩⟨b|`.
- `partial_trace(ρ_or_ψ, keep, dims = [2, 2])` keeps the listed subsystems; qubit dimensions are
  inferred when omitted.
- `*` never reorders operator products.
- Natural units (ℏ = 1) unless an example states otherwise.

```text
let X = [[0, 1], [1, 0]]
let Y = [[0, -i], [i, 0]]
let Z = [[1, 0], [0, -1]]
X*Y - Y*X == 2*i*Z                                       # true (exact)
expect(Y, (ket(0) + i*ket(1))/sqrt(2))                   # 1
partial_trace((ket(00) + ket(11))/sqrt(2), 0)            # [[1/2, 0], [0, 1/2]]
```

---

## Notebook files

Notebooks are JSON (`*.eigen.json`), format version 1:

- stable cell IDs, per-cell mode and precision overrides, and the engine version used;
- cached outputs stored as **tagged values**: high-precision numbers are canonical decimal
  strings that round-trip exactly, never JSON floats;
- atomic saves (temporary file, then rename), autosave every 30 s to the app-data folder with
  recovery on next launch, and automatic migration of pre-release (v0) files.

The tagged value encoding and the IPC commands are specified in
[`docs/ipc-contract.md`](docs/ipc-contract.md).

---

## Headless CLI

The CLI uses the same kernel as the app, which makes it useful for scripting, CI, and checking notebooks.

```sh
eigenform eval "0.1 + 0.2" --mode exact
# 3/10    ⟨Rational (exact)⟩

eigenform eval "N(pi, 60)" --mode exact --digits 60
eigenform eval "eigh([[2, 1], [1, 2]]).values" --mode arbitrary --precision 50 --json

eigenform run examples/qubit-toolkit.eigen.json     # runs code cells in order; non-zero exit on error
```

Install it alone with `cargo install --path crates/eigenform-cli` or `./scripts/install.sh --cli-only`.

---

## Development

Prerequisites: current stable Rust, Node.js ≥ 20, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
make dev          # = npm ci + npm run tauri dev  (hot-reloading desktop app)
```

| Task | Command |
| --- | --- |
| All tests | `make test` |
| Lint (clippy `-D warnings` + TypeScript) | `make lint` |
| Release app / macOS DMG | `make app` / `make dmg` |
| CLI into `~/.cargo/bin` | `make cli` |
| List all targets | `make help` |

> If your shell sets `NODE_ENV=production`, npm skips dev dependencies; the Makefile and install
> script already pass `--include=dev`.

---

## Architecture

```text
┌──────────────────────── Desktop app (Tauri 2) ─────────────────────────┐
│  React + TypeScript UI (src/)                                          │
│   cells · KaTeX · SVG plots · matrix inspector · palette · reference   │
│                 │  invoke(): tagged JSON, never raw floats              │
│  src-tauri/  thin command layer  ─── capabilities: dialogs only        │
└─────────────────┼──────────────────────────────────────────────────────┘
                  ▼
┌──────────── crates/eigenform-kernel (shared by app and CLI) ───────────┐
│  lexer → Pratt parser → AST (versioned) → evaluator (scopes, closures) │
│  num.rs   single promotion table: Exact | BigFloat | f64 (+ complex)   │
│  exact.rs Gaussian rationals × square-root radicals                    │
│  bigf.rs  decimal BigFloat (dashu) + guard digits + pi / trig / atan   │
│  linalg.rs products, elimination, Kronecker, partial trace, Jacobi     │
│  session.rs  worker thread · job IDs · cancellation · restart          │
│  notebook.rs format v1 · migration · atomic save · bundled examples    │
└────────────────────────────────────────────────────────────────────────┘
```

| Path | Contents |
| --- | --- |
| `crates/eigenform-kernel` | the kernel (pure Rust, no system libraries) |
| `crates/eigenform-cli` | the `eigenform` headless binary |
| `src-tauri` | desktop shell, bundling config, permission capabilities |
| `src` | frontend (React 18, Vite, TypeScript strict) |
| `examples` | notebooks bundled into the app |
| `docs` | precision contract, IPC contract, benchmarks, screenshots |
| `scripts/install.sh` | one-command installer |
| `.github/workflows` | CI (`build.yml`) and installer releases (`release.yml`) |

Design choices:

- **Pure-Rust numerics** (`num-bigint`, `num-rational`, `dashu-float`), so there are no native
  libraries to package and the build is the same on every platform. MPFR/FLINT/faer adapters are
  planned for heavier workloads.
- **Scientific values never become JavaScript numbers.** Only final plot display coordinates are floats.
- **The kernel runs on its own thread** with a 256 MB stack and cooperative cancellation; the UI
  thread never evaluates code, and a kernel panic becomes a diagnostic, not a crash.
- **Least-privilege permissions:** the webview may only open native file dialogs; all file I/O goes
  through the kernel's own commands. There is no shell or network access.

---

## Testing

```sh
cargo test --workspace     # 23 unit tests + 16 scientific acceptance fixtures
npm test                   # plot tick and gap-splitting tests
```

The fixtures ([`tests/fixtures.rs`](crates/eigenform-kernel/tests/fixtures.rs)) run through the
same entry point as the app and compare against independently computed references:

| Fixture | Checks |
| --- | --- |
| Literal parsing | `0.1 + 0.2 = 3/10`, `(10^100 + 1) − 10^100 = 1`, `1e-10000 · 1e10000` within 1e-95 of 1, lossless tagged round trip |
| Precision presets | `sqrt(2)` residual at 50, 100, and 500 digits |
| Nearly degenerate levels | gap = 2e-80 to relative error < 1e-15; plot points on opposite sides of zero; both energies preserved in exported data |
| Matrices | rectangular complex products in all three modes vs. plain loops; shape-mismatch, singular-matrix, and non-Hermitian diagnostics |
| Quantum | Pauli commutator (and its sign under reordering), ⟨Y⟩ = 1, Bell and product-state partial traces, eigen-residuals of a complex Hermitian matrix |
| Language | closures, records, loops, recursion, scope-respecting substitution, error spans and hints, recursion limit |
| Kernel | cancel a running job then keep working; restart clears state; poles become plot gaps |

---

## Performance

Baseline on Apple Silicon, single thread, release build (full table in [`docs/benchmarks.md`](docs/benchmarks.md)):

| Workload | Time |
| --- | --- |
| 4×4 Hermitian `eigh` at 500 digits | ≈ 10 ms |
| 60×60 exact complex-integer matrix product | 0.04 s CPU |
| 300×300 complex binary64 product (including building the matrix in the interpreter) | 0.69 s |

---

## Roadmap and project status

Eigenform is being built in five milestones. **Milestone 1 (installable notebook) is complete and
verified on macOS 27 / Apple Silicon.**

| Milestone | Scope | Status |
| --- | --- | --- |
| 1. Installable notebook | exact and high-precision arithmetic, matrices, plots, save and reopen | ✅ done (macOS arm64) |
| 2. Scientific kernel | symbolic calculus, root finding, quadrature, ODE and optimization solvers, LU/QR/SVD, least squares, sparse matrices and tensors, time evolution | ⏳ next |
| 3. Research workflow | `interact()` sliders and locators, Bloch-sphere notebook, 3D plots, PDF export | planned |
| 4. Data and deployment | curated data catalog and physical constants; Python/C/R/SQL/HTTP bridges; HTML and endpoint publishing | planned |
| 5. Cross-platform release | signed and notarized installers, clean-machine tests on Windows and Linux | planned (CI workflows exist, not yet exercised) |

Known limitations today: Windows, Linux, and Intel-Mac builds are configured in CI but untested;
release artifacts are unsigned; there are no rigorous (certified) error bounds yet; the language has
no `%` operator yet.

---

## Troubleshooting

| Problem | Fix |
| --- | --- |
| macOS says the app "can't be opened" or is "damaged" | Unsigned build: right-click → **Open**, or `xattr -dr com.apple.quarantine /Applications/Eigenform.app` |
| `npm` installed no dev dependencies | `NODE_ENV` is set to `production`: run `npm ci --include=dev` |
| Linux build fails with a `webkit2gtk` error | `sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev` |
| "cannot mix arbitrary-precision and machine numbers" | Intentional: wrap with `fast(x)` or use `bigfloat("…")` |
| A long calculation won't stop | Click **Stop**; if needed, **Restart kernel**. Your notebook text is never lost. |
| The welcome screen offers to recover a notebook | The last session ended with unsaved changes; click to restore them. |

---

## Contributing

Issues and pull requests are welcome.

1. Run `make lint` and `make test` before opening a PR.
2. Add a fixture to `crates/eigenform-kernel/tests/fixtures.rs` for any new scientific behaviour,
   with a reference value computed independently of the kernel.
3. Keep the precision contract intact: no scientific values as JSON floats, and no implicit
   BigFloat ↔ binary64 conversion.
4. New builtins need an entry in `ops_table.rs` so they appear in the in-app reference.

---

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
