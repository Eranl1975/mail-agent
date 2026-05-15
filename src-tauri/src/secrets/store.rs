/// Wrapper around the OS credential store (Keychain / DPAPI / libsecret).
/// All tokens, refresh tokens, and encryption key references go through here.
/// No plaintext secrets are ever written to disk or logged.
use keyring::Entry;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

const SERVICE: &str = "app.mailAgent.desktop";

pub struct SecretStore;

impl SecretStore {
    /// Store a secret. The `key` is a stable, non-sensitive identifier (e.g. `"gmail:user@example.com:access_token"`).
    pub fn set(key: &str, secret: &str) -> AppResult<()> {
        let entry = Entry::new(SERVICE, key)?;
        entry.set_password(secret)?;
        Ok(())
    }

    /// Retrieve a secret. Returns `None` if not found.
    pub fn get(key: &str) -> AppResult<Option<Zeroizing<String>>> {
        let entry = Entry::new(SERVICE, key)?;
        match entry.get_password() {
            Ok(s) => Ok(Some(Zeroizing::new(s))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::SecretStore(e.to_string())),
        }
    }

    /// Delete a secret. Called on account disconnect / revoke.
    pub fn delete(key: &str) -> AppResult<()> {
        let entry = Entry::new(SERVICE, key)?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()), // already gone — idempotent
            Err(e) => Err(AppError::SecretStore(e.to_string())),
        }
    }

    /// Compose a canonical key for a provider token.
    /// Format: `<provider>:<account_id>:<token_type>`
    pub fn token_key(provider: &str, account_id: &str, token_type: &str) -> String {
        format!("{provider}:{account_id}:{token_type}")
    }

    /// Compose a canonical key for the DB encryption key reference.
    pub fn db_key_key() -> &'static str {
        "db:encryption:key"
    }

    /// Compose a canonical key for the audit log HMAC signing key.
    pub fn audit_hmac_key() -> &'static str {
        "audit:hmac:key"
    }
}
