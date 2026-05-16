/// Gmail OAuth2 PKCE desktop flow — full implementation.
///
/// Scopes (minimal):
///   gmail.readonly   — read + sync
///   gmail.modify     — classify/label/move
///   gmail.send       — send replies
///   openid + email   — fetch authenticated user email for account alias
use serde::Deserialize;
use tracing::info;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::oauth::{refresh_access_token, run_pkce_flow, OAuthConfig};
use crate::secrets::SecretStore;
use crate::storage::{accounts::NewAccount, db::Database};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";

const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/gmail.readonly",
    "https://www.googleapis.com/auth/gmail.modify",
    "https://www.googleapis.com/auth/gmail.send",
    "openid",
    "email",
];

#[derive(Debug, Deserialize)]
struct UserInfo {
    email: Option<String>,
    sub: Option<String>,
}

fn make_http() -> reqwest::Client {
    reqwest::Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .build()
        .expect("reqwest client build")
}

/// Initiate PKCE login. Opens system browser, waits for callback.
/// Stores tokens in OS keychain, inserts account row in DB.
/// Returns the new `account_id`.
pub async fn login(client_id: &str, db: &Database) -> AppResult<String> {
    let http = make_http();

    let config = OAuthConfig {
        provider: "gmail",
        auth_url: AUTH_URL,
        token_url: TOKEN_URL,
        client_id: client_id.to_owned(),
        scopes: SCOPES,
    };

    let tokens = run_pkce_flow(&config, &http).await?;

    // Fetch authenticated user's email
    let userinfo = http
        .get(USERINFO_URL)
        .bearer_auth(tokens.access_token.as_str())
        .send()
        .await?
        .json::<UserInfo>()
        .await
        .map_err(|e| AppError::Provider {
            provider: "gmail".into(),
            message: format!("userinfo: {e}"),
        })?;

    let email = userinfo
        .email
        .unwrap_or_else(|| userinfo.sub.unwrap_or_else(|| Uuid::new_v4().to_string()));

    let account_id = Uuid::new_v4().to_string();

    // Store tokens in OS keychain — never in DB or disk
    SecretStore::set(
        &SecretStore::token_key("gmail", &account_id, "access_token"),
        tokens.access_token.as_str(),
    )?;
    if let Some(rt) = &tokens.refresh_token {
        SecretStore::set(
            &SecretStore::token_key("gmail", &account_id, "refresh_token"),
            rt.as_str(),
        )?;
    }

    db.insert_account(&NewAccount {
        provider: "gmail".into(),
        alias: email.clone(),
        credential_ref: account_id.clone(),
    })?;

    info!(account_id, email, "Gmail account added");
    Ok(account_id)
}

/// Refresh the access token using the stored refresh token.
pub async fn refresh_token(account_id: &str, client_id: &str) -> AppResult<()> {
    let http = make_http();
    let rt_key = SecretStore::token_key("gmail", account_id, "refresh_token");
    let rt = SecretStore::get(&rt_key)?
        .ok_or_else(|| AppError::OAuth(format!("no refresh token for {account_id}")))?;

    let pair = refresh_access_token(TOKEN_URL, client_id, rt.as_str(), &http).await?;

    SecretStore::set(
        &SecretStore::token_key("gmail", account_id, "access_token"),
        pair.access_token.as_str(),
    )?;
    if let Some(new_rt) = pair.refresh_token {
        SecretStore::set(&rt_key, new_rt.as_str())?;
    }
    info!(account_id, "Gmail token refreshed");
    Ok(())
}

/// Revoke all tokens and remove from keychain.
pub async fn revoke(account_id: &str) -> AppResult<()> {
    let http = make_http();
    let rt_key = SecretStore::token_key("gmail", account_id, "refresh_token");

    if let Ok(Some(rt)) = SecretStore::get(&rt_key) {
        let _ = http
            .get(REVOKE_URL)
            .query(&[("token", rt.as_str())])
            .send()
            .await;
    }

    let _ = SecretStore::delete(&SecretStore::token_key("gmail", account_id, "access_token"));
    let _ = SecretStore::delete(&rt_key);
    info!(account_id, "Gmail tokens removed");
    Ok(())
}

/// Get the stored access token.
pub fn get_access_token(account_id: &str) -> AppResult<Zeroizing<String>> {
    SecretStore::get(&SecretStore::token_key("gmail", account_id, "access_token"))?
        .ok_or_else(|| AppError::OAuth(format!("no access token for {account_id}")))
}
