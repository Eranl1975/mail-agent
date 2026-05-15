/// Gmail API REST client implementing the MailProvider trait.
use async_trait::async_trait;

use crate::error::{AppError, AppResult};
use crate::providers::traits::{
    AttachmentRef, MailProvider, MessageEnvelope, OutboundAttachment, RawMessage, SendRequest,
    SyncDelta,
};

const API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

pub struct GmailProvider {
    http: reqwest::Client,
}

impl GmailProvider {
    pub fn new() -> Self {
        // TLS: rustls only, no native TLS
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .build()
            .expect("failed to build reqwest client");
        GmailProvider { http }
    }

    /// Get a valid access token for `account_id`, refreshing if necessary.
    async fn access_token(&self, account_id: &str) -> AppResult<String> {
        use crate::secrets::SecretStore;
        let key = SecretStore::token_key("gmail", account_id, "access_token");
        SecretStore::get(&key)?
            .map(|z| z.as_str().to_owned())
            .ok_or_else(|| AppError::OAuth(format!("no access token for account {account_id}")))
    }
}

#[async_trait]
impl MailProvider for GmailProvider {
    fn provider_id(&self) -> &'static str {
        "gmail"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        // TODO(P0): Implement Gmail history API incremental sync
        // - cursor = historyId from previous sync
        // - Use GET /history?startHistoryId=... to get changes
        // - Fall back to full messages.list on first sync (cursor = None)
        let _ = (account_id, cursor, API_BASE, &self.http);
        Err(AppError::Provider {
            provider: "gmail".into(),
            message: "sync_delta not yet implemented".into(),
        })
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        // TODO(P0): GET /messages/{id}?format=raw
        // Decode base64url raw field to get .eml bytes
        let _ = (account_id, provider_msg_id);
        Err(AppError::Provider {
            provider: "gmail".into(),
            message: "fetch_raw_message not yet implemented".into(),
        })
    }

    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str,
    ) -> AppResult<Vec<u8>> {
        // TODO(P0): GET /messages/{id}/attachments/{attachmentId}
        let _ = (account_id, provider_msg_id, attachment_id);
        Err(AppError::Provider {
            provider: "gmail".into(),
            message: "fetch_attachment not yet implemented".into(),
        })
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        // TODO(P0): Build RFC 5322 MIME message, base64url encode, POST /messages/send
        // REQUIRES policy check (SendEmail) and audit log before this is called.
        let _ = (account_id, req);
        Err(AppError::Provider {
            provider: "gmail".into(),
            message: "send_message not yet implemented".into(),
        })
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        // TODO(P0): POST /messages/{id}/modify with addLabelIds/removeLabelIds
        let _ = (account_id, provider_msg_id, target_folder);
        Err(AppError::Provider {
            provider: "gmail".into(),
            message: "move_message not yet implemented".into(),
        })
    }

    async fn oauth_login(&self, account_alias: &str) -> AppResult<String> {
        super::auth::login(account_alias).await
    }

    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()> {
        super::auth::revoke(account_id).await
    }
}
