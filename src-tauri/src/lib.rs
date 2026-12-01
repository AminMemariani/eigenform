//! Tauri shell: thin IPC layer over the shared kernel. All scientific work happens in
//! `eigenform-kernel` on a worker thread; commands here only move tagged JSON.

use eigenform_kernel::session::Session;
use eigenform_kernel::{notebook, ops_table, CellResult, EvalSettings};
use serde_json::Value as Json;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

struct Kernel(Arc<Session>);

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
async fn run_cell(kernel: State<'_, Kernel>, job_id: String, source: String, settings: EvalSettings) -> Result<CellResult, String> {
    let session = kernel.0.clone();
    // Blocking pool: the UI thread is never used for evaluation.
    tauri::async_runtime::spawn_blocking(move || session.run(&job_id, &source, settings)).await.map_err(err)
}

#[tauri::command]
fn cancel_job(kernel: State<'_, Kernel>, job_id: String) -> bool {
    kernel.0.cancel(&job_id)
}

#[tauri::command]
fn restart_kernel(kernel: State<'_, Kernel>) {
    kernel.0.restart();
}

#[tauri::command]
async fn save_notebook(path: String, notebook: Json) -> Result<(), String> {
    notebook::save(&PathBuf::from(path), &notebook).map_err(err)
}

#[tauri::command]
async fn load_notebook(path: String) -> Result<Json, String> {
    notebook::load(&PathBuf::from(path)).map_err(err)
}

fn autosave_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(err)?.join("autosave.eigen.json"))
}

#[tauri::command]
async fn autosave(app: AppHandle, notebook: Json) -> Result<(), String> {
    notebook::save(&autosave_path(&app)?, &notebook).map_err(err)
}

#[tauri::command]
async fn recover_autosave(app: AppHandle) -> Result<Option<Json>, String> {
    let p = autosave_path(&app)?;
    if !p.exists() {
        return Ok(None);
    }
    // A corrupt recovery file must never block startup.
    Ok(notebook::load(&p).ok())
}

#[tauri::command]
fn list_examples() -> Vec<Json> {
    notebook::examples()
}

#[tauri::command]
fn operation_table() -> Vec<ops_table::OperationRow> {
    ops_table::table()
}

/// Used for SVG / CSV / LaTeX exports to a path chosen in the native save dialog.
#[tauri::command]
async fn write_text_file(path: String, contents: String) -> Result<(), String> {
    notebook::write_atomic(&PathBuf::from(path), contents.as_bytes()).map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Kernel(Arc::new(Session::new())))
        .invoke_handler(tauri::generate_handler![
            run_cell,
            cancel_job,
            restart_kernel,
            save_notebook,
            load_notebook,
            autosave,
            recover_autosave,
            list_examples,
            operation_table,
            write_text_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running Eigenform");
}
