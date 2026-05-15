/// Microsoft Graph API client implementing MailProvider.
use async_trait::async_trait;

use crate::error::{AppError, AppResult};
use crate::providers::traits::{MailProvider, RawMessage, SendRequest, SyncDelta};

const GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0/me";

pub struct MicrosoftProvider {
    http: reqwest::Client,
}

impl MicrosoftProvider {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .build()
            .expect("failed to build reqwest client");
        MicrosoftProvider { http }
    }
}

#[async_trait]
impl MailProvider for MicrosoftProvider {
    fn provider_id(&self) -> &'static str {
        "microsoft"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        // TODO(P0): Use Graph delta query: GET /mailFolders/inbox/messages/delta?$deltatoken=...
        let _ = (account_id, cursor, GRAPH_BASE, &self.http);
        Err(AppError::Provider {
            provider: "microsoft".into(),
            message: "sync_delta not yet implemented".into(),
        })
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        // TODO(P0): GET /messages/{id}/$value (returns raw MIME stream)
        let _ = (account_id, provider_msg_id);
        Err(AppError::Provider {
            provider: "microsoft".into(),
            message: "fetch_raw_message not yet implemented".into(),
        })
    }

    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str,
    ) -> AppResult<Vec<u8>> {
        // TODO(P0): GET /messages/{id}/attachments/{id}/$value
        let _ = (account_id, provider_msg_id, attachment_id);
        Err(AppError::Provider {
            provider: "microsoft".into(),
            message: "fetch_attachment not yet implemented".into(),
        })
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        // TODO(P0): POST /sendMail with JSON body (can upgrade to MIME for S/MIME later)
        let _ = (account_id, req);
        Err(AppError::Provider {
            provider: "microsoft".into(),
            message: "send_message not yet implemented".into(),
        })
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        // TODO(P0): POST /messages/{id}/move with destinationId
        let _ = (account_id, provider_msg_id, target_folder);
        Err(AppError::Provider {
            provider: "microsoft".into(),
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
