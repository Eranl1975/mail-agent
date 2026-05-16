/// IPC commands for sync control.
use tauri::State;

use crate::providers::{
    gmail::client::GmailProvider,
    imap::client::{ImapConfig, ImapProvider},
    microsoft::client::MicrosoftProvider,
    traits::MailProvider,
};
use crate::storage::{
    db::Database,
    messages::NewMessage,
};

/// Core sync logic — called by both the IPC command and the background scheduler.
pub async fn run_sync(
    account_id: &str,
    db: &Database,
    app_handle: &tauri::AppHandle,
    audit: &crate::audit::logger::AuditLogger,
) -> Result<(), String> {
    let account = db
        .get_account(account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {account_id} not found"))?;

    // Extract cursor (provider-specific opaque string) from sync_state JSON
    let cursor_owned = account
        .sync_state
        .get("cursor")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let cursor = cursor_owned.as_deref();

    // Build provider and run delta sync
    let delta = match account.provider.as_str() {
        "gmail" => {
            let client_id = db
                .get_setting("gmail_oauth_client_id")
                .unwrap_or_default();
            let provider = GmailProvider::new(client_id);
            provider
                .sync_delta(account_id, cursor)
                .await
                .map_err(|e| e.to_string())?
        }
        "microsoft" => {
            let client_id = db
                .get_setting("microsoft_oauth_client_id")
                .unwrap_or_default();
            let provider = MicrosoftProvider::new(client_id);
            provider
                .sync_delta(account_id, cursor)
                .await
                .map_err(|e| e.to_string())?
        }
        "imap" => {
            let config_json = db
                .get_setting(&format!("imap_config_{account_id}"))
                .ok_or_else(|| format!("no IMAP config for {account_id}"))?;
            let config: ImapConfig = serde_json::from_str(&config_json)
                .map_err(|e| format!("invalid IMAP config: {e}"))?;
            let provider = ImapProvider::with_config(config);
            provider
                .sync_delta(account_id, cursor)
                .await
                .map_err(|e| e.to_string())?
        }
        other => return Err(format!("unknown provider: {other}")),
    };

    // Upsert added messages into local DB
    for envelope in &delta.added {
        let msg = NewMessage {
            account_id: account_id.to_owned(),
            provider: account.provider.clone(),
            provider_msg_id: envelope.provider_msg_id.clone(),
            conversation_id: envelope.conversation_id.clone(),
            folder: envelope.folder.clone(),
            from_addr: envelope.from_addr.clone(),
            to_addrs: envelope.to_addrs.clone(),
            cc_addrs: envelope.cc_addrs.clone(),
            subject: envelope.subject.clone(),
            date_sent: envelope.date_sent.clone(),
            date_received: envelope.date_received.clone(),
        };
        // Ignore per-message errors so one bad message doesn't abort the sync
        let _ = db.upsert_message(&msg);
    }

    // Soft-delete messages that disappeared on the server
    for provider_msg_id in &delta.removed {
        let _ = db.soft_delete_message(account_id, provider_msg_id);
    }

    // Desktop notification when new messages arrived
    if !delta.added.is_empty() {
        use tauri_plugin_notification::NotificationExt;
        let count = delta.added.len();
        let body = format!(
            "{count} new message{}",
            if count == 1 { "" } else { "s" }
        );
        let _ = app_handle
            .notification()
            .builder()
            .title("Mail Agent")
            .body(&body)
            .show();
    }

    // Persist updated cursor
    if let Some(next_cursor) = &delta.next_cursor {
        let sync_state = serde_json::json!({ "cursor": next_cursor });
        db.update_sync_state(account_id, &sync_state)
            .map_err(|e| e.to_string())?;
    }

    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let mut ev = AuditEvent::new("sync_completed", ActorType::System, EventResult::Success);
        ev.account_id = Some(account_id.to_owned());
        ev.reason_code = Some(format!(
            "{} added, {} removed",
            delta.added.len(),
            delta.removed.len()
        ));
        let _ = audit.log(ev);
    }

    Ok(())
}

#[tauri::command]
pub async fn start_sync(
    account_id: String,
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<(), String> {
    run_sync(&account_id, &*db, &app_handle, &*audit).await
}

#[tauri::command]
pub async fn sync_status(
    account_id: String,
    db: State<'_, Database>,
) -> Result<serde_json::Value, String> {
    let account = db
        .get_account(&account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {account_id} not found"))?;

    Ok(serde_json::json!({
        "account_id": account_id,
        "provider": account.provider,
        "sync_state": account.sync_state,
        "enabled": account.enabled,
    }))
}
