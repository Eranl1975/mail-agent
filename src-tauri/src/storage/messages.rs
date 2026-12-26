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

/// What one sync found to be gone.
#[derive(Default)]
pub struct Removals<'a> {
    pub deleted: &'a [String],
    pub left_inbox: &'a [String],
    /// The sync listed the whole inbox, so any other inbox message is gone too
    pub all_except_added: bool,
}

// Set by a sync, unlike 'deleted', which is the user's own choice in this app.
// A removed message that returns to the inbox is active again; a deleted one is not.
const MARK_REMOVED: &str = "UPDATE messages SET retention_state = 'removed'
     WHERE account_id = ?1 AND retention_state != 'deleted'";

impl Database {
    /// Store one sync result: new messages, removals and the next cursor.
    ///
    /// All of it is one transaction. If anything fails nothing is stored and the
    /// cursor stays where it was, so the next sync fetches the same changes again.
    /// Returns the local IDs of `added`, in order.
    pub fn apply_sync(
        &self,
        account_id: &str,
        added: &[NewMessage],
        removals: &Removals<'_>,
        next_cursor: Option<&str>,
    ) -> AppResult<Vec<String>> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let ids = added
            .iter()
            .map(|msg| upsert_message(&tx, msg))
            .collect::<AppResult<Vec<_>>>()?;
        for provider_msg_id in removals.deleted {
            tx.execute(
                &format!("{MARK_REMOVED} AND provider_msg_id = ?2"),
                params![account_id, provider_msg_id],
            )?;
        }
        // Messages that were moved to another folder in this app stay visible there
        for provider_msg_id in removals.left_inbox {
            tx.execute(
                &format!("{MARK_REMOVED} AND provider_msg_id = ?2 AND lower(folder) = 'inbox'"),
                params![account_id, provider_msg_id],
            )?;
        }
        if removals.all_except_added {
            let present: Vec<&str> = added.iter().map(|m| m.provider_msg_id.as_str()).collect();
            tx.execute(
                &format!(
                    "{MARK_REMOVED} AND lower(folder) = 'inbox'
                     AND provider_msg_id NOT IN (SELECT value FROM json_each(?2))"
                ),
                params![
                    account_id,
                    serde_json::to_string(&present).unwrap_or_default()
                ],
            )?;
        }
        if let Some(cursor) = next_cursor {
            let state = serde_json::json!({ "cursor": cursor }).to_string();
            tx.execute(
                "UPDATE accounts SET sync_state = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
                params![state, account_id],
            )?;
        }
        tx.commit()?;
        Ok(ids)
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
        let mut conditions: Vec<String> =
            vec!["retention_state NOT IN ('deleted', 'removed')".to_owned()];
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
            conditions
                .push("(from_addr LIKE ? ESCAPE '\\' OR subject LIKE ? ESCAPE '\\')".to_owned());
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

fn upsert_message(conn: &rusqlite::Connection, msg: &NewMessage) -> AppResult<String> {
    let id = Uuid::new_v4().to_string();
    let to_json = serde_json::to_string(&msg.to_addrs).unwrap_or_default();
    let cc_json = serde_json::to_string(&msg.cc_addrs).unwrap_or_default();

    conn.execute(
        "INSERT INTO messages(id, account_id, provider, provider_msg_id, conversation_id, folder, from_addr, to_addrs, cc_addrs, subject, date_sent, date_received)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(account_id, provider_msg_id) DO UPDATE SET
           folder = excluded.folder,
           retention_state = CASE retention_state
             WHEN 'removed' THEN 'active' ELSE retention_state END,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::accounts::NewAccount;

    fn account(db: &Database, alias: &str) -> String {
        db.insert_account(&NewAccount {
            provider: "imap".into(),
            alias: alias.into(),
            credential_ref: "test".into(),
        })
        .unwrap()
        .id
    }

    fn message(account_id: &str, uid: &str) -> NewMessage {
        NewMessage {
            account_id: account_id.into(),
            provider: "imap".into(),
            provider_msg_id: uid.into(),
            conversation_id: None,
            folder: "inbox".into(),
            from_addr: String::new(),
            to_addrs: vec![],
            cc_addrs: vec![],
            subject: format!("subject {uid}"),
            date_sent: None,
            date_received: String::new(),
        }
    }

    fn cursor(db: &Database, id: &str) -> Option<String> {
        let state = db.get_account(id).unwrap().unwrap().sync_state;
        state["cursor"].as_str().map(str::to_owned)
    }

    fn count(db: &Database) -> i64 {
        db.lock()
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE retention_state = 'active'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn deleted(ids: &[String]) -> Removals<'_> {
        Removals {
            deleted: ids,
            ..Default::default()
        }
    }

    fn visible(db: &Database) -> Vec<String> {
        let conn = db.lock();
        let mut q = conn
            .prepare(
                "SELECT provider_msg_id FROM messages WHERE retention_state = 'active' ORDER BY 1",
            )
            .unwrap();
        let rows = q.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    #[test]
    fn a_full_sync_removes_what_is_gone_from_the_inbox_only() {
        let db = Database::open_in_memory();
        let (a, b) = (account(&db, "a"), account(&db, "b"));
        let batch = ["1", "2", "3"].map(|id| message(&a, id));
        let ids = db
            .apply_sync(&a, &batch, &Removals::default(), Some("1"))
            .unwrap();
        db.apply_sync(&b, &[message(&b, "9")], &Removals::default(), Some("1"))
            .unwrap();
        db.update_message_folder(&ids[1], "Work").unwrap();
        let full = Removals {
            all_except_added: true,
            ..Default::default()
        };
        db.apply_sync(&a, &[message(&a, "3")], &full, Some("2"))
            .unwrap();
        assert_eq!(visible(&db), ["2", "3", "9"]);
        db.apply_sync(&a, &[], &full, Some("3")).unwrap();
        assert_eq!(visible(&db), ["2", "9"]);
    }

    #[test]
    fn a_message_that_returns_is_visible_unless_the_user_deleted_it() {
        let db = Database::open_in_memory();
        let acc = account(&db, "a");
        let batch = ["1", "2", "3"].map(|id| message(&acc, id));
        let ids = db
            .apply_sync(&acc, &batch, &Removals::default(), None)
            .unwrap();
        db.soft_delete_by_id(&ids[1]).unwrap();
        db.update_message_folder(&ids[2], "Work").unwrap();
        let out = ["1".into(), "2".into(), "3".into()];
        let left = Removals {
            left_inbox: &out,
            ..Default::default()
        };
        db.apply_sync(&acc, &[], &left, None).unwrap();
        assert_eq!(visible(&db), ["3"]);
        db.apply_sync(&acc, &batch[..2], &Removals::default(), None)
            .unwrap();
        assert_eq!(visible(&db), ["1", "3"]);
    }

    #[test]
    fn sync_result_and_cursor_are_stored_together() {
        let db = Database::open_in_memory();
        let acc = account(&db, "a");
        let ids = db
            .apply_sync(
                &acc,
                &[message(&acc, "1"), message(&acc, "2")],
                &Removals::default(),
                Some("2"),
            )
            .unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(cursor(&db, &acc).as_deref(), Some("2"));
        db.apply_sync(&acc, &[], &deleted(&["1".into()]), Some("3"))
            .unwrap();
        assert_eq!((count(&db), cursor(&db, &acc).as_deref()), (1, Some("3")));
    }

    #[test]
    fn a_failed_message_keeps_the_old_cursor_and_can_be_retried() {
        let db = Database::open_in_memory();
        let acc = account(&db, "a");
        db.apply_sync(&acc, &[], &Removals::default(), Some("10"))
            .unwrap();
        db.lock()
            .execute_batch(
                "CREATE TRIGGER fail BEFORE INSERT ON messages WHEN NEW.provider_msg_id = '12'
                 BEGIN SELECT RAISE(ABORT, 'simulated'); END;",
            )
            .unwrap();
        let batch = [message(&acc, "11"), message(&acc, "12")];
        assert!(db
            .apply_sync(&acc, &batch, &Removals::default(), Some("12"))
            .is_err());
        assert_eq!((count(&db), cursor(&db, &acc).as_deref()), (0, Some("10")));

        db.lock().execute_batch("DROP TRIGGER fail").unwrap();
        db.apply_sync(&acc, &batch, &Removals::default(), Some("12"))
            .unwrap();
        assert_eq!((count(&db), cursor(&db, &acc).as_deref()), (2, Some("12")));
    }

    #[test]
    fn a_failed_removal_keeps_the_old_cursor() {
        let db = Database::open_in_memory();
        let acc = account(&db, "a");
        db.apply_sync(&acc, &[message(&acc, "1")], &Removals::default(), Some("1"))
            .unwrap();
        db.lock()
            .execute_batch(
                "CREATE TRIGGER fail BEFORE UPDATE OF retention_state ON messages
                 BEGIN SELECT RAISE(ABORT, 'simulated'); END;",
            )
            .unwrap();
        assert!(db
            .apply_sync(&acc, &[], &deleted(&["1".into()]), Some("2"))
            .is_err());
        assert_eq!(cursor(&db, &acc).as_deref(), Some("1"));
    }

    #[test]
    fn a_message_of_another_account_is_refused() {
        use crate::commands::messages::message_of_account;
        let db = Database::open_in_memory();
        let (a, b) = (account(&db, "a"), account(&db, "b"));
        // The same IMAP UID exists in both mailboxes
        let ida = db
            .apply_sync(&a, &[message(&a, "7")], &Removals::default(), None)
            .unwrap();
        let idb = db
            .apply_sync(&b, &[message(&b, "7")], &Removals::default(), None)
            .unwrap();
        assert!(message_of_account(&db, &a, &ida[0]).is_ok());
        let err = message_of_account(&db, &a, &idb[0]).unwrap_err();
        assert!(err.contains("does not belong"), "{err}");
    }
}
