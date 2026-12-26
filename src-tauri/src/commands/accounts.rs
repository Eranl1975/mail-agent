/// IPC commands for account management.
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::AppResult;
use crate::providers::imap::client::{ImapAuthMethod, ImapConfig};
use crate::secrets::SecretStore;
use crate::storage::{accounts::Account, db::Database};

// ── Request / response types ──────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct AddAccountRequest {
    pub provider: String, // "gmail" | "microsoft" | "imap"
    /// Display alias (OAuth providers override this with the authenticated email)
    pub alias: String,
    /// Required when provider == "imap"
    pub imap_config: Option<ImapSetupParams>,
}

/// Parameters for manually configuring an IMAP/SMTP account.
#[derive(Debug, Deserialize)]
pub struct ImapSetupParams {
    pub imap_host: String,
    pub imap_port: u16,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub username: String,
    /// "app_password" or "oauth_bearer"
    pub auth_method: String,
    /// Plain-text app-password (only for auth_method == "app_password").
    /// Stored IMMEDIATELY in OS keychain; cleared from memory after that.
    pub app_password: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AddAccountResponse {
    pub account_id: String,
    pub provider: String,
    pub alias: String,
}

// ── Commands ──────────────────────────────────────────────────────────────────

/// Begin OAuth login for Gmail/Microsoft, or add IMAP account via manual config.
///
/// For OAuth providers this opens the system browser and blocks until the
/// PKCE callback is received (up to 120 s).
#[tauri::command]
pub async fn add_account(
    req: AddAccountRequest,
    db: State<'_, Database>,
) -> Result<AddAccountResponse, String> {
    match req.provider.as_str() {
        "gmail" => add_gmail_account(&req.alias, &db).await,
        "microsoft" => add_microsoft_account(&req.alias, &db).await,
        "imap" => {
            let params = req
                .imap_config
                .ok_or("imap_config required for IMAP accounts")?;
            add_imap_account(&req.alias, params, &db).await
        }
        other => Err(format!("unknown provider: {other}")),
    }
}

#[tauri::command]
pub async fn list_accounts(db: State<'_, Database>) -> Result<Vec<ListedAccount>, String> {
    let accounts = db.list_accounts().map_err(|e| e.to_string())?;
    Ok(accounts
        .into_iter()
        .map(|account| ListedAccount {
            mail_address: mail_address(&db, &account),
            account,
        })
        .collect())
}

#[derive(Debug, Serialize)]
pub struct ListedAccount {
    #[serde(flatten)]
    pub account: Account,
    /// Names the folder of downloaded mail. None when the address is not known.
    pub mail_address: Option<String>,
}

/// The address the user signs in with. The alias of an IMAP account is free text
/// and could name the mailbox of another account, so it is never used for that.
pub fn mail_address(db: &Database, account: &Account) -> Option<String> {
    let address = if account.provider == "imap" {
        let config = db.get_setting(&format!("imap_config_{}", account.id))?;
        serde_json::from_str::<ImapConfig>(&config).ok()?.username
    } else {
        account.alias.clone()
    };
    address.contains('@').then_some(address)
}

/// Remove account, revoke tokens, and delete all local data.
/// Requires `user_approved = true` (set by the UI after confirmation dialog).
#[tauri::command]
pub async fn remove_account(
    account_id: String,
    user_approved: bool,
    db: State<'_, Database>,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<(), String> {
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};

    PolicyEngine::authorize(&AuthContext {
        action: Action::WipeAccount,
        triggered_by_ai: false,
        user_approved,
    })
    .map_err(|e| e.to_string())?;

    let account = db
        .get_account(&account_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("account {account_id} not found"))?;

    // Revoke / delete credentials
    match account.provider.as_str() {
        "gmail" => {
            let _ = crate::providers::gmail::auth::revoke(&account_id).await;
        }
        "microsoft" => {
            let _ = crate::providers::microsoft::auth::revoke(&account_id).await;
        }
        "imap" => {
            let _ = SecretStore::delete(&SecretStore::token_key("imap", &account_id, "password"));
            let _ =
                SecretStore::delete(&SecretStore::token_key("imap", &account_id, "access_token"));
            // Remove stored IMAP config from settings
            let _ = db.set_setting(&format!("imap_config_{account_id}"), "");
        }
        _ => {}
    }

    // Delete account row (CASCADE removes messages + attachments)
    db.delete_account(&account_id).map_err(|e| e.to_string())?;

    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let mut ev = AuditEvent::new("wipe_account", ActorType::User, EventResult::Success);
        ev.account_id = Some(account_id.clone());
        let _ = audit.log(ev);
    }

    Ok(())
}

// ── Internal helpers ──────────────────────────────────────────────────────────

