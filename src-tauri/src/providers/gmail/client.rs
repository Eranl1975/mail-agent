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
        let (status, body) = self
            .authed_request(account_id, || self.http.get(&url).query(params))
            .await?;
        check_status(status, body)
    }

    /// Make an authenticated POST request.
    async fn post<B: Serialize>(
        &self,
        account_id: &str,
        path: &str,
        body: &B,
    ) -> AppResult<serde_json::Value> {
        let url = format!("{API_BASE}{path}");
        let (status, body) = self
            .authed_request(account_id, || self.http.post(&url).json(body))
            .await?;
        check_status(status, body)
    }

    async fn authed_request<F>(
        &self,
        account_id: &str,
        make_req: F,
    ) -> AppResult<(u16, serde_json::Value)>
    where
        F: Fn() -> reqwest::RequestBuilder,
    {
        let token = auth::get_access_token(account_id)?;
        let mut resp = make_req().bearer_auth(token.as_str()).send().await?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            warn!(account_id, "Gmail 401 — refreshing token");
            auth::refresh_token(account_id, &self.client_id).await?;
            let new_token = auth::get_access_token(account_id)?;
            resp = make_req().bearer_auth(new_token.as_str()).send().await?;
        }

        let status = resp.status().as_u16();
        let text = resp.text().await?;
        // Error pages are not always JSON; the status decides what they mean
        let body = serde_json::from_str(&text).or_else(|e| {
            if status >= 400 {
                Ok(serde_json::Value::Null)
            } else {
                Err(gmail_error(e.to_string()))
            }
        })?;
        Ok((status, body))
    }
}

fn gmail_error(message: String) -> AppError {
    AppError::Provider {
        provider: "gmail".into(),
        message,
    }
}

/// An error answer must never be read as an empty result.
fn check_status(status: u16, body: serde_json::Value) -> AppResult<serde_json::Value> {
    if status < 400 {
        return Ok(body);
    }
    let detail = body["error"]["message"]
        .as_str()
        .unwrap_or("request failed");
    Err(gmail_error(format!("HTTP {status}: {detail}")))
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, data: serde_json::Value) -> AppResult<T> {
    serde_json::from_value(data).map_err(|e| gmail_error(format!("parse {what}: {e}")))
}

// ── Sync logic (independent of HTTP, so it can be tested) ─────────────────────

#[async_trait]
trait GmailApi: Sync {
    async fn fetch(&self, path: &str, params: &[(&str, &str)]) -> AppResult<serde_json::Value>;
}

struct AccountApi<'a> {
    provider: &'a GmailProvider,
    account_id: &'a str,
}

#[async_trait]
impl GmailApi for AccountApi<'_> {
    async fn fetch(&self, path: &str, params: &[(&str, &str)]) -> AppResult<serde_json::Value> {
        self.provider.get(self.account_id, path, params).await
    }
}

const INBOX: &str = "INBOX";

/// Fetch every page of a list endpoint.
async fn fetch_pages<T: serde::de::DeserializeOwned>(
    api: &dyn GmailApi,
    path: &str,
    params: &[(&str, &str)],
) -> AppResult<Vec<T>> {
    let mut pages = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut token: Option<String> = None;
    loop {
        let mut query = params.to_vec();
        if let Some(t) = &token {
            query.push(("pageToken", t));
        }
        let data = api.fetch(path, &query).await?;
        token = data["nextPageToken"].as_str().map(str::to_owned);
        pages.push(parse(path, data)?);
        match &token {
            None => return Ok(pages),
            Some(t) if !seen.insert(t.clone()) => {
                return Err(gmail_error(format!("{path} repeats the same page")));
            }
            Some(_) => {}
        }
    }
}

/// Envelope with the ID only; details are fetched lazily (fetch_raw_message).
fn id_envelope(id: String) -> MessageEnvelope {
    MessageEnvelope {
        provider_msg_id: id,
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
    }
}

async fn full_sync(api: &dyn GmailApi) -> AppResult<SyncDelta> {
    // Read the history ID before listing: mail that arrives while the pages are
    // being read is then reported again by the next incremental sync.
    let profile: ProfileResponse = parse("profile", api.fetch("/profile", &[]).await?)?;
    let pages: Vec<MessageListResponse> = fetch_pages(
        api,
        "/messages",
        &[("labelIds", "INBOX"), ("maxResults", "500")],
    )
    .await?;

    Ok(SyncDelta {
        added: pages
            .into_iter()
            .flat_map(|p| p.messages.unwrap_or_default())
            .map(|m| id_envelope(m.id))
            .collect(),
        removed: vec![],
        left_inbox: vec![],
        full: true,
        next_cursor: Some(profile.history_id),
    })
}

