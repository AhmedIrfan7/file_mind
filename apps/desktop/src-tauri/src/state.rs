//! Shared application state managed by Tauri.
//!
//! One SQLite connection lives behind a mutex for the lifetime of the app.
//! This matches the single-writer model from ADR 0003: every command that
//! touches the database goes through this one connection, so writes and
//! reads never race each other.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use atlas_db::{apply_migrations, open};
use parking_lot::Mutex;
use tauri::{AppHandle, Manager};

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub scan_cancel: Arc<AtomicBool>,
    pub scan_running: Arc<AtomicBool>,
    pub hash_cancel: Arc<AtomicBool>,
    pub hash_running: Arc<AtomicBool>,
    pub embed_cancel: Arc<AtomicBool>,
    pub embed_running: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(db_path: &Path) -> anyhow::Result<Self> {
        let mut conn = open(db_path)?;
        apply_migrations(&mut conn)?;
        atlas_core::seed_protected_paths(&conn, now_unix())?;
        Ok(Self {
            db: Mutex::new(conn),
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_running: Arc::new(AtomicBool::new(false)),
            hash_cancel: Arc::new(AtomicBool::new(false)),
            hash_running: Arc::new(AtomicBool::new(false)),
            embed_cancel: Arc::new(AtomicBool::new(false)),
            embed_running: Arc::new(AtomicBool::new(false)),
        })
    }
}

fn now_unix() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

/// Run `job` on Tauri's blocking thread pool instead of the main thread.
///
/// A plain (non-`async`) `#[tauri::command]` runs on the main thread, the
/// same thread that pumps the window's message loop. Any command that waits
/// there (on the shared database mutex while a background job holds it, on
/// disk I/O while trashing, or on a multi-second HTTP call to Ollama)
/// freezes the whole window: it cannot be moved or repainted, and every
/// other command queues behind it. Measured on the real app before this:
/// a trivial `is_scanning` call took 8.8 s while a 9 s natural-language
/// translation was running. Every command that touches the database, the
/// network or the filesystem goes through here, as an `async` command that
/// awaits the blocking job.
///
/// `spawn_blocking` rather than `#[tauri::command(async)]`: the AI layer uses
/// `reqwest::blocking`, which panics when called from inside an async
/// runtime's worker, and a blocking pool thread is exactly what it expects.
pub async fn run_blocking<T, F>(app: AppHandle, job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, String> + Send + 'static,
{
    let result = tauri::async_runtime::spawn_blocking(move || job(app.state::<AppState>().inner()))
        .await
        .map_err(|e| format!("background task failed: {e}"))?;
    if let Err(error) = &result {
        tracing::warn!(%error, "command failed");
    }
    result
}
