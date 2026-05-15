/// CRUD for messages and attachments.
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::storage::db::Database;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub id: String,
    pub account_id: String,
    pub provider: String,
    pub provider_msg_id: String,
    pub conversation_id: Option<String>,
    pub folder: String,
    pub from_addr: String,
    pub to_addrs: Vec<String>,
    pub cc_addrs: Vec<String>,
    pub subject: String,
    pub date_sent: Option<String>,
    pub date_received: String,
    pub classification: Option<String>,
    pub urgency: Option<String>,
    pub action_needed: bool,
    pub retention_state: String,
    pub eml_path: Option<String>,
    pub content_hash: Option<String>,
    pub is_read: bool,
    pub has_attachments: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NewMessage {
    pub account_id: String,
    pub provider: String,
    pub provider_msg_id: String,
    pub conversation_id: Option<String>,
    pub folder: String,
    pub from_addr: String,
    pub to_addrs: Vec<String>,
    pub cc_addrs: Vec<String>,
    pub subject: String,
    pub date_sent: Option<String>,
    pub date_received: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Attachment {
    pub id: String,
    pub message_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub local_path: Option<String>,
    pub checksum: Option<String>,
    pub downloaded: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageQuery {
    pub account_id: Option<String>,
    pub folder: Option<String>,
    pub classification: Option<String>,
    pub unread_only: bool,
    pub limit: u32,
    pub offset: u32,
}

impl Database {
    pub fn upsert_message(&self, msg: &NewMessage) -> AppResult<String> {
        let id = Uuid::new_v4().to_string();
        let to_json = serde_json::to_string(&msg.to_addrs).unwrap_or_default();
        let cc_json = serde_json::to_string(&msg.cc_addrs).unwrap_or_default();

        self.conn.execute(
            "INSERT INTO messages(id, account_id, provider, provider_msg_id, conversation_id, folder, from_addr, to_addrs, cc_addrs, subject, date_sent, date_received)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(account_id, provider_msg_id) DO UPDATE SET
               folder = excluded.folder,
               is_read = is_read -- preserve read state on re-sync
            ",
            params![
                id, msg.account_id, msg.provider, msg.provider_msg_id,
                msg.conversation_id, msg.folder, msg.from_addr,
                to_json, cc_json, msg.subject, msg.date_sent, msg.date_received
            ],
        )?;
        // Return the actual ID (may differ if conflict)
        let actual_id: String = self.conn.query_row(
            "SELECT id FROM messages WHERE account_id = ?1 AND provider_msg_id = ?2",
            params![msg.account_id, msg.provider_msg_id],
            |r| r.get(0),
        )?;
        Ok(actual_id)
    }

    pub fn set_message_eml(&self, id: &str, eml_path: &str, content_hash: &str) -> AppResult<()> {
        self.conn.execute(
            "UPDATE messages SET eml_path = ?1, content_hash = ?2 WHERE id = ?3",
            params![eml_path, content_hash, id],
        )?;
        Ok(())
    }

    pub fn set_message_classification(
        &self,
        id: &str,
        classification: &str,
        urgency: Option<&str>,
        action_needed: bool,
    ) -> AppResult<()> {
        self.conn.execute(
            "UPDATE messages SET classification = ?1, urgency = ?2, action_needed = ?3 WHERE id = ?4",
            params![classification, urgency, action_needed as i64, id],
        )?;
        Ok(())
    }

    pub fn list_messages(&self, query: &MessageQuery) -> AppResult<Vec<Message>> {
        // Stub: returns empty vec. Real impl builds dynamic WHERE clause.
        let _ = query;
        Ok(vec![])
    }

    pub fn insert_attachment(&self, msg_id: &str, att: &Attachment) -> AppResult<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO attachments(id, message_id, filename, mime_type, size_bytes, local_path, checksum, downloaded)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                att.id, msg_id, att.filename, att.mime_type,
                att.size_bytes, att.local_path, att.checksum, att.downloaded as i64
            ],
        )?;
        Ok(())
    }

    pub fn get_attachments_for_message(&self, msg_id: &str) -> AppResult<Vec<Attachment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message_id, filename, mime_type, size_bytes, local_path, checksum, downloaded
             FROM attachments WHERE message_id = ?1",
        )?;
        let rows = stmt.query_map(params![msg_id], |row| {
            Ok(Attachment {
                id: row.get(0)?,
                message_id: row.get(1)?,
                filename: row.get(2)?,
                mime_type: row.get(3)?,
                size_bytes: row.get(4)?,
                local_path: row.get(5)?,
                checksum: row.get(6)?,
                downloaded: row.get::<_, i64>(7)? != 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }
}
