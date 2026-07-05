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
        let conn = self.lock();
        conn.execute(
                "INSERT INTO accounts(id, provider, alias, credential_ref) VALUES (?1, ?2, ?3, ?4)",
                params![id, req.provider, req.alias, req.credential_ref],
            )
            .map_err(AppError::from)?;
        drop(conn);
        self.get_account(&id)?
            .ok_or_else(|| AppError::Internal("account insert returned no row".into()))
    }

    pub fn get_account(&self, id: &str) -> AppResult<Option<Account>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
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
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, provider, alias, credential_ref, sync_state, enabled, created_at, updated_at
             FROM accounts ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| Ok(row_to_account(row)?))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    pub fn delete_account(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_sync_state(&self, id: &str, sync_state: &serde_json::Value) -> AppResult<()> {
        let state_str =
            serde_json::to_string(sync_state).map_err(|e| AppError::Internal(e.to_string()))?;
        let conn = self.lock();
        conn.execute(
            "UPDATE accounts SET sync_state = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
            params![state_str, id],
        )?;
        Ok(())
    }

    // ── Settings helpers ──────────────────────────────────────────────────────

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.lock();
        conn.query_row(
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
        let json_value =
            serde_json::to_string(value).map_err(|e| AppError::Internal(e.to_string()))?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            params![key, json_value],
        )?;
        Ok(())
    }

    // ── Classification rules ──────────────────────────────────────────────────

    /// Load all classification rules visible to an account:
    /// global rules (account_id IS NULL) plus account-specific rules, sorted by priority.
    pub fn list_classification_rules(
        &self,
        account_id: Option<&str>,
    ) -> AppResult<Vec<crate::classification::rules::Rule>> {
        use crate::classification::rules::{Rule, RuleType};

        type Row = (
            String,
            String,
            String,
            String,
            Option<String>,
            i64,
            u32,
            i64,
        );

        let conn = self.lock();

        // Use a helper closure to avoid E0597 borrow-checker limitations with if/else + collect
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Row> {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
            ))
        };

        let rows: Vec<Row> = if let Some(acc_id) = account_id {
            let mut stmt = conn.prepare(
                "SELECT id, rule_type, pattern, target_folder, urgency_override,
                        action_flag, priority, enabled
                 FROM classification_rules
                 WHERE account_id IS NULL OR account_id = ?1
                 ORDER BY priority ASC",
            )?;
            let mapped = stmt.query_map(params![acc_id], map_row)?;
            mapped.collect::<rusqlite::Result<Vec<Row>>>()?
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, rule_type, pattern, target_folder, urgency_override,
                        action_flag, priority, enabled
                 FROM classification_rules
                 WHERE account_id IS NULL
                 ORDER BY priority ASC",
            )?;
            let mapped = stmt.query_map([], map_row)?;
            mapped.collect::<rusqlite::Result<Vec<Row>>>()?
        };

        rows.into_iter()
            .map(
                |(
                    id,
                    rule_type_str,
                    pattern,
                    target_folder,
                    urgency_override,
                    action_flag,
                    priority,
                    enabled,
                )| {
                    let rule_type: RuleType =
                        serde_json::from_value(serde_json::Value::String(rule_type_str.clone()))
                            .map_err(|e| {
                                AppError::Internal(format!(
                                    "invalid rule_type '{rule_type_str}': {e}"
                                ))
                            })?;
                    Ok(Rule {
                        id,
                        rule_type,
                        pattern,
                        target_folder,
                        urgency_override,
                        action_flag: action_flag != 0,
                        priority,
                        enabled: enabled != 0,
                    })
                },
            )
            .collect()
    }
}

fn row_to_account(row: &rusqlite::Row) -> rusqlite::Result<Account> {
    let sync_state_str: String = row.get(4)?;
    let sync_state = serde_json::from_str(&sync_state_str)
        .unwrap_or(serde_json::Value::Object(Default::default()));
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
