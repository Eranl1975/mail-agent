/// SQLCipher database init and migration runner.
/// The encryption key is retrieved from the OS secret store and never held longer than needed.
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;
use tracing::info;

use crate::error::{AppError, AppResult};
use crate::secrets::SecretStore;
use crate::storage::schema::MIGRATIONS;

pub struct Database {
    conn: Mutex<Connection>,
}

// Tauri requires managed state to be Send + Sync.
// Connection is !Sync due to RefCell; Mutex<Connection> makes it thread-safe.
unsafe impl Send for Database {}
unsafe impl Sync for Database {}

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

        let conn =
            Connection::open(&db_path).map_err(|e| AppError::Database(format!("open: {e}")))?;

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

        let db = Database {
            conn: Mutex::new(conn),
        };
        db.run_migrations()?;
        Ok(db)
    }

    /// Unencrypted in-memory database with the real schema, for tests.
    #[cfg(test)]
    pub fn open_in_memory() -> Self {
        let db = Database {
            conn: Mutex::new(Connection::open_in_memory().unwrap()),
        };
        db.run_migrations().unwrap();
        db
    }

    /// Acquire the connection lock (panics on poison — indicates prior panic in DB code).
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap()
    }

    /// Run pending migrations in order.
    fn run_migrations(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();

        // Ensure the migration tracking table exists first
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                    id TEXT PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
                );",
        )
        .map_err(|e| AppError::Migration(format!("create tracking table: {e}")))?;

        for (migration_id, sql) in MIGRATIONS {
            let already_applied: bool = conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM schema_migrations WHERE id = ?1",
                    params![migration_id],
                    |row| row.get(0),
                )
                .map_err(|e| AppError::Migration(format!("check {migration_id}: {e}")))?;

            if !already_applied {
                info!("Applying migration: {migration_id}");
                conn.execute_batch(sql)
                    .map_err(|e| AppError::Migration(format!("apply {migration_id}: {e}")))?;

                conn.execute(
                    "INSERT INTO schema_migrations(id) VALUES (?1)",
                    params![migration_id],
                )
                .map_err(|e| AppError::Migration(format!("record {migration_id}: {e}")))?;
            }
        }
        Ok(())
    }
}
