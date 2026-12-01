//! A notebook kernel: one long-lived worker thread that owns the session's variables.
//!
//! * Jobs run in submission order on the worker (never on the UI thread).
//! * Every job has its own cancellation flag; `cancel_all` signals every queued/running job.
//! * A panic inside a job is caught, reported as a diagnostic, and the session scope is reset —
//!   the notebook and its saved inputs are unaffected.
//! * `restart` cancels everything and replaces the worker with a fresh, empty session.

use crate::error::Diagnostic;
use crate::eval::Scope;
use crate::{run_cell_in, CellResult, EvalSettings, EVAL_STACK_BYTES};
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

struct Job {
    id: String,
    source: String,
    settings: EvalSettings,
    cancel: Arc<AtomicBool>,
    reply: Sender<CellResult>,
}

struct Worker {
    tx: Sender<Job>,
}

fn spawn_worker() -> Worker {
    let (tx, rx): (Sender<Job>, Receiver<Job>) = channel();
    std::thread::Builder::new()
        .name("eigenform-kernel".into())
        .stack_size(EVAL_STACK_BYTES)
        .spawn(move || {
            let mut scope = Rc::new(RefCell::new(Scope::default()));
            while let Ok(job) = rx.recv() {
                let r = if job.cancel.load(Ordering::Relaxed) {
                    cancelled_result(&job)
                } else {
                    let s = scope.clone();
                    match catch_unwind(AssertUnwindSafe(|| run_cell_in(&job.id, &job.source, job.settings, job.cancel.clone(), s))) {
                        Ok(r) => r,
                        Err(p) => {
                            scope = Rc::new(RefCell::new(Scope::default()));
                            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "unknown".into());
                            CellResult {
                                ok: false,
                                job_id: job.id.clone(),
                                outputs: vec![],
                                error: Some(Diagnostic::eval(format!("internal kernel error: {msg}")).with_hint("the kernel session was reset; re-run the cells you need")),
                                mode: job.settings.mode,
                                precision: job.settings.precision,
                                elapsed_ms: 0.0,
                            }
                        }
                    }
                };
                let _ = job.reply.send(r);
            }
        })
        .expect("spawn kernel worker");
    Worker { tx }
}

fn cancelled_result(job: &Job) -> CellResult {
    CellResult {
        ok: false,
        job_id: job.id.clone(),
        outputs: vec![],
        error: Some(crate::eval::cancelled()),
        mode: job.settings.mode,
        precision: job.settings.precision,
        elapsed_ms: 0.0,
    }
}

pub struct Session {
    worker: Mutex<Worker>,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Session { worker: Mutex::new(spawn_worker()), jobs: Mutex::new(HashMap::new()) }
    }

    /// Submit a job and block until it finishes (call from a blocking task, not the UI thread).
    pub fn run(&self, id: &str, source: &str, settings: EvalSettings) -> CellResult {
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(id.to_string(), cancel.clone());
        let (reply, rx) = channel();
        let job = Job { id: id.to_string(), source: source.to_string(), settings, cancel, reply };
        let sent = self.worker.lock().unwrap().tx.send(job);
        let r = match sent {
            Ok(()) => rx.recv().ok(),
            Err(_) => None,
        };
        self.jobs.lock().unwrap().remove(id);
        r.unwrap_or_else(|| CellResult {
            ok: false,
            job_id: id.to_string(),
            outputs: vec![],
            error: Some(Diagnostic::new(crate::error::DiagKind::Cancelled, "the kernel was restarted while this job was queued")),
            mode: settings.mode,
            precision: settings.precision,
            elapsed_ms: 0.0,
        })
    }

    pub fn cancel(&self, id: &str) -> bool {
        match self.jobs.lock().unwrap().get(id) {
            Some(f) => {
                f.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    pub fn cancel_all(&self) {
        for f in self.jobs.lock().unwrap().values() {
            f.store(true, Ordering::Relaxed);
        }
    }

    /// Cancel all jobs and start a fresh worker with an empty scope.
    pub fn restart(&self) {
        self.cancel_all();
        *self.worker.lock().unwrap() = spawn_worker();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn variables_persist_and_restart_clears() {
        let s = Session::new();
        assert!(s.run("a", "let x = 41", EvalSettings::default()).ok);
        let r = s.run("b", "x + 1", EvalSettings::default());
        assert!(r.ok);
        s.restart();
        let r = s.run("c", "x + 1", EvalSettings::default());
        assert!(!r.ok);
    }

    #[test]
    fn cancel_running_job_then_continue() {
        let s = Arc::new(Session::new());
        let s2 = s.clone();
        let h = std::thread::spawn(move || s2.run("long", "let k = 0\nwhile true { k = k + 1 }", EvalSettings::default()));
        // wait until the job is registered, then cancel it
        loop {
            if s.cancel("long") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let r = h.join().unwrap();
        assert_eq!(r.error.unwrap().kind, crate::error::DiagKind::Cancelled);
        // edit + rerun in the same session works without restart
        assert!(s.run("next", "let y = 2\ny * 3", EvalSettings::default()).ok);
    }
}
