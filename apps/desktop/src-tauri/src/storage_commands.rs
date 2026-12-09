//! Tauri command handler for the storage map (treemap) view. Same
//! thin-adapter contract as `commands.rs`: purely a read, no execution path
//! of its own.

use atlas_core::{get_storage_map, StorageMapFilter, StorageMapResponse};
use tauri::AppHandle;
use time::OffsetDateTime;

use crate::state::run_blocking;

const SECONDS_PER_DAY: i64 = 86_400;

/// The treemap view for `path` (top-level scan roots if `None`), optionally
/// narrowed to one category and/or to files modified in the last
/// `since_days` days.
#[tauri::command]
pub async fn get_storage_map_view(
    path: Option<String>,
    category: Option<String>,
    since_days: Option<u32>,
    app: AppHandle,
) -> Result<StorageMapResponse, String> {
    run_blocking(app, move |state| {
        let since_unix = since_days.map(|days| {
            OffsetDateTime::now_utc().unix_timestamp() - i64::from(days) * SECONDS_PER_DAY
        });
        let filter = StorageMapFilter {
            category,
            since_unix,
        };
        get_storage_map(&state.db.lock(), path.as_deref(), &filter).map_err(|e| e.to_string())
    })
    .await
}
