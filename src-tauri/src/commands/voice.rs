/// IPC commands for voice recording and transcript-to-draft flow.
/// Flow: record → transcribe → edit transcript → generate draft → user approves → send
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::storage::db::Database;

#[derive(Debug, Serialize)]
pub struct TranscriptResponse {
    pub transcript_id: String,
    pub text: String,
    pub backend: String,
    pub consent_ref: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DraftResponse {
    pub draft_id: String,
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    /// true if AI modified the text beyond the raw transcript
    pub ai_modified: bool,
}

#[tauri::command]
pub async fn start_recording(_db: State<'_, Database>) -> Result<(), String> {
    // TODO(P0): Initialize VoiceRecorder, start capture
    // Audit: voice_recording_started
    Err("start_recording not yet implemented".into())
}

#[tauri::command]
pub async fn stop_recording(_db: State<'_, Database>) -> Result<TranscriptResponse, String> {
    // TODO(P0):
    // 1. Stop VoiceRecorder, get AudioBuffer
    // 2. Zeroize buffer after transcription
    // 3. Run Transcriber::transcribe()
    // 4. Store transcript_id in session (not persisted by default)
    // 5. Audit: transcription_completed
    Err("stop_recording not yet implemented".into())
}

#[derive(Debug, Deserialize)]
pub struct GenerateDraftRequest {
    pub transcript_id: String,
    pub edited_transcript: String, // user may have edited the raw transcript
    pub in_reply_to_message_id: Option<String>,
}

#[tauri::command]
pub async fn generate_draft(
    req: GenerateDraftRequest,
    _db: State<'_, Database>,
) -> Result<DraftResponse, String> {
    // TODO(P0): Build draft from edited_transcript (local text formatting, no cloud AI by default)
    // Audit: draft_generated
    // If AI is used: wrap transcript in clear delimiters, sanitize, check policy
    let _ = req;
    Err("generate_draft not yet implemented".into())
}

#[derive(Debug, Deserialize)]
pub struct ApproveSendRequest {
    pub draft_id: String,
    pub final_from: String,
    pub final_to: Vec<String>,
    pub final_cc: Vec<String>,
    pub final_subject: String,
    pub final_body: String,
    /// User explicitly confirmed send (must be true, else rejected)
    pub user_confirmed: bool,
}

#[tauri::command]
pub async fn approve_and_send(
    req: ApproveSendRequest,
    _db: State<'_, Database>,
) -> Result<String, String> {
    // Policy: SendEmail — requires human approval, blocked from AI trigger
    use crate::policy::engine::{Action, AuthContext, PolicyEngine};
    PolicyEngine::authorize(&AuthContext {
        action: Action::SendEmail,
        triggered_by_ai: false,
        user_approved: req.user_confirmed,
    })
    .map_err(|e| e.to_string())?;

    // TODO(P0): Call provider.send_message(), audit: send_approved → send_succeeded
    let _ = req;
    Err("approve_and_send not yet implemented".into())
}
