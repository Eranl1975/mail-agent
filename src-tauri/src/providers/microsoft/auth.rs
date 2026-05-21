/// Microsoft MSAL PKCE desktop flow — full implementation.
///
/// Public client (no client_secret) targeting the common tenant endpoint
/// so both personal and work/school accounts are supported.
///
/// Delegated permissions (minimal):
///   Mail.Read, Mail.ReadWrite, Mail.Send, offline_access, openid, email, profile
use serde::Deserialize;
use tracing::info;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::oauth::{refresh_access_token, run_pkce_flow, OAuthConfig};
use crate::secrets::SecretStore;
use crate::storage::{accounts::NewAccount, db::Database};

const AUTH_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const GRAPH_ME_URL: &str = "https://graph.microsoft.com/v1.0/me";

const SCOPES: &[&str] = &[
    "Mail.Read",
    "Mail.ReadWrite",
    "Mail.Send",
    "offline_access",
    "openid",
    "email",
    "profile",
];

#[derive(Debug, Deserialize)]
struct MeResponse {
    mail: Option<String>,
    #[serde(rename = "userPrincipalName")]
    user_principal_name: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

fn make_http() -> reqwest::Client {
    reqwest::Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .build()
        .expect("reqwest client")
}

/// Initiate PKCE login for Microsoft/Outlook.
/// Opens system browser, waits for callback, stores tokens, inserts account.
pub async fn login(client_id: &str, db: &Database) -> AppResult<String> {
    let http = make_http();

    let config = OAuthConfig {
        provider: "microsoft",
        auth_url: AUTH_URL,
        token_url: TOKEN_URL,
        client_id: client_id.to_owned(),
        scopes: SCOPES,
    };

    let tokens = run_pkce_flow(&config, &http).await?;

    // Fetch user identity from Graph
    let me = http
        .get(GRAPH_ME_URL)
        .bearer_auth(tokens.access_token.as_str())
        .send()
        .await?
        .json::<MeResponse>()
        .await
        .map_err(|e| AppError::Provider {
            provider: "microsoft".into(),
            message: format!("graph /me: {e}"),
        })?;

    let email = me.mail.or(me.user_principal_name).unwrap_or_else(|| {
        me.display_name
            .unwrap_or_else(|| Uuid::new_v4().to_string())
    });

    let account_id = Uuid::new_v4().to_string();

    SecretStore::set(
        &SecretStore::token_key("microsoft", &account_id, "access_token"),
        tokens.access_token.as_str(),
    )?;
    if let Some(rt) = &tokens.refresh_token {
        SecretStore::set(
            &SecretStore::token_key("microsoft", &account_id, "refresh_token"),
            rt.as_str(),
        )?;
    }

    db.insert_account(&NewAccount {
        provider: "microsoft".into(),
        alias: email.clone(),
        credential_ref: account_id.clone(),
    })?;

    info!(account_id, email, "Microsoft account added");
    Ok(account_id)
}

/// Refresh the access token.
pub async fn refresh_token(account_id: &str, client_id: &str) -> AppResult<()> {
    let http = make_http();
    let rt_key = SecretStore::token_key("microsoft", account_id, "refresh_token");
    let rt = SecretStore::get(&rt_key)?
        .ok_or_else(|| AppError::OAuth(format!("no refresh token for {account_id}")))?;

    let pair = refresh_access_token(TOKEN_URL, client_id, rt.as_str(), &http).await?;

    SecretStore::set(
        &SecretStore::token_key("microsoft", account_id, "access_token"),
        pair.access_token.as_str(),
    )?;
    if let Some(new_rt) = pair.refresh_token {
        SecretStore::set(&rt_key, new_rt.as_str())?;
    }
    info!(account_id, "Microsoft token refreshed");
    Ok(())
}

/// Remove tokens from keychain.
/// Microsoft has no public token revocation endpoint for installed apps.
pub async fn revoke(account_id: &str) -> AppResult<()> {
    let _ = SecretStore::delete(&SecretStore::token_key(
        "microsoft",
        account_id,
        "access_token",
    ));
    let _ = SecretStore::delete(&SecretStore::token_key(
        "microsoft",
        account_id,
        "refresh_token",
    ));
    info!(account_id, "Microsoft tokens removed from keychain");
    Ok(())
}

/// Get the stored access token.
pub fn get_access_token(account_id: &str) -> AppResult<Zeroizing<String>> {
    SecretStore::get(&SecretStore::token_key(
        "microsoft",
        account_id,
        "access_token",
    ))?
    .ok_or_else(|| AppError::OAuth(format!("no access token for {account_id}")))
}
