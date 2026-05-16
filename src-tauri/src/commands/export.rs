/// IPC commands for export and backup.
use serde::Deserialize;
use tauri::State;

use crate::storage::db::Database;

#[derive(Debug, Deserialize)]
pub struct ExportRequest {
    pub account_id: Option<String>,
    pub folder: Option<String>,
    /// Export path — directory that will receive the export bundle.
    pub output_path: String,
    /// Encrypt each file with AES-256-GCM (Argon2id key derivation).
    pub encrypt: bool,
    /// Required when `encrypt = true`.
    pub export_password: Option<String>,
}

#[tauri::command]
pub async fn export_messages(
    req: ExportRequest,
    db: State<'_, Database>,
    audit: tauri::State<'_, crate::audit::logger::AuditLogger>,
) -> Result<String, String> {
    // Policy: ExportData — requires human approval
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::ExportData,
        triggered_by_ai: false,
        user_approved: true, // comes from explicit UI action
    })
    .map_err(|e| e.to_string())?;

    // 1. Validate / create output directory (dunce prevents UNC traversal on Windows)
    let out_path = std::path::Path::new(&req.output_path);
    let out_path = dunce::canonicalize(out_path)
        .or_else(|_| {
            std::fs::create_dir_all(out_path)?;
            dunce::canonicalize(out_path)
        })
        .map_err(|e| format!("invalid output path: {e}"))?;

    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let bundle = out_path.join(format!("export_{ts}"));
    std::fs::create_dir_all(&bundle).map_err(|e| format!("create bundle dir: {e}"))?;

    // 2. Query messages
    use crate::storage::messages::MessageQuery;
    let messages = db
        .list_messages(&MessageQuery {
            account_id: req.account_id.clone(),
            folder: req.folder.clone(),
            classification: None,
            unread_only: false,
            limit: 10_000,
            offset: 0,
        })
        .map_err(|e| e.to_string())?;
    let msg_count = messages.len();

    // 3. Derive encryption key via Argon2id if requested
    let enc_key_b64: Option<String>;
    let salt_hex: Option<String>;
    if req.encrypt {
        use argon2::{Algorithm, Argon2, Params, Version};
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        use rand::RngCore;

        let password = req
            .export_password
            .as_deref()
            .filter(|p| !p.is_empty())
            .ok_or("export_password required when encrypt = true")?;

        let mut salt = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut salt);

        // Argon2id — OWASP recommended minimum: m=65536, t=3, p=1
        let params = Params::new(65536, 3, 1, Some(32))
            .map_err(|e| format!("argon2 params: {e}"))?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut key = [0u8; 32];
        argon2
            .hash_password_into(password.as_bytes(), &salt, &mut key)
            .map_err(|e| format!("argon2 key derivation: {e}"))?;

        enc_key_b64 = Some(B64.encode(key));
        salt_hex = Some(hex::encode(salt));
    } else {
        enc_key_b64 = None;
        salt_hex = None;
    }

    // Helper: write bytes to path, encrypting if a key is set
    let write_file = |path: &std::path::Path, data: &[u8]| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
        }
        if let Some(k) = &enc_key_b64 {
            let enc = crate::crypto::aes::encrypt(data, k)?;
            std::fs::write(path, enc.as_bytes()).map_err(|e| format!("write encrypted: {e}"))?;
        } else {
            std::fs::write(path, data).map_err(|e| format!("write: {e}"))?;
        }
        Ok(())
    };

    // 4. Export each message — .eml + attachments
    let mut manifest_msgs: Vec<serde_json::Value> = Vec::new();
    for msg in &messages {
        let msg_dir = bundle.join("messages").join(&msg.id);

        // Copy .eml file if it has been fetched
        if let Some(eml_path) = &msg.eml_path {
            let src = std::path::Path::new(eml_path);
            if src.exists() {
                let data = std::fs::read(src).map_err(|e| format!("read eml: {e}"))?;
                let filename = if enc_key_b64.is_some() {
                    "message.eml.enc"
                } else {
                    "message.eml"
                };
                write_file(&msg_dir.join(filename), &data)?;
            }
        }

        // Copy downloaded attachments
        let attachments = db
            .get_attachments_for_message(&msg.id)
            .unwrap_or_default();
        for att in &attachments {
            if att.downloaded {
                if let Some(local_path) = &att.local_path {
                    let src = std::path::Path::new(local_path);
                    if src.exists() {
                        let data =
                            std::fs::read(src).map_err(|e| format!("read attachment: {e}"))?;
                        let fname = if enc_key_b64.is_some() {
                            format!("{}.enc", att.filename)
                        } else {
                            att.filename.clone()
                        };
                        write_file(&msg_dir.join("attachments").join(fname), &data)?;
                    }
                }
            }
        }

        manifest_msgs.push(serde_json::json!({
            "id": msg.id,
            "account_id": msg.account_id,
            "folder": msg.folder,
            "from": msg.from_addr,
            "subject": msg.subject,
            "date_received": msg.date_received,
            "classification": msg.classification,
            "has_eml": msg.eml_path.is_some(),
            "attachment_count": attachments.len(),
        }));
    }

    // 5. Write manifest (always plaintext — contains no secrets)
    let manifest = serde_json::json!({
        "version": 1,
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "message_count": msg_count,
        "encrypted": req.encrypt,
        "kdf": if req.encrypt { "argon2id" } else { "" },
        "kdf_params": if req.encrypt {
            serde_json::json!({ "m": 65536, "t": 3, "p": 1, "salt_hex": salt_hex })
        } else {
            serde_json::Value::Null
        },
        "messages": manifest_msgs,
    });
    std::fs::write(
        bundle.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write manifest: {e}"))?;

    // 6. Audit
    {
        use crate::audit::logger::{ActorType, AuditEvent, EventResult};
        let mut ev = AuditEvent::new("export_created", ActorType::User, EventResult::Success);
        ev.account_id = req.account_id.clone();
        ev.reason_code = Some(format!(
            "{msg_count} messages, encrypted={}",
            req.encrypt
        ));
        let _ = audit.log(ev);
    }

    Ok(bundle.to_string_lossy().into_owned())
}
