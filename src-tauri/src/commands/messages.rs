/// IPC commands for message read/move.
use serde::{Deserialize, Serialize};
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
    _db: State<'_, Database>,
) -> Result<Option<Message>, String> {
    // TODO(P0): Fetch + return message (metadata only; body served via asset protocol from .eml)
    let _ = message_id;
    Err("get_message not yet implemented".into())
}

#[tauri::command]
pub async fn move_message(
    account_id: String,
    message_id: String,
    target_folder: String,
    user_approved: bool,
    _db: State<'_, Database>,
) -> Result<(), String> {
    // Policy: MoveMessage requires soft confirmation (user_approved from UI)
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::MoveMessage,
        triggered_by_ai: false,
        user_approved,
    })
    .map_err(|e| e.to_string())?;

    // TODO(P0): Call provider.move_message(), update DB, audit log
    let _ = (account_id, message_id, target_folder);
    Err("move_message not yet implemented".into())
}
