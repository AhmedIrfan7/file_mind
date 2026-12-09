//! Tauri command handlers for search and saved searches. Same thin-adapter
//! contract as `commands.rs`.

use atlas_search::{parse, saved, search, SavedSearch, SearchHit};
use tauri::AppHandle;
use time::OffsetDateTime;

use crate::state::run_blocking;

/// Run `query_text` (the filter DSL from `atlas_search::parser`) against the
/// index and return up to `limit` hits.
#[tauri::command]
pub async fn search_files(
    query_text: String,
    limit: u32,
    app: AppHandle,
) -> Result<Vec<SearchHit>, String> {
    run_blocking(app, move |state| {
        let query = parse(&query_text).map_err(|e| e.to_string())?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        search(&state.db.lock(), &query, now, limit).map_err(|e| e.to_string())
    })
    .await
}

/// Save `query_text` under `name`, replacing any existing saved search with
/// the same name.
#[tauri::command]
pub async fn save_search(name: String, query_text: String, app: AppHandle) -> Result<i64, String> {
    run_blocking(app, move |state| {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        saved::save(&state.db.lock(), &name, &query_text, now).map_err(|e| e.to_string())
    })
    .await
}

/// All saved searches, most recently created first.
#[tauri::command]
pub async fn list_saved_searches(app: AppHandle) -> Result<Vec<SavedSearch>, String> {
    run_blocking(app, |state| {
        saved::list(&state.db.lock()).map_err(|e| e.to_string())
    })
    .await
}

/// Delete a saved search by id.
#[tauri::command]
pub async fn delete_saved_search(id: i64, app: AppHandle) -> Result<(), String> {
    run_blocking(app, move |state| {
        saved::delete(&state.db.lock(), id).map_err(|e| e.to_string())
    })
    .await
}
