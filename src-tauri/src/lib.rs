// ── Module declarations ───────────────────────────────────────────────────────
pub mod audit;
pub mod classification;
pub mod commands;
pub mod crypto;
pub mod error;
pub mod policy;
pub mod providers;
pub mod secrets;
pub mod storage;
pub mod voice;

use tauri::Manager;
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use audit::logger::AuditLogger;
use commands::{accounts, export, messages, settings, sync, voice as voice_cmd};
use secrets::SecretStore;
use storage::db::Database;

/// Build and configure the Tauri application.
pub fn run() {
    // Structured logging — to stderr only, no network, no telemetry
    tracing_subscriber::registry()
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")))
        .init();

    tauri::Builder::default()
        // ── Plugins ───────────────────────────────────────────────────────
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        // ── App-level state ───────────────────────────────────────────────
        .setup(|app| {
            let app_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            std::fs::create_dir_all(&app_dir)?;

            let db_path = app_dir.join("mail_agent.db");
            let db = Database::open(db_path).expect("failed to open encrypted database");
            app.manage(db);

            // ── AuditLogger ───────────────────────────────────────────────
            // Retrieve or generate the HMAC signing key for the audit log.
            // Key lives in the OS keychain; raw bytes never touch disk.
            use base64::engine::{general_purpose::STANDARD as B64, Engine as _};
            let hmac_key_bytes = match SecretStore::get(SecretStore::audit_hmac_key())
                .expect("failed to access secret store for audit key")
            {
                Some(key_b64) => B64
                    .decode(key_b64.as_str())
                    .expect("invalid audit HMAC key in keychain"),
                None => {
                    let key = crate::crypto::aes::generate_key();
                    SecretStore::set(SecretStore::audit_hmac_key(), &key)
                        .expect("failed to store audit HMAC key");
                    B64.decode(&key).expect("invalid generated audit key")
                }
            };
            let audit_logger = AuditLogger::new(app_dir.join("audit.jsonl"), &hmac_key_bytes);
            app.manage(audit_logger);

            // TODO(P0): Schedule background sync tasks

            Ok(())
        })
        // ── IPC command surface (explicit allowlist) ───────────────────────
        .invoke_handler(tauri::generate_handler![
            // Accounts
            accounts::add_account,
            accounts::list_accounts,
            accounts::remove_account,
            // Messages
            messages::list_messages,
            messages::get_message,
            messages::move_message,
            // Sync
            sync::start_sync,
            sync::sync_status,
            // Voice
            voice_cmd::start_recording,
            voice_cmd::stop_recording,
            voice_cmd::generate_draft,
            voice_cmd::approve_and_send,
            // Export
            export::export_messages,
            // Settings
            settings::get_settings,
            settings::update_setting,
        ])
        .run(tauri::generate_context!())
        .expect("error while running mail-agent");
}
