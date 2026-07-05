/// Generic IMAP4rev1 + SMTP submission provider.
///
/// Security:
///   - TLS 1.2+ always; rustls + webpki-roots (no system trust store)
///   - OAUTHBEARER (RFC 7628) when available; AppPassword only on explicit user opt-in
///   - Credentials fetched from OS keychain; cleared from stack via Zeroizing
///   - No cleartext protocols
use std::sync::Arc;

use async_imap::Client as ImapClient;
use async_trait::async_trait;
use futures::StreamExt;
use lettre::{
    message::header::ContentType, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    AsyncTransport, Message, Tokio1Executor,
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::traits::{MailProvider, MessageEnvelope, RawMessage, SendRequest, SyncDelta};
use crate::secrets::SecretStore;

// ── Config types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImapConfig {
    pub imap_host: String,
    pub imap_port: u16, // typically 993 (IMAPS)
    pub smtp_host: String,
    pub smtp_port: u16, // typically 465 (SMTPS) or 587 (STARTTLS)
    pub username: String,
    pub auth_method: ImapAuthMethod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImapAuthMethod {
    OAuthBearer, // OAUTHBEARER / XOAUTH2 via RFC 7628
    AppPassword, // explicit opt-in; user must acknowledge security implications
}

// ── OAUTHBEARER SASL authenticator (RFC 7628) ────────────────────────────────

struct OAuthBearerAuth {
    username: String,
    token: Zeroizing<String>,
}

impl async_imap::Authenticator for OAuthBearerAuth {
    type Response = String;
    fn process(&mut self, _challenge: &[u8]) -> Self::Response {
        format!(
            "user={}\x01auth=Bearer {}\x01\x01",
            self.username,
            self.token.as_str()
        )
    }
}

// ── Provider struct ───────────────────────────────────────────────────────────

pub struct ImapProvider {
    config: ImapConfig,
}

impl ImapProvider {
    pub fn with_config(config: ImapConfig) -> Self {
        ImapProvider { config }
    }
}

// ── TLS helpers ───────────────────────────────────────────────────────────────

fn rustls_client_config() -> rustls::ClientConfig {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth()
}

type TlsStream = tokio_rustls::client::TlsStream<TcpStream>;

async fn connect_imap_tls(host: &str, port: u16) -> AppResult<ImapClient<TlsStream>> {
    let stream = TcpStream::connect((host, port))
        .await
        .map_err(|e| AppError::Tls(format!("TCP {host}:{port}: {e}")))?;
    let tls_config = Arc::new(rustls_client_config());
    let connector = TlsConnector::from(tls_config);
    let domain = rustls::pki_types::ServerName::try_from(host)
        .map_err(|_| AppError::Tls(format!("invalid hostname: {host}")))?
        .to_owned();
    let tls_stream = connector
        .connect(domain, stream)
        .await
        .map_err(|e| AppError::Tls(format!("TLS handshake with {host}: {e}")))?;
    Ok(ImapClient::new(tls_stream))
}

async fn open_session(
    config: &ImapConfig,
    account_id: &str,
) -> AppResult<async_imap::Session<TlsStream>> {
    let client = connect_imap_tls(&config.imap_host, config.imap_port).await?;
    match &config.auth_method {
        ImapAuthMethod::AppPassword => {
            let pass_key = SecretStore::token_key("imap", account_id, "password");
            let password = SecretStore::get(&pass_key)?.ok_or_else(|| {
                AppError::SecretStore(format!("IMAP password not in keychain for {account_id}"))
            })?;
            client
                .login(&config.username, password.as_str())
                .await
                .map_err(|(e, _)| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("IMAP LOGIN failed: {e}"),
                })
        }
        ImapAuthMethod::OAuthBearer => {
            let token_key = SecretStore::token_key("imap", account_id, "access_token");
            let token = SecretStore::get(&token_key)?.ok_or_else(|| {
                AppError::SecretStore(format!("IMAP OAuth token not in keychain for {account_id}"))
            })?;
            let auth = OAuthBearerAuth {
                username: config.username.clone(),
                token,
            };
            client
                .authenticate("OAUTHBEARER", auth)
                .await
                .map_err(|(e, _)| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("IMAP OAUTHBEARER failed: {e}"),
                })
        }
    }
}

// ── Address helpers ───────────────────────────────────────────────────────────

