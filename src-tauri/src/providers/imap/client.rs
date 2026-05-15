/// Generic IMAP4rev1 + SMTP submission provider.
///
/// Security requirements:
///   - TLS 1.2 minimum (1.3 preferred)
///   - OAUTHBEARER if server advertises SASL capability
///   - Credential-based (app-password) only as explicit opt-in with user warning
///   - No cleartext protocols ever
///   - Hostname + cert chain verification always enabled
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::providers::traits::{MailProvider, RawMessage, SendRequest, SyncDelta};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImapConfig {
    pub imap_host: String,
    pub imap_port: u16,     // typically 993 (IMAPS)
    pub smtp_host: String,
    pub smtp_port: u16,     // typically 587 (STARTTLS) or 465 (SMTPS)
    pub username: String,
    pub auth_method: ImapAuthMethod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImapAuthMethod {
    OAuthBearer, // OAUTHBEARER / XOAUTH2 via RFC 7628
    AppPassword, // explicit opt-in only, user must acknowledge security implications
}

pub struct ImapProvider {
    // TODO(P0): hold Arc<ImapConfig> loaded per account_id from DB + secrets
}

impl ImapProvider {
    pub fn new() -> Self {
        ImapProvider {}
    }
}

#[async_trait]
impl MailProvider for ImapProvider {
    fn provider_id(&self) -> &'static str {
        "imap"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        // TODO(P0): IMAP IDLE / polling via IMAP4rev1 SELECT + FETCH
        // cursor = UID of last seen message per folder
        let _ = (account_id, cursor);
        Err(AppError::Provider {
            provider: "imap".into(),
            message: "sync_delta not yet implemented".into(),
        })
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        // TODO(P0): IMAP UID FETCH {uid} BODY.PEEK[]
        let _ = (account_id, provider_msg_id);
        Err(AppError::Provider {
            provider: "imap".into(),
            message: "fetch_raw_message not yet implemented".into(),
        })
    }

    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str,
    ) -> AppResult<Vec<u8>> {
        // TODO(P0): IMAP UID FETCH {uid} BODY.PEEK[{part}]
        let _ = (account_id, provider_msg_id, attachment_id);
        Err(AppError::Provider {
            provider: "imap".into(),
            message: "fetch_attachment not yet implemented".into(),
        })
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        // TODO(P0): Build RFC 5322 MIME, send via SMTP submission (TLS 1.2+)
        let _ = (account_id, req);
        Err(AppError::Provider {
            provider: "imap".into(),
            message: "send_message not yet implemented".into(),
        })
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        // TODO(P0): IMAP UID MOVE or COPY + STORE \Deleted + EXPUNGE
        let _ = (account_id, provider_msg_id, target_folder);
        Err(AppError::Provider {
            provider: "imap".into(),
            message: "move_message not yet implemented".into(),
        })
    }

    async fn oauth_login(&self, account_alias: &str) -> AppResult<String> {
        // IMAP accounts are added via manual config (host, port, user, auth method)
        // There is no browser OAuth flow unless the provider supports OAUTHBEARER.
        let _ = account_alias;
        Err(AppError::OAuth(
            "IMAP accounts require manual configuration, not browser OAuth".into(),
        ))
    }

    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()> {
        use crate::secrets::SecretStore;
        // Delete stored credentials
        let _ = SecretStore::delete(&SecretStore::token_key("imap", account_id, "password"));
        let _ = SecretStore::delete(&SecretStore::token_key("imap", account_id, "access_token"));
        Ok(())
    }
}
