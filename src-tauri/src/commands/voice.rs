/// IPC commands for voice recording and transcript-to-draft flow.
/// Flow: record → transcribe → edit transcript → generate draft → user approves → send
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::storage::db::Database;

#[derive(Debug, Serialize)]
pub struct TranscriptResponse {
    pub transcript_id: String,
    pub text: String,
    pub backend: String,
    pub consent_ref: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DraftResponse {
    pub draft_id: String,
    pub account_id: String,
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    /// true if AI modified the text beyond the raw transcript
    pub ai_modified: bool,
}

/// Stub recording: transitions the UI to "recording" state; no audio capture yet.
#[tauri::command]
pub async fn start_recording() -> Result<(), String> {
    Ok(())
}

/// Stub transcription: returns a placeholder the user edits before drafting.
#[tauri::command]
pub async fn stop_recording() -> Result<TranscriptResponse, String> {
    Ok(TranscriptResponse {
        transcript_id: uuid::Uuid::new_v4().to_string(),
        text: "(Edit this placeholder with what you want to say before generating the draft)"
            .into(),
        backend: "manual".into(),
        consent_ref: None,
    })
}

#[derive(Debug, Deserialize)]
pub struct GenerateDraftRequest {
    pub transcript_id: String,
    pub edited_transcript: String, // user may have edited the raw transcript
    pub in_reply_to_message_id: Option<String>,
}

#[tauri::command]
pub async fn generate_draft(
    req: GenerateDraftRequest,
    db: State<'_, Database>,
) -> Result<DraftResponse, String> {
    let (from, to, subject, account_id) =
        if let Some(msg_id) = &req.in_reply_to_message_id {
            let msg = db
                .get_message_by_id(msg_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("message {msg_id} not found"))?;
            let account = db
                .get_account(&msg.account_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("account {} not found", msg.account_id))?;
            let subj = if msg.subject.starts_with("Re: ") {
                msg.subject.clone()
            } else {
                format!("Re: {}", msg.subject)
            };
            (account.alias, vec![msg.from_addr], subj, msg.account_id)
        } else {
            // New message — use the first enabled account
            let acc = db
                .list_accounts()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|a| a.enabled)
                .ok_or("no enabled account found — add an account first")?;
            (acc.alias.clone(), vec![], String::new(), acc.id)
        };

    Ok(DraftResponse {
        draft_id: uuid::Uuid::new_v4().to_string(),
        account_id,
        from,
        to,
        subject,
        body: req.edited_transcript,
        ai_modified: false,
    })
}

#[derive(Debug, Deserialize)]
pub struct ApproveSendRequest {
    pub draft_id: String,
    pub account_id: String,
    pub final_from: String,
    pub final_to: Vec<String>,
    pub final_cc: Vec<String>,
    pub final_subject: String,
    pub final_body: String,
    /// User explicitly confirmed send (must be true, else rejected)
    pub user_confirmed: bool,
}

#[tauri::command]
pub async fn approve_and_send(
    req: ApproveSendRequest,
    db: State<'_, Database>,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<String, String> {
    // Policy: SendEmail — requires human approval, blocked from AI trigger
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::SendEmail,
        triggered_by_ai: false,
        user_approved: req.user_confirmed,
    })
    .map_err(|e| e.to_string())?;

    let account = db
        .get_account(&req.account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {} not found", req.account_id))?;

    use crate::providers::{
        gmail::client::GmailProvider,
        imap::client::{ImapConfig, ImapProvider},
        microsoft::client::MicrosoftProvider,
        traits::{MailProvider, SendRequest},
    };

    let send_req = SendRequest {
        from: req.final_from.clone(),
        to: req.final_to.clone(),
        cc: req.final_cc.clone(),
        bcc: vec![],
        subject: req.final_subject.clone(),
        body_text: req.final_body.clone(),
        body_html: None,
        in_reply_to: None,
        references: vec![],
        attachments: vec![],
    };

    let provider_msg_id = match account.provider.as_str() {
        "gmail" => {
            let client_id = db.get_setting("gmail_oauth_client_id").unwrap_or_default();
            GmailProvider::new(client_id)
                .send_message(&req.account_id, &send_req)
                .await
                .map_err(|e| e.to_string())?
        }
        "microsoft" => {
            let client_id = db
                .get_setting("microsoft_oauth_client_id")
                .unwrap_or_default();
            MicrosoftProvider::new(client_id)
                .send_message(&req.account_id, &send_req)
                .await
                .map_err(|e| e.to_string())?
        }
        "imap" => {
            let config_json = db
                .get_setting(&format!("imap_config_{}", req.account_id))
                .ok_or_else(|| format!("no IMAP config for {}", req.account_id))?;
            let config: ImapConfig = serde_json::from_str(&config_json)
                .map_err(|e| format!("invalid IMAP config: {e}"))?;
            ImapProvider::with_config(config)
                .send_message(&req.account_id, &send_req)
                .await
                .map_err(|e| e.to_string())?
        }
        other => return Err(format!("unknown provider: {other}")),
    };

    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let mut ev = AuditEvent::new("send_email", ActorType::User, EventResult::Success);
        ev.account_id = Some(req.account_id.clone());
        let _ = audit.log(ev);
    }

    Ok(provider_msg_id)
}
