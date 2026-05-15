/// IPC commands for export and backup.
use serde::Deserialize;
use tauri::State;

use crate::storage::db::Database;

#[derive(Debug, Deserialize)]
pub struct ExportRequest {
    pub account_id: Option<String>,
    pub folder: Option<String>,
    /// Export path (validated for traversal before use)
    pub output_path: String,
    /// Encrypt output bundle (required by default)
    pub encrypt: bool,
}

#[tauri::command]
pub async fn export_messages(
    req: ExportRequest,
    _db: State<'_, Database>,
) -> Result<String, String> {
    // Policy: ExportData — requires human approval
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::ExportData,
        triggered_by_ai: false,
        user_approved: true, // comes from explicit UI action
    })
    .map_err(|e| e.to_string())?;

    // TODO(P0):
    // 1. Canonical path check to prevent traversal
    // 2. Query messages/attachments from DB
    // 3. Copy .eml files + attachments into temp dir
    // 4. If encrypt=true, encrypt with AES-256-GCM, prompt user for export password
    // 5. Write manifest + checksums
    // 6. Audit: export_created
    let _ = req;
    Err("export_messages not yet implemented".into())
}
