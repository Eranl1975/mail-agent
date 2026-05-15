/// IPC commands for settings read/write.
use tauri::State;

use crate::storage::db::Database;

#[tauri::command]
pub async fn get_settings(db: State<'_, Database>) -> Result<serde_json::Value, String> {
    // TODO(P0): Query all rows from settings table, return as JSON object
    let _ = db;
    Ok(serde_json::json!({
        "telemetry_enabled": false,
        "cloud_ai_enabled": false,
        "cloud_asr_enabled": false,
        "notification_desktop": true,
        "sync_interval_seconds": 300
    }))
}

#[tauri::command]
pub async fn update_setting(
    key: String,
    value: serde_json::Value,
    db: State<'_, Database>,
) -> Result<(), String> {
    // TODO(P0): Validate key is in allowlist, serialize value, UPDATE settings
    // Sensitive settings (cloud_ai_enabled, cloud_asr_enabled) require consent gating
    let _ = (key, value, db);
    Err("update_setting not yet implemented".into())
}