async fn add_gmail_account(_alias: &str, db: &Database) -> Result<AddAccountResponse, String> {
    let client_id = db
        .get_setting("gmail_oauth_client_id")
        .filter(|s| !s.is_empty())
        .ok_or("gmail_oauth_client_id not configured in settings")?;

    let account_id = crate::providers::gmail::auth::login(&client_id, db)
        .await
        .map_err(|e| e.to_string())?;

    let account = db
        .get_account(&account_id)
        .map_err(|e| e.to_string())?
        .ok_or("account not found after Gmail login")?;

    Ok(AddAccountResponse {
        account_id,
        provider: "gmail".into(),
        alias: account.alias,
    })
}

async fn add_microsoft_account(_alias: &str, db: &Database) -> Result<AddAccountResponse, String> {
    let client_id = db
        .get_setting("microsoft_oauth_client_id")
        .filter(|s| !s.is_empty())
        .ok_or("microsoft_oauth_client_id not configured in settings")?;

    let account_id = crate::providers::microsoft::auth::login(&client_id, db)
        .await
        .map_err(|e| e.to_string())?;

    let account = db
        .get_account(&account_id)
        .map_err(|e| e.to_string())?
        .ok_or("account not found after Microsoft login")?;

    Ok(AddAccountResponse {
        account_id,
        provider: "microsoft".into(),
        alias: account.alias,
    })
}

async fn add_imap_account(
    alias: &str,
    params: ImapSetupParams,
    db: &Database,
) -> Result<AddAccountResponse, String> {
    let auth_method = match params.auth_method.as_str() {
        "app_password" => ImapAuthMethod::AppPassword,
        "oauth_bearer" => ImapAuthMethod::OAuthBearer,
        other => return Err(format!("unknown IMAP auth_method: {other}")),
    };

    let config = ImapConfig {
        imap_host: params.imap_host,
        imap_port: params.imap_port,
        smtp_host: params.smtp_host,
        smtp_port: params.smtp_port,
        username: params.username.clone(),
        auth_method: auth_method.clone(),
    };

    // Allocate account_id early so we can key keychain entries
    let account_id = uuid::Uuid::new_v4().to_string();

    // Store password in keychain BEFORE test (test_connection reads it from keychain)
    if let ImapAuthMethod::AppPassword = &auth_method {
        let password = params
            .app_password
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or("app_password required for AppPassword auth method")?;
        crate::providers::imap::client::store_password(&account_id, password)
            .map_err(|e| e.to_string())?;
    }

    // Test connectivity + authentication
    crate::providers::imap::client::test_connection(&config, &account_id)
        .await
        .map_err(|e| {
            // Clean up stored password if test fails
            let _ = SecretStore::delete(&SecretStore::token_key("imap", &account_id, "password"));
            e.to_string()
        })?;

    // Persist IMAP config (no secrets) in settings table
    let config_json =
        serde_json::to_string(&config).map_err(|e| format!("serialize IMAP config: {e}"))?;
    db.set_setting(&format!("imap_config_{account_id}"), &config_json)
        .map_err(|e| e.to_string())?;

    // Insert account row using a pre-generated ID
    insert_account_with_id(
        db,
        &account_id,
        &crate::storage::accounts::NewAccount {
            provider: "imap".into(),
            alias: alias.to_owned(),
            credential_ref: SecretStore::token_key("imap", &account_id, "password"),
        },
    )
    .map_err(|e| e.to_string())?;

    Ok(AddAccountResponse {
        account_id,
        provider: "imap".into(),
        alias: alias.to_owned(),
    })
}

/// Insert an account row with a caller-supplied UUID.
/// Needed for IMAP so keychain entries can be keyed before the DB row is created.
fn insert_account_with_id(
    db: &Database,
    id: &str,
    req: &crate::storage::accounts::NewAccount,
) -> AppResult<()> {
    db.lock().execute(
        "INSERT INTO accounts(id, provider, alias, credential_ref) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![id, req.provider, req.alias, req.credential_ref],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::accounts::NewAccount;

    #[test]
    fn an_imap_alias_never_stands_for_the_mail_address() {
        let db = Database::open_in_memory();
        let add = |provider: &str, alias: &str| {
            let new = NewAccount {
                provider: provider.into(),
                alias: alias.into(),
                credential_ref: "ref".into(),
            };
            db.insert_account(&new).unwrap()
        };
        let gmail = add("gmail", "a@example.com");
        assert_eq!(mail_address(&db, &gmail).unwrap(), "a@example.com");

        let imap = add("imap", "a@example.com");
        assert_eq!(mail_address(&db, &imap), None);
        for (username, expected) in [("b@example.com", Some("b@example.com")), ("bob", None)] {
            let config = ImapConfig {
                imap_host: "h".into(),
                imap_port: 993,
                smtp_host: "h".into(),
                smtp_port: 465,
                username: username.into(),
                auth_method: ImapAuthMethod::AppPassword,
            };
            let json = serde_json::to_string(&config).unwrap();
            db.set_setting(&format!("imap_config_{}", imap.id), &json)
                .unwrap();
            assert_eq!(mail_address(&db, &imap).as_deref(), expected);
        }
    }
}
