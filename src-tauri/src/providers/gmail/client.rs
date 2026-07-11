/// Gmail API REST client implementing the MailProvider trait.
/// All requests use rustls (no native TLS).
/// On HTTP 401: refresh token once, then retry the request.
use async_trait::async_trait;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::error::{AppError, AppResult};
use crate::providers::gmail::auth;
use crate::providers::traits::{MailProvider, MessageEnvelope, RawMessage, SendRequest, SyncDelta};

const API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

pub struct GmailProvider {
    http: reqwest::Client,
    /// client_id used for token refresh on 401
    client_id: String,
}

impl GmailProvider {
    pub fn new(client_id: String) -> Self {
        let http = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .build()
            .expect("reqwest client");
        GmailProvider { http, client_id }
    }

    /// Make an authenticated GET request; refresh and retry once on 401.
    async fn get(
        &self,
        account_id: &str,
        path: &str,
        params: &[(&str, &str)],
    ) -> AppResult<serde_json::Value> {
        let url = format!("{API_BASE}{path}");
        self.authed_request(account_id, || self.http.get(&url).query(params))
            .await
    }

    /// Make an authenticated POST request.
    async fn post<B: Serialize>(
        &self,
        account_id: &str,
        path: &str,
        body: &B,
    ) -> AppResult<serde_json::Value> {
        let url = format!("{API_BASE}{path}");
        self.authed_request(account_id, || self.http.post(&url).json(body))
            .await
    }

    async fn authed_request<F>(&self, account_id: &str, make_req: F) -> AppResult<serde_json::Value>
    where
        F: Fn() -> reqwest::RequestBuilder,
    {
        let token = auth::get_access_token(account_id)?;
        let resp = make_req().bearer_auth(token.as_str()).send().await?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            warn!(account_id, "Gmail 401 — refreshing token");
            auth::refresh_token(account_id, &self.client_id).await?;
            let new_token = auth::get_access_token(account_id)?;
            let retry = make_req().bearer_auth(new_token.as_str()).send().await?;
            return retry
                .json::<serde_json::Value>()
                .await
                .map_err(|e| AppError::Provider {
                    provider: "gmail".into(),
                    message: e.to_string(),
                });
        }

        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| AppError::Provider {
                provider: "gmail".into(),
                message: e.to_string(),
            })
    }
}

// ── API response types ────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct MessageListResponse {
    messages: Option<Vec<MessageRef>>,
    #[serde(rename = "nextPageToken")]
    #[allow(dead_code)]
    next_page_token: Option<String>,
    #[serde(rename = "historyId")]
    history_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MessageRef {
    id: String,
}

