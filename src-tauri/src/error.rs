use serde::Serialize;
use thiserror::Error;

/// Top-level application error type.
/// All variants serialize to a string for IPC transport.
#[derive(Debug, Error, Serialize)]
#[serde(tag = "kind", content = "message")]
pub enum AppError {
    // ── Storage ──────────────────────────────────────────────────────────
    #[error("database error: {0}")]
    Database(String),

    #[error("migration failed: {0}")]
    Migration(String),

    // ── Secrets / Crypto ──────────────────────────────────────────────────
    #[error("secret store error: {0}")]
    SecretStore(String),

    #[error("encryption error: {0}")]
    Encryption(String),

    #[error("decryption error: {0}")]
    Decryption(String),

    // ── Provider / Network ────────────────────────────────────────────────
    #[error("provider error ({provider}): {message}")]
    Provider { provider: String, message: String },

    #[error("oauth error: {0}")]
    OAuth(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("TLS error: {0}")]
    Tls(String),

    // ── Policy / Authorization ─────────────────────────────────────────────
    #[error("action denied by policy: {action}")]
    PolicyDenied { action: String },

    #[error("consent required: {scope}")]
    ConsentRequired { scope: String },

    // ── Validation ────────────────────────────────────────────────────────
    #[error("invalid input: {0}")]
    Validation(String),

    #[error("path traversal attempt: {0}")]
    PathTraversal(String),

    #[error("size limit exceeded: {0}")]
    SizeLimit(String),

    // ── Voice / ASR ───────────────────────────────────────────────────────
    #[error("voice recorder error: {0}")]
    VoiceRecorder(String),

    #[error("transcription error: {0}")]
    Transcription(String),

    // ── Audit ─────────────────────────────────────────────────────────────
    #[error("audit log error: {0}")]
    AuditLog(String),

    // ── Catch-all ─────────────────────────────────────────────────────────
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Database(e.to_string())
    }
}

impl From<keyring::Error> for AppError {
    fn from(e: keyring::Error) -> Self {
        AppError::SecretStore(e.to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_timeout() {
            AppError::Network(e.to_string())
        } else {
            AppError::Provider {
                provider: "http".into(),
                message: e.to_string(),
            }
        }
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e.to_string())
    }
}

/// Converts AppError to a String for Tauri IPC (which requires `Serialize` OR `Into<String>`).
impl From<AppError> for String {
    fn from(e: AppError) -> Self {
        e.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
