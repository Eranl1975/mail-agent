/// Unified MailProvider trait.
/// All provider-specific implementations must satisfy this interface.
/// The core interacts only with this abstraction — never with provider internals.
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;

// ── Shared DTOs ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawMessage {
    /// Provider-native message ID
    pub provider_msg_id: String,
    /// Conversation / thread ID
    pub conversation_id: Option<String>,
    /// Server-side folder / label
    pub folder: String,
    /// Full raw MIME bytes (.eml)
    pub raw_mime: Vec<u8>,
    /// Date received (RFC 3339)
    pub date_received: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageEnvelope {
    pub provider_msg_id: String,
    pub conversation_id: Option<String>,
    pub folder: String,
    pub from_addr: String,
    pub to_addrs: Vec<String>,
    pub cc_addrs: Vec<String>,
    pub subject: String,
    pub date_sent: Option<String>,
    pub date_received: String,
    pub has_attachments: bool,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub attachment_id: String, // provider-side ID
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendRequest {
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body_text: String,
    pub body_html: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub attachments: Vec<OutboundAttachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundAttachment {
    pub filename: String,
    pub mime_type: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDelta {
    /// New / changed message envelopes
    pub added: Vec<MessageEnvelope>,
    /// Provider-side IDs of removed messages
    pub removed: Vec<String>,
    /// Provider-side IDs of messages that still exist but are not in the inbox
    /// any more. Messages that this app moved to another folder are kept.
    pub left_inbox: Vec<String>,
    /// `added` is the whole inbox: local inbox messages missing from it are gone
    pub full: bool,
    /// Opaque cursor for next delta query
    pub next_cursor: Option<String>,
}

// ── Trait ─────────────────────────────────────────────────────────────────────

#[async_trait]
pub trait MailProvider: Send + Sync {
    /// Provider identifier (e.g. "gmail", "microsoft", "imap")
    fn provider_id(&self) -> &'static str;

    /// Fetch a delta of changes since `cursor` (None = full sync from start).
    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta>;

    /// Download the full raw MIME for a single message.
    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage>;

    /// Download a specific attachment by provider-side ID.
    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str,
    ) -> AppResult<Vec<u8>>;

    /// Send a message. Returns the provider-assigned message ID.
    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String>;

    /// Move a message to a different folder/label.
    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()>;

    /// Initiate OAuth2 PKCE login flow; opens system browser.
    /// Returns when the callback has been received and tokens stored.
    async fn oauth_login(&self, account_alias: &str) -> AppResult<String>; // returns account_id

    /// Revoke all tokens for the account and remove from secret store.
    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()>;
}