#[derive(Debug, Deserialize)]
struct RawMessageResponse {
    id: String,
    raw: Option<String>, // base64url encoded full MIME
    #[serde(rename = "internalDate")]
    internal_date: Option<String>,
    #[serde(rename = "labelIds")]
    label_ids: Option<Vec<String>>,
    #[allow(dead_code)]
    payload: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct HistoryResponse {
    history: Option<Vec<HistoryRecord>>,
    #[serde(rename = "historyId")]
    history_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HistoryRecord {
    #[serde(rename = "messagesAdded")]
    messages_added: Option<Vec<HistoryMessageRef>>,
    #[serde(rename = "messagesDeleted")]
    messages_deleted: Option<Vec<HistoryMessageRef>>,
}

#[derive(Debug, Deserialize)]
struct HistoryMessageRef {
    message: MessageRef,
}

// ── MailProvider impl ──────────────────────────────────────────────────────────

#[async_trait]
impl MailProvider for GmailProvider {
    fn provider_id(&self) -> &'static str {
        "gmail"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        match cursor {
            None => {
                // Full sync: list all INBOX messages
                let data = self
                    .get(
                        account_id,
                        "/messages",
                        &[("labelIds", "INBOX"), ("maxResults", "100")],
                    )
                    .await?;

                let resp: MessageListResponse =
                    serde_json::from_value(data).map_err(|e| AppError::Provider {
                        provider: "gmail".into(),
                        message: format!("parse messages: {e}"),
                    })?;

                let history_id = resp.history_id.clone();

                // For full sync we return message refs; actual envelope fetching
                // happens lazily in Milestone C (fetch_raw_message per message)
                let added = resp
                    .messages
                    .unwrap_or_default()
                    .into_iter()
                    .map(|m| MessageEnvelope {
                        provider_msg_id: m.id,
                        conversation_id: None,
                        folder: "INBOX".into(),
                        from_addr: String::new(),
                        to_addrs: vec![],
                        cc_addrs: vec![],
                        subject: String::new(),
                        date_sent: None,
                        date_received: String::new(),
                        has_attachments: false,
                        size_bytes: None,
                    })
                    .collect();

                Ok(SyncDelta {
                    added,
                    removed: vec![],
                    next_cursor: history_id,
                })
            }
            Some(history_id) => {
                // Incremental sync via history API
                let data = self
                    .get(
                        account_id,
                        "/history",
                        &[
                            ("startHistoryId", history_id),
                            ("historyTypes", "messageAdded"),
                            ("historyTypes", "messageDeleted"),
                            ("labelId", "INBOX"),
                        ],
                    )
                    .await?;

                let resp: HistoryResponse =
                    serde_json::from_value(data).map_err(|e| AppError::Provider {
                        provider: "gmail".into(),
                        message: format!("parse history: {e}"),
                    })?;

                let new_history_id = resp.history_id.clone();
                let mut added = Vec::new();
                let mut removed = Vec::new();

                for record in resp.history.unwrap_or_default() {
                    for a in record.messages_added.unwrap_or_default() {
                        added.push(MessageEnvelope {
                            provider_msg_id: a.message.id,
                            conversation_id: None,
                            folder: "INBOX".into(),
                            from_addr: String::new(),
                            to_addrs: vec![],
                            cc_addrs: vec![],
                            subject: String::new(),
                            date_sent: None,
                            date_received: String::new(),
                            has_attachments: false,
                            size_bytes: None,
                        });
                    }
                    for d in record.messages_deleted.unwrap_or_default() {
                        removed.push(d.message.id);
                    }
                }

                Ok(SyncDelta {
                    added,
                    removed,
                    next_cursor: new_history_id.or_else(|| Some(history_id.to_owned())),
                })
            }
        }
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        let data = self
            .get(
                account_id,
                &format!("/messages/{provider_msg_id}"),
                &[("format", "raw")],
            )
            .await?;

        let resp: RawMessageResponse =
            serde_json::from_value(data).map_err(|e| AppError::Provider {
                provider: "gmail".into(),
                message: format!("parse raw message: {e}"),
            })?;

        let raw_b64 = resp.raw.ok_or_else(|| AppError::Provider {
            provider: "gmail".into(),
            message: "message has no raw MIME".into(),
        })?;

        let raw_mime = B64URL
            .decode(raw_b64.as_bytes())
            .map_err(|e| AppError::Provider {
                provider: "gmail".into(),
                message: format!("base64 decode: {e}"),
            })?;

        let folder = resp
            .label_ids
            .as_ref()
            .and_then(|ls| ls.first())
            .cloned()
            .unwrap_or_else(|| "INBOX".into());

        // date_received from internalDate (milliseconds since epoch)
        let date_received = resp
            .internal_date
            .as_deref()
            .and_then(|ms| ms.parse::<i64>().ok())
            .map(|ms| {
                use chrono::{TimeZone, Utc};
                Utc.timestamp_millis_opt(ms)
                    .single()
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_default()
            })
            .unwrap_or_default();

        Ok(RawMessage {
            provider_msg_id: resp.id,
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
        let data = self
            .get(
                account_id,
                &format!("/messages/{provider_msg_id}/attachments/{attachment_id}"),
                &[],
            )
            .await?;

        let raw_b64 = data["data"].as_str().ok_or_else(|| AppError::Provider {
            provider: "gmail".into(),
            message: "attachment has no data field".into(),
        })?;

        B64URL
            .decode(raw_b64.as_bytes())
            .map_err(|e| AppError::Provider {
                provider: "gmail".into(),
                message: format!("attachment base64 decode: {e}"),
            })
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        // Build minimal RFC 5322 MIME
        let mime = build_mime_message(req);
        let raw_b64 = B64URL.encode(mime.as_bytes());

        let body = serde_json::json!({ "raw": raw_b64 });
        let resp = self.post(account_id, "/messages/send", &body).await?;

        resp["id"]
            .as_str()
            .map(|s| s.to_owned())
            .ok_or_else(|| AppError::Provider {
                provider: "gmail".into(),
                message: "send response has no id".into(),
            })
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        let body = serde_json::json!({
            "addLabelIds": [target_folder],
            "removeLabelIds": ["INBOX"],
        });
        self.post(
            account_id,
            &format!("/messages/{provider_msg_id}/modify"),
            &body,
        )
        .await?;
        Ok(())
    }

    async fn oauth_login(&self, _account_alias: &str) -> AppResult<String> {
        Err(AppError::OAuth(
            "call auth::login() directly with client_id and db".into(),
        ))
    }

    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()> {
        auth::revoke(account_id).await
    }
}

// ── MIME builder (minimal, for P0 text/plain replies) ─────────────────────────

fn build_mime_message(req: &SendRequest) -> String {
    let to = req.to.join(", ");
    let cc = if req.cc.is_empty() {
        String::new()
    } else {
        format!("Cc: {}\r\n", req.cc.join(", "))
    };
    let in_reply_to = req
        .in_reply_to
        .as_deref()
        .map(|id| format!("In-Reply-To: {id}\r\nReferences: {id}\r\n"))
        .unwrap_or_default();

    format!(
        "From: {from}\r\nTo: {to}\r\n{cc}Subject: {subject}\r\n{in_reply_to}\
         MIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}",
        from = req.from,
        subject = req.subject,
        body = req.body_text,
    )
}
