/// IPC commands for message read/move.
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::storage::{db::Database, messages::Message};

#[derive(Debug, Serialize)]
pub struct MessageBodyResponse {
    pub message_id: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub has_attachments: bool,
}

#[derive(Debug, Deserialize)]
pub struct ListMessagesRequest {
    pub account_id: Option<String>,
    pub folder: Option<String>,
    pub classification: Option<String>,
    pub unread_only: bool,
    pub limit: u32,
    pub offset: u32,
}

#[tauri::command]
pub async fn list_messages(
    req: ListMessagesRequest,
    db: State<'_, Database>,
) -> Result<Vec<Message>, String> {
    use crate::storage::messages::MessageQuery;
    db.list_messages(&MessageQuery {
        account_id: req.account_id,
        folder: req.folder,
        classification: req.classification,
        unread_only: req.unread_only,
        limit: req.limit,
        offset: req.offset,
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_message(
    message_id: String,
    db: State<'_, Database>,
) -> Result<Option<Message>, String> {
    db.get_message_by_id(&message_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mark_read(message_id: String, db: State<'_, Database>) -> Result<(), String> {
    db.mark_message_read(&message_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn move_message(
    account_id: String,
    message_id: String,
    target_folder: String,
    user_approved: bool,
    db: State<'_, Database>,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<(), String> {
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::MoveMessage,
        triggered_by_ai: false,
        user_approved,
    })
    .map_err(|e| e.to_string())?;

    let account = db
        .get_account(&account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {account_id} not found"))?;

    let msg = db
        .get_message_by_id(&message_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("message {message_id} not found"))?;

    use crate::providers::{
        gmail::client::GmailProvider,
        imap::client::{ImapConfig, ImapProvider},
        microsoft::client::MicrosoftProvider,
        traits::MailProvider,
    };

    match account.provider.as_str() {
        "gmail" => {
            let client_id = db.get_setting("gmail_oauth_client_id").unwrap_or_default();
            GmailProvider::new(client_id)
                .move_message(&account_id, &msg.provider_msg_id, &target_folder)
                .await
                .map_err(|e| e.to_string())?;
        }
        "microsoft" => {
            let client_id = db
                .get_setting("microsoft_oauth_client_id")
                .unwrap_or_default();
            MicrosoftProvider::new(client_id)
                .move_message(&account_id, &msg.provider_msg_id, &target_folder)
                .await
                .map_err(|e| e.to_string())?;
        }
        "imap" => {
            let config_json = db
                .get_setting(&format!("imap_config_{account_id}"))
                .ok_or_else(|| format!("no IMAP config for {account_id}"))?;
            let config: ImapConfig = serde_json::from_str(&config_json)
                .map_err(|e| format!("invalid IMAP config: {e}"))?;
            ImapProvider::with_config(config)
                .move_message(&account_id, &msg.provider_msg_id, &target_folder)
                .await
                .map_err(|e| e.to_string())?;
        }
        other => return Err(format!("unknown provider: {other}")),
    }

    db.update_message_folder(&message_id, &target_folder)
        .map_err(|e| e.to_string())?;

    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let mut ev = AuditEvent::new("move_message", ActorType::User, EventResult::Success);
        ev.account_id = Some(account_id.clone());
        ev.message_ref = Some(message_id.clone());
        let _ = audit.log(ev);
    }

    Ok(())
}

/// Fetch and parse the full MIME body of a message.
/// Uses the on-disk .eml cache if already downloaded; otherwise fetches from the provider.
#[tauri::command]
pub async fn fetch_message_body(
    account_id: String,
    message_id: String,
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
) -> Result<MessageBodyResponse, String> {
    let msg = db
        .get_message_by_id(&message_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("message {message_id} not found"))?;

    let raw_mime = get_raw_mime(&account_id, &message_id, &msg, &*db, &app_handle).await?;

    let mut text: Option<String> = None;
    let mut html: Option<String> = None;
    let mut has_attachments = false;
    if let Ok(parsed) = mailparse::parse_mail(&raw_mime) {
        walk_mime(&parsed, &mut text, &mut html, &mut has_attachments);
    } else {
        // Fallback: treat entire bytes as UTF-8 text
        text = Some(String::from_utf8_lossy(&raw_mime).into_owned());
    }

    Ok(MessageBodyResponse {
        message_id,
        text,
        html,
        has_attachments,
    })
}

/// Return raw MIME bytes — from disk cache if available, otherwise fetch from provider and save.
async fn get_raw_mime(
    account_id: &str,
    message_id: &str,
    msg: &Message,
    db: &Database,
    app_handle: &tauri::AppHandle,
) -> Result<Vec<u8>, String> {
    // Use on-disk cache if present
    if let Some(ref path_str) = msg.eml_path {
        let p = std::path::Path::new(path_str);
        if p.exists() {
            return std::fs::read(p).map_err(|e| format!("read cached eml: {e}"));
        }
    }

    // Fetch from provider
    use crate::providers::{
        gmail::client::GmailProvider,
        imap::client::{ImapConfig, ImapProvider},
        microsoft::client::MicrosoftProvider,
        traits::MailProvider,
    };

    let account = db
        .get_account(account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {account_id} not found"))?;

    let raw = match account.provider.as_str() {
        "gmail" => {
            let client_id = db.get_setting("gmail_oauth_client_id").unwrap_or_default();
            GmailProvider::new(client_id)
                .fetch_raw_message(account_id, &msg.provider_msg_id)
                .await
                .map_err(|e| e.to_string())?
        }
        "microsoft" => {
            let client_id = db
                .get_setting("microsoft_oauth_client_id")
                .unwrap_or_default();
            MicrosoftProvider::new(client_id)
                .fetch_raw_message(account_id, &msg.provider_msg_id)
                .await
                .map_err(|e| e.to_string())?
        }
        "imap" => {
            let config_json = db
                .get_setting(&format!("imap_config_{account_id}"))
                .ok_or_else(|| format!("no IMAP config for {account_id}"))?;
            let config: ImapConfig = serde_json::from_str(&config_json)
                .map_err(|e| format!("invalid IMAP config: {e}"))?;
            ImapProvider::with_config(config)
                .fetch_raw_message(account_id, &msg.provider_msg_id)
                .await
                .map_err(|e| e.to_string())?
        }
        other => return Err(format!("unknown provider: {other}")),
    };

    // Save to disk
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))?;
    let msg_dir = app_dir.join("messages").join(account_id);
    std::fs::create_dir_all(&msg_dir).map_err(|e| format!("create dir: {e}"))?;
    let eml_path = msg_dir.join(format!("{message_id}.eml"));
    std::fs::write(&eml_path, &raw.raw_mime).map_err(|e| format!("write eml: {e}"))?;

    // Update DB with path + content hash
    let hash = crate::crypto::aes::sha256_hex(&raw.raw_mime);
    let path_str = eml_path.to_string_lossy().into_owned();
    let _ = db.set_message_eml(message_id, &path_str, &hash);

    Ok(raw.raw_mime)
}

/// Recursively walk MIME parts, extracting text/plain and text/html body parts.
fn walk_mime(
    part: &mailparse::ParsedMail,
    text: &mut Option<String>,
    html: &mut Option<String>,
    has_attachments: &mut bool,
) {
    // Treat parts with Content-Disposition: attachment as attachments
    for hdr in &part.headers {
        if hdr.get_key().eq_ignore_ascii_case("content-disposition")
            && hdr.get_value().to_lowercase().starts_with("attachment")
        {
            *has_attachments = true;
            return;
        }
    }

    let mime = part.ctype.mimetype.as_str();
    if mime == "text/plain" && text.is_none() {
        *text = part.get_body().ok();
    } else if mime == "text/html" && html.is_none() {
        *html = part.get_body().ok();
    } else {
        for sub in &part.subparts {
            walk_mime(sub, text, html, has_attachments);
        }
    }
}
