//! Eigenform kernel. The desktop app, the headless CLI, and published endpoints all call
//! [`run_cell`], so every surface shares one evaluator and one precision contract.

pub mod ast;
pub mod bigf;
mod builtins;
pub mod error;
pub mod eval;
pub mod exact;
pub mod lexer;
pub mod linalg;
pub mod notebook;
pub mod num;
pub mod ops_table;
pub mod parser;
pub mod session;
pub mod value;

use error::Diagnostic;
use eval::{Interp, Mode, Output};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

pub const ENGINE_NAME: &str = "eigenform-kernel";
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalSettings {
    pub mode: Mode,
    pub precision: u32,
    pub display_digits: u32,
}

impl Default for EvalSettings {
    fn default() -> Self {
        EvalSettings { mode: Mode::Arbitrary, precision: 80, display_digits: 20 }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellResult {
    pub ok: bool,
    pub job_id: String,
    pub outputs: Vec<Output>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Diagnostic>,
    pub mode: Mode,
    pub precision: u32,
    pub elapsed_ms: f64,
}

/// Stack size for evaluation threads (deep expression trees recurse).
pub const EVAL_STACK_BYTES: usize = 256 * 1024 * 1024;

/// Evaluate a cell. Outputs: every `display(...)` call plus the value of the final expression.
/// On error the partial outputs produced before the error are kept.
pub fn run_cell(job_id: &str, source: &str, settings: EvalSettings, cancel: Arc<AtomicBool>) -> CellResult {
    run_cell_in(job_id, source, settings, cancel, Default::default())
}

/// Evaluate a cell inside an existing session scope.
pub fn run_cell_in(job_id: &str, source: &str, settings: EvalSettings, cancel: Arc<AtomicBool>, scope: std::rc::Rc<std::cell::RefCell<eval::Scope>>) -> CellResult {
    let t0 = Instant::now();
    let precision = settings.precision.clamp(1, bigf::MAX_PRECISION);
    let mut it = Interp::with_scope(settings.mode, precision, settings.display_digits.clamp(1, 10_000), cancel, scope);
    let result = parser::parse(source).and_then(|prog| it.run(&prog));
    let error = match result {
        Ok(v) => {
            it.emit_value(&v);
            None
        }
        Err(e) => Some(e),
    };
    CellResult {
        ok: error.is_none(),
        job_id: job_id.to_string(),
        outputs: it.outputs,
        error,
        mode: settings.mode,
        precision,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

/// Run on a dedicated thread with a large stack (blocking).
pub fn run_cell_threaded(job_id: String, source: String, settings: EvalSettings, cancel: Arc<AtomicBool>) -> CellResult {
    let jid = job_id.clone();
    let h = std::thread::Builder::new()
        .name(format!("eigenform-job-{job_id}"))
        .stack_size(EVAL_STACK_BYTES)
        .spawn(move || run_cell(&job_id, &source, settings, cancel))
        .expect("spawn evaluation thread");
    match h.join() {
        Ok(r) => r,
        Err(p) => {
            // A panic is a kernel bug; report it as a diagnostic and keep the app alive.
            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "unknown".into());
            CellResult {
                ok: false,
                job_id: jid,
                outputs: vec![],
                error: Some(Diagnostic::eval(format!("internal kernel error: {msg}")).with_hint("this is a bug; your notebook is unaffected — please report the cell source")),
                mode: settings.mode,
                precision: settings.precision,
                elapsed_ms: 0.0,
            }
        }
    }
}
