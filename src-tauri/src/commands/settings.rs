/// IPC commands for settings read/write.
use tauri::State;

use crate::storage::db::Database;

const SETTINGS_ALLOWLIST: &[&str] = &[
    "telemetry_enabled",
    "cloud_ai_enabled",
    "cloud_asr_enabled",
    "quiet_hours_enabled",
    "quiet_hours_start",
    "quiet_hours_end",
    "notification_badge",
    "notification_desktop",
    "default_taxonomy",
    "sync_interval_seconds",
    "auto_cleanup_enabled",
];

/// These settings require a proper recorded consent — block enabling via simple toggle.
const CONSENT_GATED: &[&str] = &["cloud_ai_enabled", "cloud_asr_enabled"];

/// Background cleanup is on unless the user turned it off.
pub fn auto_cleanup_enabled(db: &Database) -> bool {
    db.get_setting("auto_cleanup_enabled")
        .and_then(|s| s.parse::<bool>().ok())
        .unwrap_or(true)
}

#[tauri::command]
pub async fn get_settings(db: State<'_, Database>) -> Result<serde_json::Value, String> {
    let get_bool = |k: &str| -> bool {
        db.get_setting(k)
            .and_then(|s| s.parse::<bool>().ok())
            .unwrap_or(false)
    };
    let get_str = |k: &str| -> String { db.get_setting(k).unwrap_or_default() };
    let get_i64 = |k: &str| -> i64 {
        db.get_setting(k)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
    };

    Ok(serde_json::json!({
        "telemetry_enabled":     get_bool("telemetry_enabled"),
        "cloud_ai_enabled":      get_bool("cloud_ai_enabled"),
        "cloud_asr_enabled":     get_bool("cloud_asr_enabled"),
        "quiet_hours_enabled":   get_bool("quiet_hours_enabled"),
        "quiet_hours_start":     get_str("quiet_hours_start"),
        "quiet_hours_end":       get_str("quiet_hours_end"),
        "notification_badge":    get_bool("notification_badge"),
        "notification_desktop":  get_bool("notification_desktop"),
        "default_taxonomy":      get_str("default_taxonomy"),
        "sync_interval_seconds": get_i64("sync_interval_seconds"),
        "auto_cleanup_enabled":  auto_cleanup_enabled(&db),
    }))
}

#[tauri::command]
pub async fn update_setting(
    key: String,
    value: serde_json::Value,
    db: State<'_, Database>,
) -> Result<(), String> {
    // Allowlist check — no arbitrary key injection
    if !SETTINGS_ALLOWLIST.contains(&key.as_str()) {
        return Err(format!("unknown or read-only setting: {key}"));
    }

    // Consent gate — block enabling cloud features without a consent record
    if CONSENT_GATED.contains(&key.as_str()) && value.as_bool() == Some(true) {
        return Err(format!(
            "{key} requires explicit consent — consent flow not yet implemented"
        ));
    }

    // Serialize value as JSON and store (value is already typed, e.g. bool / number / string)
    let json_str = serde_json::to_string(&value).map_err(|e| e.to_string())?;

    // Use db.lock() directly to avoid the double-encoding issue in the set_setting helper
    db.lock()
        .execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            rusqlite::params![key, json_str],
        )
        .map_err(|e| e.to_string())?;

    Ok(())
}
