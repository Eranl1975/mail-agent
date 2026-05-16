/// Shared OAuth2 PKCE desktop flow helper.
///
/// Works for Gmail (Google OAuth2) and Microsoft (MSAL) — both use the same
/// authorization_code + PKCE flow with a loopback redirect.
///
/// Security properties:
/// - code_verifier is generated locally from OS CSPRNG; never transmitted
/// - code_challenge (SHA-256 of verifier) is what goes in the auth URL
/// - Loopback listener is bound on a random port and closed after one request
/// - Browser is opened via the OS (open crate) — no embedded webview
/// - Timeout: 120 seconds; flow is abandoned if user doesn't complete in time
use base64::{
    engine::general_purpose::{URL_SAFE_NO_PAD as B64URL},
    Engine as _,
};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{timeout, Duration},
};
use tracing::{debug, info, warn};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

// ── Public types ──────────────────────────────────────────────────────────────

pub struct OAuthConfig {
    /// Provider identifier for error messages ("gmail" | "microsoft")
    pub provider: &'static str,
    /// Authorization endpoint URL
    pub auth_url: &'static str,
    /// Token exchange endpoint URL
    pub token_url: &'static str,
    /// OAuth2 client_id (NOT a secret for public/desktop apps)
    pub client_id: String,
    /// Space-separated scopes
    pub scopes: &'static [&'static str],
}

pub struct TokenPair {
    pub access_token: Zeroizing<String>,
    pub refresh_token: Option<Zeroizing<String>>,
    /// Seconds until access_token expires (provider hint, not guaranteed)
    pub expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    #[allow(dead_code)]
    token_type: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

// ── PKCE flow ─────────────────────────────────────────────────────────────────

/// Run the full Authorization Code + PKCE flow for a desktop application.
/// Opens the system browser and waits for the loopback callback.
pub async fn run_pkce_flow(config: &OAuthConfig, http: &reqwest::Client) -> AppResult<TokenPair> {
    // 1. Generate code_verifier (64 random bytes → base64url, no padding)
    let mut verifier_bytes = [0u8; 64];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    let code_verifier = Zeroizing::new(B64URL.encode(verifier_bytes));

    // 2. code_challenge = SHA-256(verifier) → base64url, no padding
    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let code_challenge = B64URL.encode(hasher.finalize());

    // 3. Bind loopback listener on a random OS-assigned port
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| AppError::OAuth(format!("loopback bind: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| AppError::OAuth(format!("local_addr: {e}")))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    // 4. Build the authorization URL
    let scope_str = config.scopes.join(" ");
    let auth_url = format!(
        "{auth}?client_id={client_id}&redirect_uri={redirect}&response_type=code\
         &code_challenge={challenge}&code_challenge_method=S256\
         &scope={scope}&access_type=offline&prompt=consent",
        auth = config.auth_url,
        client_id = urlencoding::encode(&config.client_id),
        redirect = urlencoding::encode(&redirect_uri),
        challenge = urlencoding::encode(&code_challenge),
        scope = urlencoding::encode(&scope_str),
    );

    // 5. Open system browser
    info!(provider = config.provider, "opening browser for OAuth PKCE");
    open::that(&auth_url).map_err(|e| AppError::OAuth(format!("browser open: {e}")))?;

    // 6. Wait for callback (120 second timeout)
    let code = timeout(Duration::from_secs(120), accept_callback(listener))
        .await
        .map_err(|_| AppError::OAuth("auth flow timed out after 120s".into()))??;

    debug!(provider = config.provider, "received authorization code");

    // 7. Exchange code for tokens
    let resp = http
        .post(config.token_url)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", &config.client_id),
            ("redirect_uri", &redirect_uri),
            ("code", &code),
            ("code_verifier", code_verifier.as_str()),
        ])
        .send()
        .await?
        .json::<TokenResponse>()
        .await
        .map_err(|e| AppError::OAuth(format!("token response parse: {e}")))?;

    if let Some(err) = resp.error {
        return Err(AppError::OAuth(format!(
            "{err}: {}",
            resp.error_description.unwrap_or_default()
        )));
    }

    Ok(TokenPair {
        access_token: Zeroizing::new(resp.access_token),
        refresh_token: resp.refresh_token.map(Zeroizing::new),
        expires_in: resp.expires_in,
    })
}

/// Exchange a refresh token for a new access token.
pub async fn refresh_access_token(
    token_url: &str,
    client_id: &str,
    refresh_token: &str,
    http: &reqwest::Client,
) -> AppResult<TokenPair> {
    let resp = http
        .post(token_url)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await?
        .json::<TokenResponse>()
        .await
        .map_err(|e| AppError::OAuth(format!("refresh response parse: {e}")))?;

    if let Some(err) = resp.error {
        return Err(AppError::OAuth(format!(
            "refresh failed — {err}: {}",
            resp.error_description.unwrap_or_default()
        )));
    }

    Ok(TokenPair {
        access_token: Zeroizing::new(resp.access_token),
        // Google rotates refresh tokens sometimes; update if a new one is provided
        refresh_token: resp.refresh_token.map(Zeroizing::new),
        expires_in: resp.expires_in,
    })
}

// ── Internal helpers ──────────────────────────────────────────────────────────

/// Accept exactly one HTTP connection on `listener`, parse the authorization code,
/// and send a human-readable completion response.
async fn accept_callback(listener: TcpListener) -> AppResult<String> {
    let (mut stream, peer) = listener
        .accept()
        .await
        .map_err(|e| AppError::OAuth(format!("callback accept: {e}")))?;
    debug!("OAuth callback from {peer}");

    // Read the HTTP request (we only need the first line)
    let mut buf = [0u8; 4096];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| AppError::OAuth(format!("callback read: {e}")))?;
    let request = String::from_utf8_lossy(&buf[..n]);

    // Parse: "GET /callback?code=...&scope=... HTTP/1.1"
    let code = parse_code_from_request(&request).ok_or_else(|| {
        AppError::OAuth("no authorization code in callback request".into())
    })?;

    // Send a friendly completion page
    let body = r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>Mail Agent</title></head>
<body style="font-family:system-ui;text-align:center;padding:3rem">
<h2>Authorization complete</h2>
<p>You can close this tab and return to Mail Agent.</p>
</body></html>"#;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;

    Ok(code)
}

fn parse_code_from_request(request: &str) -> Option<String> {
    // First line: "GET /callback?code=ABC&state=... HTTP/1.1"
    let first_line = request.lines().next()?;
    let path = first_line.split_whitespace().nth(1)?; // "/callback?code=..."
    let query = path.split_once('?')?.1;
    for param in query.split('&') {
        if let Some(value) = param.strip_prefix("code=") {
            if !value.is_empty() {
                // URL-decode the code (it may contain %2B etc.)
                return Some(urlencoding::decode(value).unwrap_or_default().into_owned());
            }
        }
    }
    None
}
