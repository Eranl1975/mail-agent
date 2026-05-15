/// Microsoft MSAL PKCE desktop flow.
///
/// Flow:
///   1. Public client app registration (no client_secret needed for public apps).
///   2. Authorization code flow with PKCE (S256).
///   3. Loopback redirect URI: http://localhost:{port}/callback
///   4. Open system browser to login.microsoftonline.com/common/oauth2/v2.0/authorize
///   5. Receive code, exchange for tokens.
///   6. Store access_token + refresh_token in OS keychain.
///
/// Delegated permissions (MVP):
///   - Mail.Read
///   - Mail.ReadWrite
///   - Mail.Send
///   - offline_access  (for refresh token)
///   - openid email profile

use crate::error::{AppError, AppResult};

const AUTHORITY: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";

const SCOPES: &[&str] = &[
    "Mail.Read",
    "Mail.ReadWrite",
    "Mail.Send",
    "offline_access",
    "openid",
    "email",
    "profile",
];

pub async fn login(account_alias: &str) -> AppResult<String> {
    // TODO(P0): PKCE flow via MSAL-compatible endpoints
    let _ = (account_alias, AUTHORITY, SCOPES);
    Err(AppError::OAuth(
        "Microsoft PKCE flow not yet implemented".into(),
    ))
}

pub async fn refresh_token(account_id: &str) -> AppResult<()> {
    let _ = account_id;
    Err(AppError::OAuth("token refresh not yet implemented".into()))
}

pub async fn revoke(account_id: &str) -> AppResult<()> {
    // Microsoft doesn't have a direct revoke endpoint like Google.
    // Tokens expire; user can revoke via account.microsoft.com.
    // We delete from local keychain regardless.
    use crate::secrets::SecretStore;
    SecretStore::delete(&SecretStore::token_key("microsoft", account_id, "access_token"))?;
    SecretStore::delete(&SecretStore::token_key(
        "microsoft",
        account_id,
        "refresh_token",
    ))?;
    Ok(())
}
