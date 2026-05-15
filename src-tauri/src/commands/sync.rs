/// IPC commands for sync control.
use tauri::State;

use crate::storage::db::Database;

#[tauri::command]
pub async fn start_sync(
    account_id: String,
    _db: State<'_, Database>,
) -> Result<(), String> {
    // TODO(P0): Trigger incremental sync for account_id via provider.sync_delta()
    // Audit: sync_started
    let _ = account_id;
    Err("start_sync not yet implemented".into())
}

#[tauri::command]
pub async fn sync_status(
    account_id: String,
    _db: State<'_, Database>,
) -> Result<serde_json::Value, String> {
    // TODO(P0): Return current sync state (last_synced_at, in_progress, error)
    let _ = account_id;
    Ok(serde_json::json!({ "status": "not_implemented" }))
}