fn bytes_to_str(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn addr_to_string(addr: &async_imap::imap_proto::types::Address<'_>) -> Option<String> {
    let mailbox = addr.mailbox.as_deref().map(bytes_to_str)?;
    let host = addr.host.as_deref().map(bytes_to_str)?;
    Some(format!("{mailbox}@{host}"))
}

// ── Public helpers called from commands layer ─────────────────────────────────

/// Test IMAP connectivity + auth. Called during account setup.
pub async fn test_connection(config: &ImapConfig, account_id: &str) -> AppResult<()> {
    let mut session = open_session(config, account_id).await?;
    let _ = session.logout().await;
    Ok(())
}

/// Store IMAP app-password in OS keychain.
pub fn store_password(account_id: &str, password: &str) -> AppResult<()> {
    let key = SecretStore::token_key("imap", account_id, "password");
    SecretStore::set(&key, password)
}

// ── MailProvider impl ─────────────────────────────────────────────────────────

#[async_trait]
impl MailProvider for ImapProvider {
    fn provider_id(&self) -> &'static str {
        "imap"
    }

    async fn sync_delta(&self, account_id: &str, cursor: Option<&str>) -> AppResult<SyncDelta> {
        let mut session = open_session(&self.config, account_id).await?;
        session
            .select("INBOX")
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SELECT INBOX: {e}"),
            })?;

        // cursor = max UID seen in last sync; None = full sync
        let search_query = match cursor {
            None => "ALL".to_owned(),
            Some(last_uid) => {
                let next = last_uid.parse::<u64>().unwrap_or(0).saturating_add(1);
                format!("UID {next}:*")
            }
        };

        let uid_set = session
            .uid_search(&search_query)
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("UID SEARCH: {e}"),
            })?;

        let mut added: Vec<MessageEnvelope> = Vec::new();
        let mut max_uid: Option<u32> = None;

        if !uid_set.is_empty() {
            let uid_range = uid_set
                .iter()
                .map(|u| u.to_string())
                .collect::<Vec<_>>()
                .join(",");

            let mut fetch_stream = session
                .uid_fetch(&uid_range, "ENVELOPE INTERNALDATE RFC822.SIZE")
                .await
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID FETCH: {e}"),
                })?;

            while let Some(fetch_result) = fetch_stream.next().await {
                let fetch = match fetch_result {
                    Ok(f) => f,
                    Err(e) => {
                        tracing::warn!("IMAP FETCH item error: {e}");
                        continue;
                    }
                };

                let uid = match fetch.uid {
                    Some(u) => u,
                    None => continue,
                };
                max_uid = Some(max_uid.map_or(uid, |m: u32| m.max(uid)));

                let envelope = match fetch.envelope() {
                    Some(e) => e,
                    None => continue,
                };

                let subject = envelope
                    .subject
                    .as_deref()
                    .map(bytes_to_str)
                    .unwrap_or_default();

                let from_addr = envelope
                    .from
                    .as_deref()
                    .and_then(|addrs| addrs.first())
                    .and_then(addr_to_string)
                    .unwrap_or_default();

                let to_addrs: Vec<String> = envelope
                    .to
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(addr_to_string)
                    .collect();

                let cc_addrs: Vec<String> = envelope
                    .cc
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(addr_to_string)
                    .collect();

                let date_received = fetch
                    .internal_date()
                    .map(|d| d.to_rfc3339())
                    .unwrap_or_default();

                let size_bytes = fetch.size.map(|s| s as u64);

                added.push(MessageEnvelope {
                    provider_msg_id: uid.to_string(),
                    conversation_id: None,
                    folder: "inbox".into(),
                    from_addr,
                    to_addrs,
                    cc_addrs,
                    subject,
                    date_sent: None,
                    date_received,
                    has_attachments: false,
                    size_bytes,
                });
            }
        }

        let _ = session.logout().await;

        // Advance cursor to highest UID seen (or keep old cursor if no new messages)
        let next_cursor = max_uid
            .map(|u| u.to_string())
            .or_else(|| cursor.map(str::to_owned));

        Ok(SyncDelta {
            added,
            removed: Vec::new(), // IMAP without CONDSTORE cannot cheaply detect deletions
            next_cursor,
        })
    }

    async fn fetch_raw_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
    ) -> AppResult<RawMessage> {
        let mut session = open_session(&self.config, account_id).await?;
        session
            .select("INBOX")
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SELECT INBOX: {e}"),
            })?;

        let (raw_mime, date_received) = {
            let mut stream = session
                .uid_fetch(provider_msg_id, "BODY.PEEK[] INTERNALDATE")
                .await
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID FETCH body: {e}"),
                })?;
            let fetch = stream
                .next()
                .await
                .ok_or_else(|| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID {provider_msg_id} not found"),
                })?
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID FETCH body item: {e}"),
                })?;
            let raw_mime = fetch.body().unwrap_or(&[]).to_vec();
            let date_received = fetch
                .internal_date()
                .map(|d| d.to_rfc3339())
                .unwrap_or_default();
            (raw_mime, date_received)
            // stream drops here, releasing mutable borrow on session
        };

        let _ = session.logout().await;

        Ok(RawMessage {
            provider_msg_id: provider_msg_id.to_owned(),
            conversation_id: None,
            folder: "inbox".into(),
            raw_mime,
            date_received,
        })
    }

    async fn fetch_attachment(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        attachment_id: &str, // IMAP body section number e.g. "2"
    ) -> AppResult<Vec<u8>> {
        let mut session = open_session(&self.config, account_id).await?;
        session
            .select("INBOX")
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SELECT INBOX: {e}"),
            })?;

        let query = format!("BODY.PEEK[{attachment_id}]");
        let data = {
            let mut stream = session
                .uid_fetch(provider_msg_id, query.as_str())
                .await
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID FETCH attachment: {e}"),
                })?;
            let fetch = stream
                .next()
                .await
                .ok_or_else(|| AppError::Provider {
                    provider: "imap".into(),
                    message: "attachment fetch returned no result".into(),
                })?
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("attachment FETCH: {e}"),
                })?;
            fetch.body().unwrap_or(&[]).to_vec()
            // stream drops here, releasing mutable borrow on session
        };
        let _ = session.logout().await;
        Ok(data)
    }

    async fn send_message(&self, account_id: &str, req: &SendRequest) -> AppResult<String> {
        // Build RFC 5322 message via lettre
        let mut builder = Message::builder().subject(&req.subject);

        let from: lettre::message::Mailbox = req.from.parse().map_err(|_| AppError::Provider {
            provider: "imap".into(),
            message: format!("invalid From address: {}", req.from),
        })?;
        builder = builder.from(from);

        for addr in &req.to {
            let mb: lettre::message::Mailbox = addr.parse().map_err(|_| AppError::Provider {
                provider: "imap".into(),
                message: format!("invalid To address: {addr}"),
            })?;
            builder = builder.to(mb);
        }
        for addr in &req.cc {
            let mb: lettre::message::Mailbox = addr.parse().map_err(|_| AppError::Provider {
                provider: "imap".into(),
                message: format!("invalid Cc address: {addr}"),
            })?;
            builder = builder.cc(mb);
        }

        let email = builder
            .header(ContentType::TEXT_PLAIN)
            .body(req.body_text.clone())
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("build email: {e}"),
            })?;

        // SMTP credentials from keychain
        let pass_key = SecretStore::token_key("imap", account_id, "password");
        let smtp_password = SecretStore::get(&pass_key)?.ok_or_else(|| {
            AppError::SecretStore(format!("SMTP password not in keychain for {account_id}"))
        })?;

        let creds = Credentials::new(
            self.config.username.clone(),
            smtp_password.as_str().to_owned(),
        );

        let transport = AsyncSmtpTransport::<Tokio1Executor>::relay(&self.config.smtp_host)
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SMTP relay setup: {e}"),
            })?
            .credentials(creds)
            .port(self.config.smtp_port)
            .build();

        transport
            .send(email)
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SMTP send: {e}"),
            })?;

        Ok(uuid::Uuid::new_v4().to_string())
    }

    async fn move_message(
        &self,
        account_id: &str,
        provider_msg_id: &str,
        target_folder: &str,
    ) -> AppResult<()> {
        let mut session = open_session(&self.config, account_id).await?;
        session
            .select("INBOX")
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SELECT INBOX: {e}"),
            })?;

        // COPY to target, then flag \Deleted + EXPUNGE
        // (RFC 6851 UID MOVE is not universally supported)
        session
            .uid_copy(provider_msg_id, target_folder)
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("UID COPY to {target_folder}: {e}"),
            })?;

        {
            let mut store_stream = session
                .uid_store(provider_msg_id, "+FLAGS (\\Deleted)")
                .await
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID STORE \\Deleted: {e}"),
                })?;
            while store_stream.next().await.is_some() {}
            // store_stream drops here, releasing borrow on session
        }

        {
            let expunge_stream = session.expunge().await.map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("EXPUNGE: {e}"),
            })?;
            let mut expunge_stream = Box::pin(expunge_stream);
            while expunge_stream.next().await.is_some() {}
            // expunge_stream drops here
        }

        let _ = session.logout().await;
        Ok(())
    }

    async fn oauth_login(&self, _account_alias: &str) -> AppResult<String> {
        Err(AppError::OAuth(
            "IMAP accounts are configured manually via add_account".into(),
        ))
    }

    async fn revoke_tokens(&self, account_id: &str) -> AppResult<()> {
        let _ = SecretStore::delete(&SecretStore::token_key("imap", account_id, "password"));
        let _ = SecretStore::delete(&SecretStore::token_key("imap", account_id, "access_token"));
        Ok(())
    }
}
