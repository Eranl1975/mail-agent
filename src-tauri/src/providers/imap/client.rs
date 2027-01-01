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
    // Name the provider: dependencies enable both ring and aws-lc-rs, so rustls
    // cannot pick a process-wide default by itself.
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("aws-lc-rs supports the default TLS versions")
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

// ── Moving one message ────────────────────────────────────────────────────────

fn imap_error(message: String) -> AppError {
    AppError::Provider {
        provider: "imap".into(),
        message,
    }
}

/// Accept exactly one UID, never a set such as "1:*".
fn parse_uid(value: &str) -> AppResult<u32> {
    match value.parse::<u32>() {
        Ok(uid) if uid > 0 && value.bytes().all(|b| b.is_ascii_digit()) => Ok(uid),
        _ => Err(AppError::Validation(format!("invalid IMAP UID: {value}"))),
    }
}

/// Quote a mailbox name for use in a command.
fn quote_mailbox(name: &str) -> AppResult<String> {
    if name.is_empty() || name.chars().any(|c| c.is_control()) {
        return Err(AppError::Validation("invalid IMAP folder name".into()));
    }
    Ok(format!(
        "\"{}\"",
        name.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Move one message out of the selected mailbox without affecting any other.
///
/// A plain EXPUNGE permanently removes every message flagged \Deleted, including
/// ones flagged by other mail clients, so it is never used here:
///   1. MOVE (RFC 6851), if the server has it
///   2. COPY, flag, then UID EXPUNGE of this UID only (UIDPLUS, RFC 4315)
///   3. otherwise COPY and flag; the flagged original stays until the user's mail
///      client or server cleans it up
async fn move_uid<T>(
    session: &mut async_imap::Session<T>,
    uid: u32,
    target_folder: &str,
) -> AppResult<()>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + std::fmt::Debug + Send,
{
    let uid = uid.to_string();
    let mailbox = quote_mailbox(target_folder)?;
    let capabilities = session
        .capabilities()
        .await
        .map_err(|e| imap_error(format!("CAPABILITY: {e}")))?;

    if capabilities.has_str("MOVE") {
        return session
            .run_command_and_check_ok(format!("UID MOVE {uid} {mailbox}"))
            .await
            .map_err(|e| imap_error(format!("UID MOVE to {target_folder}: {e}")));
    }

    session
        .run_command_and_check_ok(format!("UID COPY {uid} {mailbox}"))
        .await
        .map_err(|e| imap_error(format!("UID COPY to {target_folder}: {e}")))?;
    session
        .run_command_and_check_ok(format!("UID STORE {uid} +FLAGS (\\Deleted)"))
        .await
        .map_err(|e| imap_error(format!("UID STORE \\Deleted: {e}")))?;

    if capabilities.has_str("UIDPLUS") {
        session
            .run_command_and_check_ok(format!("UID EXPUNGE {uid}"))
            .await
            .map_err(|e| imap_error(format!("UID EXPUNGE: {e}")))?;
    } else {
        tracing::warn!(
            "IMAP server has neither MOVE nor UIDPLUS; original left flagged as deleted"
        );
    }
    Ok(())
}

/// The cursor may only pass messages that were really received. If the server did
/// not return some of them, stop just before the first one so it is asked for again.
fn next_uid_cursor(
    previous: Option<&str>,
    expected: &std::collections::HashSet<u32>,
    received: &std::collections::HashSet<u32>,
) -> Option<String> {
    let old = previous.and_then(|c| c.parse::<u32>().ok()).unwrap_or(0);
    let reached = match expected.difference(received).min() {
        Some(missing) => missing - 1,
        None => received.iter().max().copied().unwrap_or(0),
    };
    match reached.max(old) {
        0 => previous.map(str::to_owned),
        uid => Some(uid.to_string()),
    }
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
        let mut received = std::collections::HashSet::new();

        if !uid_set.is_empty() {
            let uid_range = uid_set
                .iter()
                .map(|u| u.to_string())
                .collect::<Vec<_>>()
                .join(",");

            let mut fetch_stream = session
                .uid_fetch(&uid_range, "(ENVELOPE INTERNALDATE RFC822.SIZE)")
                .await
                .map_err(|e| AppError::Provider {
                    provider: "imap".into(),
                    message: format!("UID FETCH: {e}"),
                })?;

            while let Some(fetch_result) = fetch_stream.next().await {
                let fetch = match fetch_result {
                    Ok(f) => f,
                    // Skipping it would move the cursor past a message we never saw
                    Err(e) => return Err(imap_error(format!("FETCH item: {e}"))),
                };

                let uid = match fetch.uid {
                    Some(u) => u,
                    None => continue,
                };

                let envelope = match fetch.envelope() {
                    Some(e) => e,
                    None => continue,
                };
                received.insert(uid);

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

        let next_cursor = next_uid_cursor(cursor, &uid_set, &received);

        Ok(SyncDelta {
            added,
            removed: Vec::new(), // IMAP without CONDSTORE cannot cheaply detect deletions
            left_inbox: Vec::new(),
            full: false,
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
                .uid_fetch(provider_msg_id, "(BODY.PEEK[] INTERNALDATE)")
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
        let uid = parse_uid(provider_msg_id)?;
        let mut session = open_session(&self.config, account_id).await?;
        session
            .select("INBOX")
            .await
            .map_err(|e| AppError::Provider {
                provider: "imap".into(),
                message: format!("SELECT INBOX: {e}"),
            })?;

        move_uid(&mut session, uid, target_folder).await?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// Both ring and aws-lc-rs are compiled in, which makes rustls panic when
    /// it has to choose a provider by itself.
    #[test]
    fn tls_config_builds_with_several_crypto_providers() {
        rustls_client_config();
    }

    /// Run `move_uid` against a scripted server; returns the commands it received.
    async fn run_move(capabilities: &str, fail_on: &'static str) -> (AppResult<()>, Vec<String>) {
        let (client_io, server_io) = tokio::io::duplex(4096);
        let caps = capabilities.to_owned();
        let server = tokio::spawn(async move {
            let (read, mut write) = tokio::io::split(server_io);
            let mut lines = BufReader::new(read).lines();
            let mut seen = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                let (tag, command) = line.split_once(' ').unwrap();
                let mut answer = String::new();
                if command == "CAPABILITY" {
                    answer = format!("* CAPABILITY IMAP4rev1 {caps}\r\n");
                }
                let status = if !fail_on.is_empty() && command.starts_with(fail_on) {
                    "NO"
                } else {
                    "OK"
                };
                answer += &format!("{tag} {status} done\r\n");
                write.write_all(answer.as_bytes()).await.unwrap();
                seen.push(command.to_owned());
            }
            seen
        });
        let client = ImapClient::new(client_io);
        let mut session = client.login("u", "p").await.map_err(|e| e.0).unwrap();
        let result = move_uid(&mut session, 42, "My \"Folder\"").await;
        drop(session);
        let commands = server.await.unwrap();
        (result, commands[2..].to_vec()) // without LOGIN and CAPABILITY
    }

    #[tokio::test]
    async fn uses_move_when_available() {
        let (result, commands) = run_move("MOVE UIDPLUS", "").await;
        result.unwrap();
        assert_eq!(commands, [r#"UID MOVE 42 "My \"Folder\"""#]);
    }

    #[tokio::test]
    async fn uidplus_expunges_only_the_moved_message() {
        let (result, commands) = run_move("UIDPLUS", "").await;
        result.unwrap();
        assert_eq!(
            commands,
            [
                r#"UID COPY 42 "My \"Folder\"""#,
                r"UID STORE 42 +FLAGS (\Deleted)",
                "UID EXPUNGE 42"
            ]
        );
    }

    #[tokio::test]
    async fn never_expunges_without_uidplus() {
        let (result, commands) = run_move("", "").await;
        result.unwrap();
        assert_eq!(commands.len(), 2);
        assert!(commands.iter().all(|c| !c.contains("EXPUNGE")));
    }

    #[tokio::test]
    async fn a_failed_copy_leaves_the_original_alone() {
        let (result, commands) = run_move("UIDPLUS", "UID COPY").await;
        assert!(result.is_err());
        assert_eq!(commands.len(), 1);
    }

    #[test]
    fn only_a_single_uid_is_accepted() {
        assert_eq!(parse_uid("42").unwrap(), 42);
        for bad in ["", "0", "1:*", "1,2", "*", "+5", "7 8"] {
            assert!(parse_uid(bad).is_err(), "{bad}");
        }
        assert!(quote_mailbox("a\r\nb").is_err());
    }

    #[test]
    fn cursor_stops_before_a_message_that_was_not_received() {
        let set = |v: &[u32]| v.iter().copied().collect::<HashSet<_>>();
        let next = |old, e: &[u32], r: &[u32]| next_uid_cursor(old, &set(e), &set(r));
        assert_eq!(
            next(Some("10"), &[11, 12], &[11, 12]).as_deref(),
            Some("12")
        );
        assert_eq!(
            next(Some("10"), &[11, 12, 13], &[11, 13]).as_deref(),
            Some("11")
        );
        assert_eq!(next(Some("10"), &[11, 12], &[12]).as_deref(), Some("10"));
        assert_eq!(next(Some("10"), &[], &[]).as_deref(), Some("10"));
        assert_eq!(next(None, &[], &[]), None);
        assert_eq!(next(None, &[1, 2], &[2]), None);
    }
}