async fn fetch_history(
    api: &dyn GmailApi,
    history_id: &str,
    filter: &[(&str, &str)],
) -> AppResult<Vec<HistoryResponse>> {
    let mut params = vec![("startHistoryId", history_id), ("maxResults", "500")];
    params.extend_from_slice(filter);
    fetch_pages(api, "/history", &params).await
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Added,
    LeftInbox,
    Deleted,
}

async fn incremental_sync(api: &dyn GmailApi, history_id: &str) -> AppResult<SyncDelta> {
    // A message that lost the INBOX label no longer matches labelId=INBOX, so
    // removals are asked for without it. They are read second: the cursor comes
    // from the first answer, so nothing that happens in between is skipped.
    let result = async {
        let arrivals = fetch_history(
            api,
            history_id,
            &[
                ("historyTypes", "messageAdded"),
                ("historyTypes", "labelAdded"),
                ("labelId", INBOX),
            ],
        )
        .await?;
        let removals = fetch_history(
            api,
            history_id,
            &[
                ("historyTypes", "messageDeleted"),
                ("historyTypes", "labelRemoved"),
            ],
        )
        .await?;
        Ok((arrivals, removals))
    }
    .await;
    let (arrivals, removals) = match result {
        // Gmail keeps history for a limited time; an expired ID needs a full sync
        Err(AppError::Provider { message, .. }) if message.starts_with("HTTP 404") => {
            warn!("Gmail history expired — running a full sync");
            return full_sync(api).await;
        }
        other => other?,
    };

    let next_cursor = arrivals
        .iter()
        .rev()
        .find_map(|p| p.history_id.clone())
        .unwrap_or_else(|| history_id.to_owned());

    // Put both answers in the order in which the changes happened
    let mut changes: Vec<(u64, String, Change)> = Vec::new();
    for record in arrivals
        .into_iter()
        .chain(removals)
        .flat_map(|p| p.history.unwrap_or_default())
    {
        let at = record
            .id
            .as_deref()
            .and_then(|i| i.parse().ok())
            .unwrap_or(0);
        let labels = |list: Option<Vec<HistoryLabelChange>>| {
            list.unwrap_or_default()
                .into_iter()
                .filter(|c| c.label_ids.iter().any(|l| l == INBOX))
                .map(|c| c.message.id)
        };
        let messages = |list: Option<Vec<HistoryMessageRef>>| {
            list.unwrap_or_default().into_iter().map(|m| m.message.id)
        };
        let mut push = |id, change| changes.push((at, id, change));
        messages(record.messages_added).for_each(|id| push(id, Change::Added));
        labels(record.labels_added).for_each(|id| push(id, Change::Added));
        labels(record.labels_removed).for_each(|id| push(id, Change::LeftInbox));
        messages(record.messages_deleted).for_each(|id| push(id, Change::Deleted));
    }
    changes.sort_by_key(|c| c.0); // stable

    // Only the last change of each message counts
    let last: std::collections::HashMap<String, usize> = changes
        .iter()
        .enumerate()
        .map(|(i, c)| (c.1.clone(), i))
        .collect();
    let mut delta = SyncDelta {
        added: vec![],
        removed: vec![],
        left_inbox: vec![],
        full: false,
        next_cursor: Some(next_cursor),
    };
    for (i, (_, id, change)) in changes.into_iter().enumerate() {
        if last[&id] != i {
            continue;
        }
        match change {
            Change::Added => delta.added.push(id_envelope(id)),
            Change::LeftInbox => delta.left_inbox.push(id),
            Change::Deleted => delta.removed.push(id),
        }
    }
    Ok(delta)
}

// ── API response types ────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct MessageListResponse {
    messages: Option<Vec<MessageRef>>,
}

#[derive(Debug, Deserialize)]
struct ProfileResponse {
    #[serde(rename = "historyId")]
    history_id: String,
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
    id: Option<String>,
    #[serde(rename = "messagesAdded")]
    messages_added: Option<Vec<HistoryMessageRef>>,
    #[serde(rename = "messagesDeleted")]
    messages_deleted: Option<Vec<HistoryMessageRef>>,
    #[serde(rename = "labelsAdded")]
    labels_added: Option<Vec<HistoryLabelChange>>,
    #[serde(rename = "labelsRemoved")]
    labels_removed: Option<Vec<HistoryLabelChange>>,
}

