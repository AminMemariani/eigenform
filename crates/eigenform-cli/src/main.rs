//! Headless Eigenform: same evaluator as the desktop app.
//!
//! ```text
//! eigenform eval "0.1 + 0.2" [--mode exact|arbitrary|fast] [--precision 100] [--digits 30] [--json]
//! eigenform run notebook.eigen.json [--json]     # runs code cells in document order
//! ```

use eigenform_kernel::eval::{Mode, Output};
use eigenform_kernel::{notebook, run_cell_threaded, CellResult, EvalSettings};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn usage() -> ExitCode {
    eprintln!("usage:\n  eigenform eval <source> [--mode exact|arbitrary|fast] [--precision N] [--digits N] [--json]\n  eigenform run <notebook.eigen.json> [--json]");
    ExitCode::from(2)
}

fn print_result(r: &CellResult, json: bool) {
    if json {
        println!("{}", serde_json::to_string(r).unwrap());
        return;
    }
    for o in &r.outputs {
        match o {
            Output::Value { text, type_label, .. } => println!("{text}    ⟨{type_label}⟩"),
            Output::Text { text } => println!("{text}"),
            Output::Plot { plot } => println!("<{} plot: {} series>", plot["type"].as_str().unwrap_or("?"), plot["series"].as_array().map(|s| s.len()).unwrap_or(0)),
        }
    }
    if let Some(e) = &r.error {
        eprintln!("{e}");
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return usage();
    }
    let json = args.iter().any(|a| a == "--json");
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let mut settings = EvalSettings::default();
    if let Some(m) = opt("--mode") {
        settings.mode = match m.as_str() {
            "exact" => Mode::Exact,
            "arbitrary" => Mode::Arbitrary,
            "fast" => Mode::Fast,
            _ => return usage(),
        };
    }
    if let Some(p) = opt("--precision").and_then(|p| p.parse().ok()) {
        settings.precision = p;
    }
    if let Some(d) = opt("--digits").and_then(|p| p.parse().ok()) {
        settings.display_digits = d;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    match args[0].as_str() {
        "eval" => {
            let r = run_cell_threaded("cli".into(), args[1].clone(), settings, cancel);
            print_result(&r, json);
            if r.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        "run" => {
            let nb = match notebook::load(std::path::Path::new(&args[1])) {
                Ok(nb) => nb,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            let base: EvalSettings = serde_json::from_value(nb["settings"].clone()).unwrap_or_default();
            let mut failed = false;
            for c in nb["cells"].as_array().into_iter().flatten() {
                if c["kind"] != "code" {
                    continue;
                }
                let mut s = base;
                if let Some(m) = c["settings"].get("mode").and_then(|m| serde_json::from_value(m.clone()).ok()) {
                    s.mode = m;
                }
                if let Some(p) = c["settings"].get("precision").and_then(|p| p.as_u64()) {
                    s.precision = p as u32;
                }
                if !json {
                    println!("── {} ──", c["id"].as_str().unwrap_or("?"));
                }
                let r = run_cell_threaded(c["id"].as_str().unwrap_or("").into(), c["source"].as_str().unwrap_or("").into(), s, cancel.clone());
                failed |= !r.ok;
                print_result(&r, json);
            }
            if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        _ => usage(),
    }
}
