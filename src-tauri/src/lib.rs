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
use commands::{accounts, cleanup, export, messages, settings, sync, voice as voice_cmd};
use secrets::SecretStore;
use storage::db::Database;

/// Directory where downloaded emails and attachments are stored.
///
/// Platform-specific default locations:
/// - **Windows:** `C:\MailAgentEmails\accounts\` (legacy, user-visible in Explorer)
/// - **macOS:** `~/Library/Application Support/MailAgent/emails/accounts/`
/// - **Linux:** `$XDG_DATA_HOME/mailagent/emails/accounts/` (typically `~/.local/share/...`)
pub struct MailDataDir(pub std::path::PathBuf);

/// Resolve the platform-appropriate mail data directory.
///
/// On Windows, preserves the existing `C:\MailAgentEmails\accounts` location for
/// backward compatibility. On macOS/Linux, uses the OS-standard data directory.
pub fn resolve_mail_data_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::path::PathBuf::from(r"C:\MailAgentEmails\accounts")
    }
    #[cfg(target_os = "macos")]
    {
        dirs::data_dir()
            .unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                    .join("Library/Application Support")
            })
            .join("MailAgent/emails/accounts")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        dirs::data_dir()
            .unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                    .join(".local/share")
            })
            .join("mailagent/emails/accounts")
    }
}

/// Returns true if the current local time falls within the configured quiet hours.
fn in_quiet_hours(db: &storage::db::Database) -> bool {
    let enabled = db
        .get_setting("quiet_hours_enabled")
        .and_then(|s| s.parse::<bool>().ok())
        .unwrap_or(false);
    if !enabled {
        return false;
    }
    let start_str = db.get_setting("quiet_hours_start").unwrap_or_default();
    let end_str = db.get_setting("quiet_hours_end").unwrap_or_default();

    let parse_hhmm = |s: &str| -> Option<u32> {
        let mut p = s.splitn(2, ':');
        let h: u32 = p.next()?.parse().ok()?;
        let m: u32 = p.next()?.parse().ok()?;
        Some(h * 60 + m)
    };
    let now = {
        use chrono::Timelike;
        let t = chrono::Local::now();
        t.hour() * 60 + t.minute()
    };
    match (parse_hhmm(&start_str), parse_hhmm(&end_str)) {
        (Some(s), Some(e)) if s <= e => now >= s && now < e,
        (Some(s), Some(e)) => now >= s || now < e, // wraps midnight
        _ => false,
    }
}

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
        // Used from Rust only; the renderer has no permission to call it
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // ── App-level state ───────────────────────────────────────────────
        .setup(|app| {
            let app_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            std::fs::create_dir_all(&app_dir)?;

            // ── Mail data dir (platform-aware) ──────────────────────────
            // Windows: C:\MailAgentEmails\accounts\ (visible in Explorer)
            // macOS:   ~/Library/Application Support/MailAgent/emails/accounts/
            // Linux:   ~/.local/share/mailagent/emails/accounts/
            let mail_data_dir = resolve_mail_data_dir();
            std::fs::create_dir_all(&mail_data_dir).unwrap_or_else(|e| {
                panic!(
                    "failed to create mail data dir {}: {e}",
                    mail_data_dir.display()
                )
            });
            app.manage(MailDataDir(mail_data_dir));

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

            // ── Background sync scheduler ─────────────────────────────────
            let scheduler_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut background = cleanup::BackgroundCleanup::default();
                loop {
                    let interval_secs = scheduler_handle
                        .state::<Database>()
                        .get_setting("sync_interval_seconds")
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(300)
                        .max(60); // enforce minimum 60 s

                    tokio::time::sleep(std::time::Duration::from_secs(interval_secs)).await;

                    if in_quiet_hours(&scheduler_handle.state::<Database>()) {
                        continue;
                    }

                    let accounts: Vec<_> = scheduler_handle
                        .state::<Database>()
                        .list_accounts()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|a| a.enabled)
                        .collect();

                    for account in &accounts {
                        let account_id = &account.id;
                        let db = scheduler_handle.state::<Database>();
                        let audit = scheduler_handle.state::<AuditLogger>();
                        if let Err(e) = crate::commands::sync::run_sync(
                            account_id,
                            &db,
                            &scheduler_handle,
                            &audit,
                        )
                        .await
                        {
                            tracing::warn!(account_id, "background sync failed: {e}");
                        }
                    }

                    // ── Post-sync cleanup ────────────────────────────────
                    // Move promotional mail to quarantine for each account if enabled.
                    // Nothing is deleted here; deletion needs the user's approval.
                    let app = scheduler_handle.clone();
                    let finished = tokio::task::spawn_blocking(move || {
                        let db = app.state::<Database>();
                        let root = cleanup::mail_root(&app.state::<MailDataDir>().0);
                        for account in &accounts {
                            let Some(address) = accounts::mail_address(&db, account) else {
                                continue;
                            };
                            let resources = app.path().resource_dir().ok();
                            let enabled = || settings::auto_cleanup_enabled(&db);
                            if let Err(e) = background.run(&address, &root, resources, enabled) {
                                tracing::warn!(account.id, "background cleanup failed: {e}");
                            }
                        }
                        background
                    })
                    .await;
                    background = finished.unwrap_or_default();
                }
            });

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
            messages::mark_read,
            messages::move_message,
            messages::delete_message,
            messages::fetch_message_body,
            messages::list_attachments,
            messages::get_attachment_bytes,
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
            // Cleanup
            cleanup::run_cleanup,
            // Settings
            settings::get_settings,
            settings::update_setting,
        ])
        .run(tauri::generate_context!())
        .expect("error while running mail-agent");
}
