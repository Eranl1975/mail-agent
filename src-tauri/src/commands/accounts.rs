/// IPC commands for account management.
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::AppResult;
use crate::storage::{accounts::Account, db::Database};

#[derive(Debug, Deserialize)]
pub struct AddAccountRequest {
    pub provider: String, // "gmail" | "microsoft" | "imap"
    pub alias: String,
}

#[derive(Debug, Serialize)]
pub struct AddAccountResponse {
    pub account_id: String,
    pub provider: String,
    pub alias: String,
}

/// Begin OAuth login for Gmail or Microsoft, or add IMAP account via manual config.
#[tauri::command]
pub async fn add_account(
    req: AddAccountRequest,
    _db: State<'_, Database>,
) -> Result<AddAccountResponse, String> {
    // TODO(P0): Call provider.oauth_login() → store result in DB
    // Audit: login_started, login_succeeded or login_failed
    let _ = req;
    Err("add_account not yet implemented".into())
}

#[tauri::command]
pub async fn list_accounts(db: State<'_, Database>) -> Result<Vec<Account>, String> {
    db.list_accounts().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_account(
    account_id: String,
    db: State<'_, Database>,
) -> Result<(), String> {
    // TODO(P0): Policy check (WipeAccount), revoke tokens, delete files, delete DB rows
    // Audit: token_revocation → deletion_completed
    let _ = (account_id, db);
    Err("remove_account not yet implemented".into())
}
