/// IPC commands for message read/move/attachments.
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use crate::storage::{db::Database, messages::Message};
use crate::MailDataDir;

#[derive(Debug, Serialize)]
pub struct MessageBodyResponse {
    pub message_id: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub has_attachments: bool,
    pub attachments: Vec<crate::storage::messages::Attachment>,
}

#[derive(Debug, Deserialize)]
pub struct ListMessagesRequest {
    pub account_id: Option<String>,
    pub folder: Option<String>,
    pub classification: Option<String>,
    pub unread_only: bool,
    /// Free-text search across from_addr and subject (LIKE, case-insensitive).
    pub search: Option<String>,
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
        search: req.search,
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

/// Load a message and make sure it belongs to `account_id`.
///
/// Provider IDs are only unique inside one account (an IMAP UID exists in every
/// mailbox), so using one with another account could act on an unrelated message.
pub(crate) fn message_of_account(
    db: &Database,
    account_id: &str,
    message_id: &str,
) -> Result<Message, String> {
    let msg = db
        .get_message_by_id(message_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("message {message_id} not found"))?;
    if msg.account_id != account_id {
        return Err(format!(
            "message {message_id} does not belong to account {account_id}"
        ));
    }
    Ok(msg)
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

    // Until the local folder is updated too, no sync may run for this account
    let lock = super::sync::account_lock(&account_id);
    let _turn = lock.lock().await;

    let msg = message_of_account(&db, &account_id, &message_id)?;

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

/// Delete a message.
///
/// `hard = false` (soft delete): marks retention_state = 'deleted' (reversible).
/// `hard = true` (hard delete): permanently removes the local DB record; requires
///   `user_approved = true` to satisfy the policy engine approval gate.
///
/// Neither variant calls the remote provider — server-side deletion is tracked as
/// future work (requires MailProvider::delete_message()).
#[tauri::command]
pub async fn delete_message(
    message_id: String,
    hard: bool,
    user_approved: bool,
    db: State<'_, Database>,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<(), String> {
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};

    PolicyEngine::authorize(&AuthContext {
        action: if hard {
            Action::DeleteMessageHard
        } else {
            Action::DeleteMessageSoft
        },
        triggered_by_ai: false,
        user_approved,
    })
    .map_err(|e| e.to_string())?;

    if hard {
        db.hard_delete_by_id(&message_id)
            .map_err(|e| e.to_string())?;
    } else {
        db.soft_delete_by_id(&message_id)
            .map_err(|e| e.to_string())?;
    }

    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let event_name = if hard {
            "hard_delete_message"
        } else {
            "soft_delete_message"
        };
        let mut ev = AuditEvent::new(event_name, ActorType::User, EventResult::Success);
        ev.message_ref = Some(message_id.clone());
        let _ = audit.log(ev);
    }

    Ok(())
}