#[derive(Debug, Deserialize)]
struct HistoryLabelChange {
    message: MessageRef,
    #[serde(rename = "labelIds", default)]
    label_ids: Vec<String>,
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
        let api = AccountApi {
            provider: self,
            account_id,
        };
        match cursor {
            None => full_sync(&api).await,
            Some(history_id) => incremental_sync(&api, history_id).await,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Fake mailbox: `total` messages in pages of 100, two pages of history.
    struct FakeApi {
        total: usize,
        history_status: u16,
        fail_page: Option<&'static str>,
    }

    fn api(total: usize) -> FakeApi {
        FakeApi {
            total,
            history_status: 200,
            fail_page: None,
        }
    }

    #[async_trait]
    impl GmailApi for FakeApi {
        async fn fetch(&self, path: &str, params: &[(&str, &str)]) -> AppResult<Value> {
            let page = params.iter().find(|p| p.0 == "pageToken").map(|p| p.1);
            if page.is_some() && page == self.fail_page {
                return check_status(500, json!({"error": {"message": "backend"}}));
            }
            match path {
                "/profile" => Ok(json!({"historyId": "900"})),
                "/messages" => {
                    let from: usize = page.map_or(0, |p| p.parse().unwrap());
                    let to = (from + 100).min(self.total);
                    let messages: Vec<Value> =
                        (from..to).map(|i| json!({"id": format!("m{i}")})).collect();
                    let mut body = json!({ "messages": messages });
                    if to < self.total {
                        body["nextPageToken"] = json!(to.to_string());
                    }
                    Ok(body)
                }
                "/history" if self.history_status != 200 => {
                    check_status(self.history_status, Value::Null)
                }
                "/history" if !params.contains(&("labelId", "INBOX")) => {
                    assert!(params.contains(&("historyTypes", "labelRemoved")));
                    Ok(json!({
                        "historyId": "960",
                        "history": [
                            {"id": "905", "messagesDeleted": [{"message": {"id": "old"}}]},
                            {"id": "906", "labelsRemoved": [
                                {"message": {"id": "archived"}, "labelIds": ["INBOX"]},
                                {"message": {"id": "read"}, "labelIds": ["UNREAD"]}]},
                            {"id": "907", "labelsRemoved": [
                                {"message": {"id": "returned"}, "labelIds": ["INBOX"]}]},
                            {"id": "930", "labelsRemoved": [
                                {"message": {"id": "brief"}, "labelIds": ["INBOX"]}]}]
                    }))
                }
                "/history" if page.is_none() => Ok(json!({
                    "historyId": "950", "nextPageToken": "p2",
                    "history": [{"id": "901", "messagesAdded": [{"message": {"id": "new1"}}]}]
                })),
                "/history" => Ok(json!({
                    "historyId": "950",
                    "history": [
                        {"id": "902", "messagesAdded": [{"message": {"id": "new2"}},
                                                        {"message": {"id": "brief"}}]},
                        {"id": "920", "labelsAdded": [
                            {"message": {"id": "returned"}, "labelIds": ["INBOX"]},
                            {"message": {"id": "starred"}, "labelIds": ["STARRED"]}]}]
                })),
                other => panic!("unexpected {other}"),
            }
        }
    }

    #[tokio::test]
    async fn full_sync_reads_every_page_and_returns_a_cursor() {
        let delta = full_sync(&api(250)).await.unwrap();
        assert_eq!(delta.added.len(), 250);
        assert_eq!(delta.next_cursor.as_deref(), Some("900"));
        assert!(full_sync(&api(0)).await.unwrap().added.is_empty());
    }

    #[tokio::test]
    async fn incremental_sync_reads_every_page() {
        let delta = incremental_sync(&api(0), "900").await.unwrap();
        let ids: Vec<_> = delta.added.iter().map(|m| &m.provider_msg_id).collect();
        assert_eq!(ids, ["new1", "new2", "returned"]);
        assert_eq!(delta.removed, ["old"]);
        assert_eq!(delta.left_inbox, ["archived", "brief"]);
        assert!(!delta.full);
        assert_eq!(delta.next_cursor.as_deref(), Some("950"));
    }

    #[tokio::test]
    async fn expired_history_falls_back_to_a_full_sync() {
        let mut fake = api(120);
        fake.history_status = 404;
        let delta = incremental_sync(&fake, "1").await.unwrap();
        assert_eq!((delta.added.len(), delta.full), (120, true));
        fake.history_status = 403;
        assert!(incremental_sync(&fake, "1").await.is_err());
    }

    #[tokio::test]
    async fn an_error_on_a_later_page_fails_the_sync() {
        let mut fake = api(250);
        fake.fail_page = Some("100");
        let err = full_sync(&fake).await.unwrap_err().to_string();
        assert!(err.contains("HTTP 500: backend"), "{err}");
    }
}
