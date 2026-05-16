/// CRUD operations for accounts and classification rules.
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::storage::db::Database;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub alias: String,
    pub credential_ref: String,
    pub sync_state: serde_json::Value,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NewAccount {
    pub provider: String, // gmail | microsoft | imap
    pub alias: String,
    pub credential_ref: String,
}

impl Database {
    pub fn insert_account(&self, req: &NewAccount) -> AppResult<Account> {
        let id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO accounts(id, provider, alias, credential_ref) VALUES (?1, ?2, ?3, ?4)",
                params![id, req.provider, req.alias, req.credential_ref],
            )
            .map_err(AppError::from)?;
        self.get_account(&id)?
            .ok_or_else(|| AppError::Internal("account insert returned no row".into()))
    }

    pub fn get_account(&self, id: &str) -> AppResult<Option<Account>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider, alias, credential_ref, sync_state, enabled, created_at, updated_at
             FROM accounts WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row_to_account(row)?))
        } else {
            Ok(None)
        }
    }

    pub fn list_accounts(&self) -> AppResult<Vec<Account>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider, alias, credential_ref, sync_state, enabled, created_at, updated_at
             FROM accounts ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| Ok(row_to_account(row)?))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    pub fn delete_account(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_sync_state(&self, id: &str, sync_state: &serde_json::Value) -> AppResult<()> {
        let state_str =
            serde_json::to_string(sync_state).map_err(|e| AppError::Internal(e.to_string()))?;
        self.conn.execute(
            "UPDATE accounts SET sync_state = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
            params![state_str, id],
        )?;
        Ok(())
    }

    // ── Settings helpers ──────────────────────────────────────────────────────

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| {
                // Values are JSON-encoded; unwrap JSON string or return raw
                serde_json::from_str::<String>(&v).ok().or(Some(v))
            })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let json_value = serde_json::to_string(value)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            params![key, json_value],
        )?;
        Ok(())
    }
}

fn row_to_account(row: &rusqlite::Row) -> rusqlite::Result<Account> {
    let sync_state_str: String = row.get(4)?;
    let sync_state =
        serde_json::from_str(&sync_state_str).unwrap_or(serde_json::Value::Object(Default::default()));
    Ok(Account {
        id: row.get(0)?,
        provider: row.get(1)?,
        alias: row.get(2)?,
        credential_ref: row.get(3)?,
        sync_state,
        enabled: row.get::<_, i64>(5)? != 0,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}
