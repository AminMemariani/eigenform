# Baseline measurements

Machine: Apple Silicon (arm64), macOS 27.2.1, single kernel thread, release build of
`eigenform-cli` (same kernel as the app). Timings from `/usr/bin/time -l`, whole process
(parse + evaluate + print). These are a first baseline, not tuned targets; a proper
criterion benchmark suite with peak-memory reporting is still to come.

| Workload | Scalar type | Wall | CPU (user) | Peak RSS |
| --- | --- | --- | --- | --- |
| `eigh` of 4×4 tridiagonal, smallest eigenvalue = (3 − √5)/2 | BigFloat[100] | < 0.01 s | < 0.01 s | 3.2 MB |
| same at 500 digits | BigFloat[500] | 0.01 s | < 0.01 s | 3.6 MB |
| 60×60 × 60×60 exact Gaussian-integer product, before optimisation | Exact complex | 0.74 s | 0.74 s | 17 MB |
| same, after Gaussian-integer fast path | Exact complex | 0.35 s* | 0.04 s | not measured |
| 300×300 complex binary64 product (matrix built by interpreted `map`) | Complex f64 | 0.69 s | 0.64 s | 202 MB |

\* wall time includes process start-up; CPU time is the meaningful figure.

Observations for the next optimisation pass:

* Building large matrices through interpreted closures dominates the binary64 benchmark;
  the matmul kernel itself is a tight i-k-j loop. Typed array storage (one `Vec<f64>` instead of
  one `Num` per entry) and `faer` for binary64 BLAS-level kernels are the next steps.
* Each `Num` currently costs ~2 kB for exact values; shape-aware typed storage will cut this.
