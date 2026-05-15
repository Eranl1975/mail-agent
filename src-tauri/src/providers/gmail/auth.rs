/// Gmail OAuth2 PKCE desktop flow.
///
/// Flow:
///   1. Generate code_verifier + code_challenge (S256).
///   2. Bind a loopback HTTP listener on a random port (127.0.0.1:0).
///   3. Open system browser via tauri-plugin-shell / open crate.
///   4. Wait for the authorization code on the loopback callback.
///   5. Exchange code for access_token + refresh_token.
///   6. Store tokens in OS keychain via SecretStore.
///
/// Scopes requested (minimal):
///   - https://www.googleapis.com/auth/gmail.readonly   (P0: read + sync)
///   - https://www.googleapis.com/auth/gmail.modify     (P0: classify/label)
///   - https://www.googleapis.com/auth/gmail.send       (P0: send reply)
use crate::error::{AppError, AppResult};
use crate::secrets::SecretStore;

const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/gmail.readonly",
    "https://www.googleapis.com/auth/gmail.modify",
    "https://www.googleapis.com/auth/gmail.send",
    "openid",
    "email",
];

/// Initiate the PKCE login flow and return the account_id stored for this user.
pub async fn login(account_alias: &str) -> AppResult<String> {
    // TODO(P0): Implement PKCE flow
    // 1. Read client_id from settings (never hardcode or store client_secret for public app)
    // 2. Generate PKCE code_verifier / code_challenge
    // 3. Bind loopback listener
    // 4. Open browser: accounts.google.com/o/oauth2/v2/auth?...
    // 5. Receive callback, extract code
    // 6. POST to https://oauth2.googleapis.com/token
    // 7. Store access_token + refresh_token via SecretStore::set(token_key)
    // 8. Return account_id
    let _ = (account_alias, SCOPES, SecretStore::token_key);
    Err(AppError::OAuth("Gmail PKCE flow not yet implemented".into()))
}

/// Refresh an expired access token using the stored refresh token.
pub async fn refresh_token(account_id: &str) -> AppResult<()> {
    // TODO(P0): Implement token refresh
    // 1. Get refresh_token from SecretStore
    // 2. POST to https://oauth2.googleapis.com/token with grant_type=refresh_token
    // 3. Store new access_token (refresh_token may rotate; store new one too)
    let _ = account_id;
    Err(AppError::OAuth("token refresh not yet implemented".into()))
}

/// Revoke all tokens for this account.
pub async fn revoke(account_id: &str) -> AppResult<()> {
    // TODO(P0):
    // 1. GET https://oauth2.googleapis.com/revoke?token=<refresh_token>
    // 2. Delete tokens from SecretStore
    let _ = account_id;
    Err(AppError::OAuth("token revoke not yet implemented".into()))
}
