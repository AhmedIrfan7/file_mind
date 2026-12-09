//! Tauri command handlers for the life timeline (M7): a day/month histogram
//! of file creation, plus auto-detected screenshot and project bursts. Same
//! thin-adapter contract as `storage_commands.rs`: pure reads, no execution
//! path of their own.

use atlas_core::{
    get_timeline, project_bursts, screenshot_bursts, Burst, Granularity, TimelineResponse,
    BURST_SAMPLE_LIMIT, PROJECT_BURST_MIN_COUNT, SCREENSHOT_BURST_MIN_COUNT,
};
use tauri::AppHandle;
use time::OffsetDateTime;

use crate::state::run_blocking;

const SECONDS_PER_DAY: i64 = 86_400;

fn days_ago(days: u32) -> i64 {
    OffsetDateTime::now_utc().unix_timestamp() - i64::from(days) * SECONDS_PER_DAY
}

fn since_unix(since_days: Option<u32>) -> Option<i64> {
    since_days.map(days_ago)
}

/// The timeline histogram at `granularity`, optionally restricted to the
/// last `since_days` days.
#[tauri::command]
pub async fn get_life_timeline(
    granularity: Granularity,
    since_days: Option<u32>,
    app: AppHandle,
) -> Result<TimelineResponse, String> {
    run_blocking(app, move |state| {
        get_timeline(&state.db.lock(), granularity, since_unix(since_days))
            .map_err(|e| e.to_string())
    })
    .await
}

/// Days with an unusually high number of screenshot creations, optionally
/// restricted to the last `since_days` days. Thresholds are fixed (see
/// `atlas_core::timeline`), not user-configurable yet.
///
/// `since_days` matching `get_life_timeline`'s parameter is deliberate: both
/// are driven by the same view-window selector in the UI, and previously
/// only the histogram actually respected it while bursts silently always
/// showed all-time data regardless of the selected window.
#[tauri::command]
pub async fn get_screenshot_bursts(
    since_days: Option<u32>,
    app: AppHandle,
) -> Result<Vec<Burst>, String> {
    run_blocking(app, move |state| {
        screenshot_bursts(
            &state.db.lock(),
            SCREENSHOT_BURST_MIN_COUNT,
            BURST_SAMPLE_LIMIT,
            since_unix(since_days),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

/// Folder-and-day pairs with an unusually high number of file creations at
/// once, optionally restricted to the last `since_days` days. Thresholds are
/// fixed (see `atlas_core::timeline`), not user-configurable yet.
#[tauri::command]
pub async fn get_project_bursts(
    since_days: Option<u32>,
    app: AppHandle,
) -> Result<Vec<Burst>, String> {
    run_blocking(app, move |state| {
        project_bursts(
            &state.db.lock(),
            PROJECT_BURST_MIN_COUNT,
            BURST_SAMPLE_LIMIT,
            since_unix(since_days),
        )
        .map_err(|e| e.to_string())
    })
    .await
}
