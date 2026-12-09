// This crate is a Tauri app binary, not a library other crates depend on, so
// `pub` items that never leave the crate are expected rather than a smell.
#![allow(unreachable_pub)]
// Tauri's #[tauri::command] extractors (State, AppHandle, Window) must be
// taken by value; that is the framework's contract, not a design choice we
// can revisit per-command.
#![allow(clippy::needless_pass_by_value)]

mod ai_commands;
mod commands;
mod duplicate_commands;
mod recommendation_commands;
mod search_commands;
mod state;
mod storage_commands;
mod timeline_commands;
mod volume;

use std::path::Path;

use tauri::Manager;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Above this size the log is rotated to `atlas.log.1` at the next launch.
const LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;

/// Logging as `docs/ARCHITECTURE.md` describes it: human-readable to stdout
/// in dev builds; structured JSON appended to `<app log dir>/atlas.log` in
/// release builds, which on Windows have no console at all, so stdout-only
/// logging (what v1.0.0 did) went nowhere. Rotation is deliberately simple
/// (one previous file, checked at startup) rather than a new dependency.
/// Panics are logged with a backtrace before the release profile's
/// `panic = "abort"` ends the process. No file contents are ever logged;
/// only paths, sizes, counts and error kinds.
fn init_logging(log_dir: &Path) {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if cfg!(debug_assertions) {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
    } else {
        let _ = std::fs::create_dir_all(log_dir);
        let path = log_dir.join("atlas.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_ROTATE_BYTES) {
            let _ = std::fs::rename(&path, log_dir.join("atlas.log.1"));
        }
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(file) => tracing_subscriber::fmt()
                .json()
                .with_env_filter(filter())
                .with_writer(std::sync::Mutex::new(file))
                .init(),
            Err(_) => tracing_subscriber::fmt().with_env_filter(filter()).init(),
        }
    }
    std::panic::set_hook(Box::new(|info| {
        tracing::error!(
            panic = %info,
            backtrace = %std::backtrace::Backtrace::force_capture(),
            "panic"
        );
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if let Ok(log_dir) = app.path().app_log_dir() {
                init_logging(&log_dir);
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "File Atlas starting");
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("resolve app data directory");
            std::fs::create_dir_all(&data_dir).expect("create app data directory");
            let db_path = data_dir.join("atlas.db");
            let state = AppState::new(&db_path).expect("initialize app state");
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_default_roots,
            commands::start_scan,
            commands::cancel_scan,
            commands::is_scanning,
            commands::get_home_summary,
            commands::get_top_largest,
            commands::get_top_oldest,
            commands::get_stale_bucket,
            commands::open_in_file_manager,
            search_commands::search_files,
            search_commands::save_search,
            search_commands::list_saved_searches,
            search_commands::delete_saved_search,
            duplicate_commands::hash_duplicates,
            duplicate_commands::cancel_hash,
            duplicate_commands::get_duplicate_groups,
            duplicate_commands::trash_selected_paths,
            duplicate_commands::restore_trash_action,
            duplicate_commands::list_recent_actions,
            recommendation_commands::get_cleanup_recommendations,
            storage_commands::get_storage_map_view,
            timeline_commands::get_life_timeline,
            timeline_commands::get_screenshot_bursts,
            timeline_commands::get_project_bursts,
            ai_commands::get_ai_status,
            ai_commands::get_ai_settings,
            ai_commands::set_ai_settings,
            ai_commands::build_search_index,
            ai_commands::cancel_search_index,
            ai_commands::semantic_search_files,
            ai_commands::translate_natural_language_query,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