/// Fetch and parse the full MIME body of a message.
/// Uses the on-disk .eml cache if already downloaded; otherwise fetches from the provider.
/// Also extracts inline attachments on first parse, saves them to disk, and records them in DB.
#[tauri::command]
pub async fn fetch_message_body(
    account_id: String,
    message_id: String,
    db: State<'_, Database>,
    app_handle: tauri::AppHandle,
) -> Result<MessageBodyResponse, String> {
    let msg = message_of_account(&db, &account_id, &message_id)?;

    let raw_mime = get_raw_mime(&account_id, &message_id, &msg, &db, &app_handle).await?;

    let mut text: Option<String> = None;
    let mut html: Option<String> = None;
    let mut has_attachments = false;
    let mut raw_attachments: Vec<RawAttachment> = Vec::new();

    if let Ok(parsed) = mailparse::parse_mail(&raw_mime) {
        walk_mime(
            &parsed,
            &mut text,
            &mut html,
            &mut has_attachments,
            &mut raw_attachments,
        );
    } else {
        // Fallback: treat entire bytes as UTF-8 text
        text = Some(String::from_utf8_lossy(&raw_mime).into_owned());
    }

    // Idempotent: return attachments already recorded in DB on repeated calls
    let existing_atts = db
        .get_attachments_for_message(&message_id)
        .unwrap_or_default();

    let attachments = if !existing_atts.is_empty() {
        existing_atts
    } else if !raw_attachments.is_empty() {
        // First parse — save attachment bytes to disk and record in DB
        save_raw_attachments(&account_id, &message_id, raw_attachments, &db, &app_handle)?
    } else {
        Vec::new()
    };

    Ok(MessageBodyResponse {
        message_id,
        text,
        html,
        has_attachments,
        attachments,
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

    // Save to disk — {mail_data_dir}/{account_id}/{message_id}.eml
    let mail_dir = app_handle.state::<MailDataDir>();
    let msg_dir = mail_dir.0.join(account_id);
    std::fs::create_dir_all(&msg_dir).map_err(|e| format!("create dir: {e}"))?;
    let eml_path = msg_dir.join(format!("{message_id}.eml"));
    std::fs::write(&eml_path, &raw.raw_mime).map_err(|e| format!("write eml: {e}"))?;

    // Update DB with path + content hash
    let hash = crate::crypto::aes::sha256_hex(&raw.raw_mime);
    let path_str = eml_path.to_string_lossy().into_owned();
    let _ = db.set_message_eml(message_id, &path_str, &hash);

    Ok(raw.raw_mime)
}

/// Save raw attachment bytes to disk and insert records into the DB.
fn save_raw_attachments(
    account_id: &str,
    message_id: &str,
    raw_attachments: Vec<RawAttachment>,
    db: &Database,
    app_handle: &tauri::AppHandle,
) -> Result<Vec<crate::storage::messages::Attachment>, String> {
    const MAX_ATT_BYTES: usize = 50 * 1024 * 1024; // 50 MB per attachment

    let mail_dir = app_handle.state::<MailDataDir>();
    let att_dir = mail_dir
        .0
        .join(account_id)
        .join(message_id)
        .join("attachments");
    std::fs::create_dir_all(&att_dir).map_err(|e| format!("create att dir: {e}"))?;

    let mut saved: Vec<crate::storage::messages::Attachment> = Vec::new();
    for raw_att in raw_attachments {
        if raw_att.data.len() > MAX_ATT_BYTES {
            continue; // skip oversized attachments
        }
        let safe_name = safe_filename(&raw_att.filename);
        let att_path = att_dir.join(&safe_name);
        if std::fs::write(&att_path, &raw_att.data).is_err() {
            continue;
        }
        let checksum = crate::crypto::aes::sha256_hex(&raw_att.data);
        let att = crate::storage::messages::Attachment {
            id: uuid::Uuid::new_v4().to_string(),
            message_id: message_id.to_owned(),
            filename: safe_name,
            mime_type: raw_att.mime_type,
            size_bytes: raw_att.data.len() as i64,
            local_path: Some(att_path.to_string_lossy().into_owned()),
            checksum: Some(checksum),
            downloaded: true,
        };
        let _ = db.insert_attachment(message_id, &att);
        saved.push(att);
    }
    Ok(saved)
}

/// List attachments for a message (populated after first fetch_message_body call).
#[tauri::command]
pub async fn list_attachments(
    message_id: String,
    db: State<'_, Database>,
) -> Result<Vec<crate::storage::messages::Attachment>, String> {
    db.get_attachments_for_message(&message_id)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct AttachmentBytesResponse {
    pub attachment_id: String,
    pub filename: String,
    pub mime_type: String,
    /// Base64-encoded file content; renderer creates a Blob URL and triggers download.
    pub data_base64: String,
}

/// Read a downloaded attachment from disk and return its content as base64.
#[tauri::command]
pub async fn get_attachment_bytes(
    attachment_id: String,
    db: State<'_, Database>,
) -> Result<AttachmentBytesResponse, String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

    let att = db
        .get_attachment_by_id(&attachment_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("attachment {attachment_id} not found"))?;

    let path_str = att
        .local_path
        .as_ref()
        .ok_or_else(|| "attachment not yet downloaded".to_owned())?;

    // Canonicalize to prevent path traversal
    let path = dunce::canonicalize(std::path::Path::new(path_str))
        .map_err(|e| format!("invalid attachment path: {e}"))?;

    let data = std::fs::read(&path).map_err(|e| format!("read attachment: {e}"))?;

    Ok(AttachmentBytesResponse {
        attachment_id,
        filename: att.filename,
        mime_type: att.mime_type,
        data_base64: B64.encode(&data),
    })
}

// ── Internal helpers ──────────────────────────────────────────────────────────

struct RawAttachment {
    filename: String,
    mime_type: String,
    data: Vec<u8>,
}

/// Recursively walk MIME parts, extracting text/plain, text/html, and attachments.
fn walk_mime(
    part: &mailparse::ParsedMail,
    text: &mut Option<String>,
    html: &mut Option<String>,
    has_attachments: &mut bool,
    raw_attachments: &mut Vec<RawAttachment>,
) {
    // Treat parts with Content-Disposition: attachment as attachments
    for hdr in &part.headers {
        if hdr.get_key().eq_ignore_ascii_case("content-disposition")
            && hdr.get_value().to_lowercase().starts_with("attachment")
        {
            *has_attachments = true;
            let filename = parse_disposition_filename(&part.headers)
                .unwrap_or_else(|| "attachment".to_owned());
            let mime_type = part.ctype.mimetype.clone();
            if let Ok(data) = part.get_body_raw() {
                raw_attachments.push(RawAttachment {
                    filename,
                    mime_type,
                    data,
                });
            }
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
            walk_mime(sub, text, html, has_attachments, raw_attachments);
        }
    }
}

/// Extract the filename parameter from Content-Disposition or Content-Type name=.
fn parse_disposition_filename(headers: &[mailparse::MailHeader]) -> Option<String> {
    for hdr in headers {
        let key = hdr.get_key();
        if key.eq_ignore_ascii_case("content-disposition") {
            let val = hdr.get_value();
            for segment in val.split(';') {
                let s = segment.trim();
                // RFC 5987 encoded: filename*=UTF-8''name.pdf
                if let Some(rest) = s.strip_prefix("filename*=") {
                    if let Some(encoded) = rest.splitn(3, '\'').nth(2) {
                        return urlencoding::decode(encoded).ok().map(|v| v.into_owned());
                    }
                    return Some(rest.trim_matches('"').to_owned());
                }
                if let Some(rest) = s.strip_prefix("filename=") {
                    return Some(rest.trim_matches('"').to_owned());
                }
            }
        }
        // Fallback: Content-Type name= parameter
        if key.eq_ignore_ascii_case("content-type") {
            let val = hdr.get_value();
            for segment in val.split(';') {
                let s = segment.trim();
                if let Some(rest) = s.strip_prefix("name=") {
                    return Some(rest.trim_matches('"').to_owned());
                }
            }
        }
    }
    None
}

/// Sanitize an attachment filename: strip to basename, keep only safe characters.
fn safe_filename(raw: &str) -> String {
    let basename = std::path::Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("attachment");
    let sanitized: String = basename
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
        .collect();
    // Remove ".." traversal sequences while preserving single dots (e.g. .gitignore)
    let safe = sanitized.trim().replace("..", "");
    let trimmed = safe.trim();
    if trimmed.is_empty() {
        "attachment".to_owned()
    } else {
        trimmed.to_owned()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::safe_filename;

    // ── Path traversal corpus (10+ patterns) ─────────────────────────────────

    #[test]
    fn traversal_dotdot_slash_stripped_to_basename() {
        assert_eq!(safe_filename("../../etc/passwd"), "passwd");
    }

    #[test]
    fn traversal_deep_dotdot_path() {
        assert_eq!(safe_filename("../../../etc/shadow"), "shadow");
    }

    #[test]
    fn traversal_absolute_unix_path() {
        assert_eq!(safe_filename("/etc/shadow"), "shadow");
    }

    #[test]
    fn traversal_root_only_path() {
        // Path::file_name() returns None for "/" → falls back to "attachment"
        assert_eq!(safe_filename("/"), "attachment");
    }

    #[test]
    fn traversal_dotdot_only() {
        // Path::file_name() returns None for ".." → falls back to "attachment"
        assert_eq!(safe_filename(".."), "attachment");
    }

    #[test]
    fn traversal_encoded_percent_slash_not_decoded() {
        // URL-encoded slash (%2F) is NOT decoded by safe_filename
        // Path::file_name() treats "..%2Fetc%2Fpasswd" as a single component on Unix
        // After filtering, "%" is stripped but digits/letters remain — result is safe
        let result = safe_filename("..%2Fetc%2Fpasswd");
        assert!(!result.contains('/'), "no real slash in result");
        assert!(!result.contains(".."), "no dotdot in result");
    }

    #[test]
    fn windows_unsafe_chars_stripped() {
        // Characters forbidden in Windows filenames: < > : " | ? *
        assert_eq!(safe_filename("file<>:\"|?*.txt"), "file.txt");
    }

    #[test]
    fn all_unsafe_chars_gives_attachment() {
        assert_eq!(safe_filename("<>:\"|?*"), "attachment");
        assert_eq!(safe_filename("   "), "attachment"); // whitespace only
    }

    #[test]
    fn normal_filename_preserved() {
        assert_eq!(
            safe_filename("report-2024_final.pdf"),
            "report-2024_final.pdf"
        );
        assert_eq!(safe_filename("my document.docx"), "my document.docx");
    }

    #[test]
    fn leading_trailing_whitespace_trimmed() {
        assert_eq!(safe_filename("  report.pdf  "), "report.pdf");
    }

    #[test]
    fn very_long_filename_does_not_panic() {
        let long = "a".repeat(10_000) + ".pdf";
        let result = safe_filename(&long);
        assert!(!result.is_empty());
    }

    #[test]
    fn empty_input_gives_attachment() {
        assert_eq!(safe_filename(""), "attachment");
    }

    #[test]
    fn hidden_dot_file_preserved() {
        // Dotfiles are valid — leading dot kept
        assert_eq!(safe_filename(".gitignore"), ".gitignore");
    }
}
