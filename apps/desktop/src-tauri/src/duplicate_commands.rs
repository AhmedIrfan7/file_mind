//! Tauri command handlers for hashing, duplicate detection, and the
//! trash/restore side of the safety pipeline. Same thin-adapter contract as
//! `commands.rs`.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use atlas_core::{
    find_duplicate_groups, hash_pending_duplicates, list_recent_trash_actions, restore_action,
    trash_paths, DuplicateGroup, HashProgress, HashStats, RestoreOutcome, TrashOutcome,
};
use atlas_db::ActionRow;
use atlas_platform::current;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use time::OffsetDateTime;

use crate::state::{run_blocking, AppState};

#[derive(Debug, Clone, Serialize)]
pub struct HashProgressEvent {
    pub files_hashed: u64,
    pub files_total: u64,
}

/// Start hashing every live file whose size collides with another file.
/// Returns immediately; progress arrives via `hash-progress` and
/// `hash-finished` events, matching the `start_scan` pattern.
///
/// The worker only takes the shared database lock for the short read and
/// per-file write steps, never while reading a file's bytes, so the rest of
/// the app stays usable for the whole pass.
#[tauri::command]
pub fn hash_duplicates(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.hash_running.swap(true, Ordering::SeqCst) {
        return Err("A hash pass is already running.".into());
    }
    state.hash_cancel.store(false, Ordering::SeqCst);

    let cancel = Arc::clone(&state.hash_cancel);
    let running = Arc::clone(&state.hash_running);
    let app_for_thread = app.clone();

    std::thread::spawn(move || {
        let state = app_for_thread.state::<AppState>();
        let app_for_events = app_for_thread.clone();
        let result = hash_pending_duplicates(
            || state.db.lock(),
            cancel.as_ref(),
            move |progress: HashProgress| {
                let _ = app_for_events.emit(
                    "hash-progress",
                    HashProgressEvent {
                        files_hashed: progress.files_hashed,
                        files_total: progress.files_total,
                    },
                );
            },
        );
        running.store(false, Ordering::SeqCst);
        let hash_stats = result.unwrap_or_else(|err| {
            tracing::error!(error = %err, "hash pass failed");
            HashStats {
                files_hashed: 0,
                errors: 0,
            }
        });
        let _ = app_for_thread.emit("hash-finished", hash_stats);
    });

    Ok(())
}

/// Cancel an in-progress hash pass. No-op if none is running.
#[tauri::command]
pub fn cancel_hash(state: State<'_, AppState>) {
    state.hash_cancel.store(true, Ordering::SeqCst);
}

/// The `limit` duplicate groups with the most wasted space.
#[tauri::command]
pub async fn get_duplicate_groups(
    limit: u32,
    app: AppHandle,
) -> Result<Vec<DuplicateGroup>, String> {
    run_blocking(app, move |state| {
        find_duplicate_groups(&state.db.lock(), limit).map_err(|e| e.to_string())
    })
    .await
}

/// Send `paths` to the OS trash, guardrails permitting. The UI is expected
/// to have already shown a preview and gotten explicit confirmation before
/// calling this; this command performs the actual, no-more-questions-asked
/// execution step of the safety pipeline. Returns one outcome per path; a
/// path that was refused or failed is reported with `ok: false` and a
/// reason, never silently dropped.
#[tauri::command]
pub async fn trash_selected_paths(
    paths: Vec<String>,
    app: AppHandle,
) -> Result<Vec<TrashOutcome>, String> {
    run_blocking(app, move |state| {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let platform = current();
        trash_paths(&state.db.lock(), &platform, &paths, now).map_err(|e| e.to_string())
    })
    .await
}

/// Restore a single previously trashed file by its `actions_log` id.
#[tauri::command]
pub async fn restore_trash_action(
    action_id: i64,
    app: AppHandle,
) -> Result<RestoreOutcome, String> {
    run_blocking(app, move |state| {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let platform = current();
        restore_action(&state.db.lock(), &platform, action_id, now).map_err(|e| e.to_string())
    })
    .await
}

/// The `limit` most recent trash actions that can still be undone, for a
/// "recently deleted" panel.
#[tauri::command]
pub async fn list_recent_actions(limit: u32, app: AppHandle) -> Result<Vec<ActionRow>, String> {
    run_blocking(app, move |state| {
        list_recent_trash_actions(&state.db.lock(), limit).map_err(|e| e.to_string())
    })
    .await
}
