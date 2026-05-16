/// IPC commands for message read/move.
use serde::Deserialize;
use tauri::State;

use crate::storage::{db::Database, messages::Message};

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
