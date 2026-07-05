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
    /// Free-text search: matches against from_addr and subject (case-insensitive LIKE).
    pub search: Option<String>,
    pub limit: u32,
    pub offset: u32,
}

impl Database {
    pub fn upsert_message(&self, msg: &NewMessage) -> AppResult<String> {
        let id = Uuid::new_v4().to_string();
        let to_json = serde_json::to_string(&msg.to_addrs).unwrap_or_default();
        let cc_json = serde_json::to_string(&msg.cc_addrs).unwrap_or_default();

        let conn = self.lock();
        conn.execute(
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
        let actual_id: String = conn.query_row(
            "SELECT id FROM messages WHERE account_id = ?1 AND provider_msg_id = ?2",
            params![msg.account_id, msg.provider_msg_id],
            |r| r.get(0),
        )?;
        Ok(actual_id)
    }

    pub fn set_message_eml(&self, id: &str, eml_path: &str, content_hash: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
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
        let conn = self.lock();
        conn.execute(
            "UPDATE messages SET classification = ?1, urgency = ?2, action_needed = ?3 WHERE id = ?4",
            params![classification, urgency, action_needed as i64, id],
        )?;
        Ok(())
    }

    pub fn list_messages(&self, query: &MessageQuery) -> AppResult<Vec<Message>> {
        let mut conditions: Vec<String> = vec!["retention_state != 'deleted'".to_owned()];
        let mut vals: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(acc) = &query.account_id {
            conditions.push("account_id = ?".to_owned());
            vals.push(Box::new(acc.clone()));
        }
        if let Some(fld) = &query.folder {
            conditions.push("folder = ?".to_owned());
            vals.push(Box::new(fld.clone()));
        }
        if let Some(clf) = &query.classification {
            conditions.push("classification = ?".to_owned());
            vals.push(Box::new(clf.clone()));
        }
        if query.unread_only {
            conditions.push("is_read = 0".to_owned());
        }
        if let Some(q) = &query.search {
            let pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
            conditions.push(
                "(from_addr LIKE ? ESCAPE '\\' OR subject LIKE ? ESCAPE '\\')".to_owned(),
            );
            vals.push(Box::new(pattern.clone()));
            vals.push(Box::new(pattern));
        }

        let sql = format!(
            "SELECT id, account_id, provider, provider_msg_id, conversation_id, folder,
                    from_addr, to_addrs, cc_addrs, subject, date_sent, date_received,
                    classification, urgency, action_needed, retention_state, eml_path,
                    content_hash, is_read, has_attachments
             FROM messages WHERE {} ORDER BY date_received DESC LIMIT ? OFFSET ?",
            conditions.join(" AND ")
        );
        vals.push(Box::new(query.limit as i64));
        vals.push(Box::new(query.offset as i64));

        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(vals.iter().map(|v| v.as_ref())),
            row_to_message,
        )?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    pub fn get_message_by_id(&self, id: &str) -> AppResult<Option<Message>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, account_id, provider, provider_msg_id, conversation_id, folder,
                    from_addr, to_addrs, cc_addrs, subject, date_sent, date_received,
                    classification, urgency, action_needed, retention_state, eml_path,
                    content_hash, is_read, has_attachments
             FROM messages WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row_to_message(row)?))
        } else {
            Ok(None)
        }
    }

    pub fn soft_delete_message(&self, account_id: &str, provider_msg_id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE messages SET retention_state = 'deleted'
             WHERE account_id = ?1 AND provider_msg_id = ?2",
            params![account_id, provider_msg_id],
        )?;
        Ok(())
    }

    /// Soft-delete a message by local UUID (moves to Trash; reversible).
    pub fn soft_delete_by_id(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE messages SET retention_state = 'deleted' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// Permanently remove a message and its attachment records from local storage.
    pub fn hard_delete_by_id(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM attachments WHERE message_id = ?1", params![id])?;
        conn.execute("DELETE FROM messages WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn mark_message_read(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("UPDATE messages SET is_read = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_message_folder(&self, id: &str, folder: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE messages SET folder = ?1 WHERE id = ?2",
            params![folder, id],
        )?;
        Ok(())
    }

    pub fn insert_attachment(&self, msg_id: &str, att: &Attachment) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT OR IGNORE INTO attachments(id, message_id, filename, mime_type, size_bytes, local_path, checksum, downloaded)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                att.id, msg_id, att.filename, att.mime_type,
                att.size_bytes, att.local_path, att.checksum, att.downloaded as i64
            ],
        )?;
        Ok(())
    }

    pub fn get_attachment_by_id(&self, id: &str) -> AppResult<Option<Attachment>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, message_id, filename, mime_type, size_bytes, local_path, checksum, downloaded
             FROM attachments WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Attachment {
                id: row.get(0)?,
                message_id: row.get(1)?,
                filename: row.get(2)?,
                mime_type: row.get(3)?,
                size_bytes: row.get(4)?,
                local_path: row.get(5)?,
                checksum: row.get(6)?,
                downloaded: row.get::<_, i64>(7)? != 0,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn get_attachments_for_message(&self, msg_id: &str) -> AppResult<Vec<Attachment>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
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

fn row_to_message(row: &rusqlite::Row) -> rusqlite::Result<Message> {
    let to_addrs_str: String = row.get(7)?;
    let cc_addrs_str: String = row.get(8)?;
    Ok(Message {
        id: row.get(0)?,
        account_id: row.get(1)?,
        provider: row.get(2)?,
        provider_msg_id: row.get(3)?,
        conversation_id: row.get(4)?,
        folder: row.get(5)?,
        from_addr: row.get(6)?,
        to_addrs: serde_json::from_str(&to_addrs_str).unwrap_or_default(),
        cc_addrs: serde_json::from_str(&cc_addrs_str).unwrap_or_default(),
        subject: row.get(9)?,
        date_sent: row.get(10)?,
        date_received: row.get(11)?,
        classification: row.get(12)?,
        urgency: row.get(13)?,
        action_needed: row.get::<_, i64>(14)? != 0,
        retention_state: row.get(15)?,
        eml_path: row.get(16)?,
        content_hash: row.get(17)?,
        is_read: row.get::<_, i64>(18)? != 0,
        has_attachments: row.get::<_, i64>(19)? != 0,
    })
}
