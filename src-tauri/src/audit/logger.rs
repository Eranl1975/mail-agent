/// Append-only JSONL audit logger.
/// Each event is HMAC-SHA256 signed with a key held in the OS secret store.
/// No raw secrets, no full message bodies in logs.
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{fs::OpenOptions, io::Write, path::PathBuf};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

type HmacSha256 = Hmac<Sha256>;

// ── Event schema ──────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    User,
    System,
    Provider,
    Ai,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventResult {
    Success,
    Failure,
    Denied,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AuditEvent {
    pub event_id: String,
    pub timestamp_utc: String,
    pub actor_type: ActorType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_ref: Option<String>,
    pub action: String,
    pub result: EventResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    pub policy_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_of_artifact: Option<String>,
    pub correlation_id: String,
    /// HMAC-SHA256 of the JSON body (added after signing, verified on read)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

impl AuditEvent {
    pub fn new(action: impl Into<String>, actor_type: ActorType, result: EventResult) -> Self {
        AuditEvent {
            event_id: Uuid::new_v4().to_string(),
            timestamp_utc: Utc::now().to_rfc3339(),
            actor_type,
            actor_id: None,
            account_id: None,
            provider: None,
            message_ref: None,
            action: action.into(),
            result,
            reason_code: None,
            policy_version: "1.0".into(),
            consent_ref: None,
            hash_of_artifact: None,
            correlation_id: Uuid::new_v4().to_string(),
            signature: None,
        }
    }
}

// ── Logger ────────────────────────────────────────────────────────────────────

pub struct AuditLogger {
    path: PathBuf,
    hmac_key: Vec<u8>,
}

impl AuditLogger {
    pub fn new(path: PathBuf, hmac_key: &[u8]) -> Self {
        AuditLogger {
            path,
            hmac_key: hmac_key.to_vec(),
        }
    }

    /// Append a signed event to the JSONL file.
    pub fn log(&self, mut event: AuditEvent) -> AppResult<()> {
        // Serialize without signature first → sign → re-serialize with signature
        event.signature = None;
        let body =
            serde_json::to_string(&event).map_err(|e| AppError::AuditLog(e.to_string()))?;

        let mut mac = HmacSha256::new_from_slice(&self.hmac_key)
            .map_err(|e| AppError::AuditLog(format!("hmac init: {e}")))?;
        mac.update(body.as_bytes());
        let sig = hex::encode(mac.finalize().into_bytes());
        event.signature = Some(sig);

        let line =
            serde_json::to_string(&event).map_err(|e| AppError::AuditLog(e.to_string()))?;

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| AppError::AuditLog(format!("open: {e}")))?;

        writeln!(file, "{line}").map_err(|e| AppError::AuditLog(format!("write: {e}")))?;
        Ok(())
    }
}
