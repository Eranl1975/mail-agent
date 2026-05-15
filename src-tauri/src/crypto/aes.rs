/// AES-256-GCM authenticated encryption for file-level secrets.
/// The database itself is encrypted via SQLCipher; this is for individual blobs
/// (export archives, cached transcripts, etc.).
use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng},
    Aes256Gcm, Key, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

/// Encrypt `plaintext` with `key_b64` (base64-encoded 32-byte key).
/// Returns `nonce_b64:ciphertext_b64`.
pub fn encrypt(plaintext: &[u8], key_b64: &str) -> AppResult<String> {
    let key_bytes = B64
        .decode(key_b64)
        .map_err(|e| AppError::Encryption(format!("key decode: {e}")))?;
    if key_bytes.len() != 32 {
        return Err(AppError::Encryption("key must be 32 bytes".into()));
    }
    let key = Key::<Aes256Gcm>::from_slice(&key_bytes);
    let cipher = Aes256Gcm::new(key);
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|e| AppError::Encryption(e.to_string()))?;
    Ok(format!("{}:{}", B64.encode(nonce), B64.encode(ciphertext)))
}

/// Decrypt a value produced by `encrypt`.
pub fn decrypt(token: &str, key_b64: &str) -> AppResult<Zeroizing<Vec<u8>>> {
    let (nonce_b64, ct_b64) = token
        .split_once(':')
        .ok_or_else(|| AppError::Decryption("invalid token format".into()))?;

    let key_bytes = B64
        .decode(key_b64)
        .map_err(|e| AppError::Decryption(format!("key decode: {e}")))?;
    if key_bytes.len() != 32 {
        return Err(AppError::Decryption("key must be 32 bytes".into()));
    }
    let key = Key::<Aes256Gcm>::from_slice(&key_bytes);
    let cipher = Aes256Gcm::new(key);

    let nonce_bytes = B64
        .decode(nonce_b64)
        .map_err(|e| AppError::Decryption(format!("nonce decode: {e}")))?;
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ct = B64
        .decode(ct_b64)
        .map_err(|e| AppError::Decryption(format!("ciphertext decode: {e}")))?;

    let plaintext = cipher
        .decrypt(nonce, ct.as_slice())
        .map_err(|_| AppError::Decryption("authentication tag mismatch".into()))?;

    Ok(Zeroizing::new(plaintext))
}

/// Generate a random 32-byte key, returned as base64.
pub fn generate_key() -> String {
    let key = Aes256Gcm::generate_key(&mut OsRng);
    B64.encode(key)
}

/// Compute SHA-256 hex digest of data (used for content hashing / checksums).
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}
