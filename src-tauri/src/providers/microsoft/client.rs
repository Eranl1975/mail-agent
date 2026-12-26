/// Microsoft Graph API client implementing MailProvider.
/// Uses delta queries for incremental sync.
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::error::{AppError, AppResult};
use crate::providers::microsoft::auth;
use crate::providers::traits::{MailProvider, MessageEnvelope, RawMessage, SendRequest, SyncDelta};

const GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0/me";

pub struct MicrosoftProvider {
    http: reqwest::Client,
    client_id: String,
}

impl MicrosoftProvider {
    pub fn new(client_id: String) -> Self {
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .build()
            .expect("reqwest client");
        MicrosoftProvider { http, client_id }
    }

    async fn get(
        &self,
        account_id: &str,
        url: &str,
        params: &[(&str, &str)],
    ) -> AppResult<serde_json::Value> {
        self.authed_request(account_id, || self.http.get(url).query(params))
            .await
    }

    async fn post<B: Serialize>(
        &self,
        account_id: &str,
        url: &str,
        body: &B,
    ) -> AppResult<serde_json::Value> {
        self.authed_request(account_id, || self.http.post(url).json(body))
            .await
    }

    async fn get_raw(&self, account_id: &str, url: &str) -> AppResult<Vec<u8>> {
        let token = auth::get_access_token(account_id)?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(token.as_str())
            .send()
            .await?;
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            warn!(account_id, "Microsoft 401 on raw fetch — refreshing");
            auth::refresh_token(account_id, &self.client_id).await?;
            let new_token = auth::get_access_token(account_id)?;
            return Ok(self
                .http
                .get(url)
                .bearer_auth(new_token.as_str())
                .send()
                .await?
                .bytes()
                .await?
                .to_vec());
        }
        Ok(resp.bytes().await?.to_vec())
    }

    async fn authed_request<F>(&self, account_id: &str, make_req: F) -> AppResult<serde_json::Value>
    where
        F: Fn() -> reqwest::RequestBuilder,
    {
        let token = auth::get_access_token(account_id)?;
        let resp = make_req().bearer_auth(token.as_str()).send().await?;
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            warn!(account_id, "Microsoft 401 — refreshing token");
            auth::refresh_token(account_id, &self.client_id).await?;
            let new_token = auth::get_access_token(account_id)?;
            return make_req()
                .bearer_auth(new_token.as_str())
                .send()
                .await?
                .json::<serde_json::Value>()
                .await
                .map_err(|e| AppError::Provider {
                    provider: "microsoft".into(),
                    message: e.to_string(),
                });
        }
        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| AppError::Provider {
                provider: "microsoft".into(),
                message: e.to_string(),
            })
    }
}

