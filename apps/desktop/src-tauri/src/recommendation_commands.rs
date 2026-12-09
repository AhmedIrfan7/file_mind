//! Tauri command handler for cleanup recommendations. Same thin-adapter
//! contract as `commands.rs`. Execution of a recommendation's items reuses
//! `duplicate_commands::trash_selected_paths` and `restore_trash_action`;
//! there is no separate execute path for recommendations.

use atlas_recommender::{get_recommendations, Recommendation};
use tauri::AppHandle;
use time::OffsetDateTime;

use crate::state::run_blocking;

/// Every current cleanup recommendation: empty folders, forgotten
/// installers, old archives, and screenshot pileups.
#[tauri::command]
pub async fn get_cleanup_recommendations(app: AppHandle) -> Result<Vec<Recommendation>, String> {
    run_blocking(app, |state| {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        get_recommendations(&state.db.lock(), now).map_err(|e| e.to_string())
    })
    .await
}
