/// SQLCipher database init and migration runner.
/// The encryption key is retrieved from the OS secret store and never held longer than needed.
use rusqlite::{params, Connection};
use std::path::PathBuf;
use tracing::info;

use crate::error::{AppError, AppResult};
use crate::secrets::SecretStore;
use crate::storage::schema::MIGRATIONS;

pub struct Database {
    pub conn: Connection,
}

impl Database {
    /// Open (or create) the encrypted SQLite database.
    /// The key is derived from the OS keychain; if missing, a new one is generated and stored.
    pub fn open(db_path: PathBuf) -> AppResult<Self> {
        // Retrieve or generate the database encryption key
        let key = match SecretStore::get(SecretStore::db_key_key())? {
            Some(k) => k,
            None => {
                let new_key = crate::crypto::aes::generate_key();
                SecretStore::set(SecretStore::db_key_key(), &new_key)?;
                zeroize::Zeroizing::new(new_key)
            }
        };

        let conn = Connection::open(&db_path)
            .map_err(|e| AppError::Database(format!("open: {e}")))?;

        // Apply SQLCipher key (PRAGMA key must be the first operation)
        conn.execute_batch(&format!("PRAGMA key = '{}';", key.as_str()))
            .map_err(|e| AppError::Database(format!("cipher key: {e}")))?;

        // SQLCipher-specific settings
        conn.execute_batch(
            "PRAGMA cipher_page_size = 4096;
             PRAGMA kdf_iter = 256000;
             PRAGMA cipher_hmac_algorithm = HMAC_SHA512;
             PRAGMA cipher_kdf_algorithm = PBKDF2_HMAC_SHA512;",
        )
        .map_err(|e| AppError::Database(format!("cipher config: {e}")))?;

        let db = Database { conn };
        db.run_migrations()?;
        Ok(db)
    }

    /// Run pending migrations in order.
    fn run_migrations(&self) -> AppResult<()> {
        // Ensure the migration tracking table exists first
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    id TEXT PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
                );",
            )
            .map_err(|e| AppError::Migration(format!("create tracking table: {e}")))?;

        for (migration_id, sql) in MIGRATIONS {
            let already_applied: bool = self
                .conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM schema_migrations WHERE id = ?1",
                    params![migration_id],
                    |row| row.get(0),
                )
                .map_err(|e| AppError::Migration(format!("check {migration_id}: {e}")))?;

            if !already_applied {
                info!("Applying migration: {migration_id}");
                self.conn
                    .execute_batch(sql)
                    .map_err(|e| AppError::Migration(format!("apply {migration_id}: {e}")))?;

                self.conn
                    .execute(
                        "INSERT INTO schema_migrations(id) VALUES (?1)",
                        params![migration_id],
                    )
                    .map_err(|e| AppError::Migration(format!("record {migration_id}: {e}")))?;
            }
        }
        Ok(())
    }
}