// ── Graph response types ───────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct DeltaResponse {
    value: Vec<GraphMessage>,
    #[serde(rename = "@odata.deltaLink")]
    delta_link: Option<String>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GraphMessage {
    id: String,
    subject: Option<String>,
    #[serde(rename = "receivedDateTime")]
    received_date_time: Option<String>,
    #[serde(rename = "sentDateTime")]
    sent_date_time: Option<String>,
    from: Option<GraphEmailAddress>,
    #[serde(rename = "toRecipients")]
    to_recipients: Option<Vec<GraphRecipient>>,
    #[serde(rename = "ccRecipients")]
    cc_recipients: Option<Vec<GraphRecipient>>,
    #[serde(rename = "hasAttachments")]
    has_attachments: Option<bool>,
    #[serde(rename = "@removed")]
    removed: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct GraphEmailAddress {
    #[serde(rename = "emailAddress")]
    email_address: Option<GraphAddress>,
}

#[derive(Debug, Deserialize)]
struct GraphRecipient {
    #[serde(rename = "emailAddress")]
    email_address: Option<GraphAddress>,
}

#[derive(Debug, Deserialize)]
struct GraphAddress {
    address: Option<String>,
}

// ── MailProvider impl ──────────────────────────────────────────────────────────

#[async_trait]
impl MailProvider for MicrosoftProvider {
    fn provider_id(&self) -> &'static str {
        "microsoft"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        let select = "$select=id,subject,receivedDateTime,sentDateTime,from,toRecipients,ccRecipients,hasAttachments";

        // cursor is the full deltaLink URL or None for initial sync
        let url = match cursor {
            None => format!("{GRAPH_BASE}/mailFolders/inbox/messages/delta?{select}"),
            Some(delta_link) => delta_link.to_owned(),
        };

        // Paginate until we get a deltaLink (may span multiple pages)
        let mut added: Vec<MessageEnvelope> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut current_url = url;
        let mut final_delta_link: Option<String> = None;

        loop {
            let data = self.get(account_id, &current_url, &[]).await?;
            let resp: DeltaResponse =
                serde_json::from_value(data).map_err(|e| AppError::Provider {
                    provider: "microsoft".into(),
                    message: format!("delta parse: {e}"),
                })?;

            for msg in resp.value {
                if msg.removed.is_some() {
                    removed.push(msg.id);
                } else {
                    let from = msg
                        .from
                        .and_then(|f| f.email_address)
                        .and_then(|a| a.address)
                        .unwrap_or_default();
                    let to: Vec<String> = msg
                        .to_recipients
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|r| r.email_address?.address)
                        .collect();
                    let cc: Vec<String> = msg
                        .cc_recipients
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|r| r.email_address?.address)
                        .collect();
                    added.push(MessageEnvelope {
                        provider_msg_id: msg.id,
                        conversation_id: None,
                        folder: "inbox".into(),
                        from_addr: from,
                        to_addrs: to,
                        cc_addrs: cc,
                        subject: msg.subject.unwrap_or_default(),
                        date_sent: msg.sent_date_time,
                        date_received: msg.received_date_time.unwrap_or_default(),
                        has_attachments: msg.has_attachments.unwrap_or(false),
                        size_bytes: None,
                    });
                }
            }

            if let Some(dl) = resp.delta_link {
                final_delta_link = Some(dl);
                break;
            } else if let Some(nl) = resp.next_link {
                current_url = nl;
            } else {
                break;
            }
        }

        Ok(SyncDelta {
            added,
            removed,
            left_inbox: Vec::new(),
            full: false,
            next_cursor: final_delta_link,
        })
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        // GET /me/messages/{id}/$value returns raw MIME stream
        let url = format!("{GRAPH_BASE}/messages/{provider_msg_id}/$value");
        let raw_mime = self.get_raw(account_id, &url).await?;

        // Also get metadata for folder + dates
        let meta_url = format!(
            "{GRAPH_BASE}/messages/{provider_msg_id}?$select=id,receivedDateTime,parentFolderId"
        );
        let meta = self.get(account_id, &meta_url, &[]).await?;
        let date_received = meta["receivedDateTime"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let folder = meta["parentFolderId"]
            .as_str()
            .unwrap_or("inbox")
            .to_owned();

        Ok(RawMessage {
            provider_msg_id: provider_msg_id.to_owned(),
            conversation_id: None,
            folder,
            raw_mime,
            date_received,
        })
    }

    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str,
    ) -> AppResult<Vec<u8>> {
        let url =
            format!("{GRAPH_BASE}/messages/{provider_msg_id}/attachments/{attachment_id}/$value");
        self.get_raw(account_id, &url).await
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        #[derive(Serialize)]
        struct SendMailRequest {
            message: GraphSendMessage,
            #[serde(rename = "saveToSentItems")]
            save_to_sent_items: bool,
        }

        #[derive(Serialize)]
        struct GraphSendMessage {
            subject: String,
            body: GraphBody,
            #[serde(rename = "toRecipients")]
            to_recipients: Vec<GraphSendRecipient>,
        }

        #[derive(Serialize)]
        struct GraphBody {
            #[serde(rename = "contentType")]
            content_type: &'static str,
            content: String,
        }

        #[derive(Serialize)]
        struct GraphSendRecipient {
            #[serde(rename = "emailAddress")]
            email_address: GraphSendAddress,
        }

        #[derive(Serialize)]
        struct GraphSendAddress {
            address: String,
        }

        let body = SendMailRequest {
            save_to_sent_items: true,
            message: GraphSendMessage {
                subject: req.subject.clone(),
                body: GraphBody {
                    content_type: "Text",
                    content: req.body_text.clone(),
                },
                to_recipients: req
                    .to
                    .iter()
                    .map(|addr| GraphSendRecipient {
                        email_address: GraphSendAddress {
                            address: addr.clone(),
                        },
                    })
                    .collect(),
            },
        };

        let url = format!("{GRAPH_BASE}/sendMail");
        self.post(account_id, &url, &body).await?;
        // Graph sendMail returns 202 No Content; generate a local ID
        Ok(uuid::Uuid::new_v4().to_string())
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        #[derive(Serialize)]
        struct MoveRequest {
            #[serde(rename = "destinationId")]
            destination_id: String,
        }
        let url = format!("{GRAPH_BASE}/messages/{provider_msg_id}/move");
        self.post(
            account_id,
            &url,
            &MoveRequest {
                destination_id: target_folder.to_owned(),
            },
        )
        .await?;
        Ok(())
    }

    async fn oauth_login(&self, _account_alias: &str) -> AppResult<String> {
        Err(AppError::OAuth("call auth::login() directly".into()))
    }

    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()> {
        auth::revoke(account_id).await
    }
}
