/// Per-action authorization middleware.
/// Every irreversible or external action must be checked here before execution.
/// Human-in-the-loop enforcement: certain actions require an explicit user approval token.
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Every action that can be authorized or denied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    // Reversible local actions (auto-approved)
    ReadMessage,
    ListMessages,
    ClassifyMessage,

    // Semi-reversible (require soft confirmation)
    MoveMessage,
    ArchiveMessage,
    DeleteMessageSoft,

    // Irreversible / external (require human approval)
    SendEmail,
    DeleteMessageHard,
    ExportData,
    CloudUpload,
    TokenRevoke,
    WipeAccount,
}

impl Action {
    /// Returns `true` if this action always requires explicit human approval.
    pub fn requires_human_approval(&self) -> bool {
        matches!(
            self,
            Action::SendEmail
                | Action::DeleteMessageHard
                | Action::ExportData
                | Action::CloudUpload
                | Action::TokenRevoke
                | Action::WipeAccount
        )
    }

    /// Returns `true` if this action is blocked from AI-autonomous execution
    /// (prompt injection protection: AI content must never trigger these).
    pub fn blocked_from_ai_trigger(&self) -> bool {
        matches!(
            self,
            Action::SendEmail
                | Action::DeleteMessageHard
                | Action::DeleteMessageSoft
                | Action::MoveMessage
                | Action::ArchiveMessage
                | Action::ExportData
                | Action::CloudUpload
                | Action::TokenRevoke
                | Action::WipeAccount
        )
    }
}

/// Context passed into the policy engine for each authorization check.
pub struct AuthContext {
    pub action: Action,
    /// Was this action triggered by AI-processed content (e.g. classified body, AI draft)?
    pub triggered_by_ai: bool,
    /// Has the user provided an explicit approval token for this action in this session?
    pub user_approved: bool,
}

pub struct PolicyEngine;

impl PolicyEngine {
    /// Check whether the action is permitted.
    /// Returns `Ok(())` if allowed, `Err(AppError::PolicyDenied)` or `Err(AppError::ConsentRequired)` if not.
    pub fn authorize(ctx: &AuthContext) -> AppResult<()> {
        // Block AI-triggered irreversible actions (prompt injection protection)
        if ctx.triggered_by_ai && ctx.action.blocked_from_ai_trigger() {
            return Err(AppError::PolicyDenied {
                action: format!("{:?} cannot be triggered by AI content", ctx.action),
            });
        }

        // Human-in-the-loop: require explicit approval token
        if ctx.action.requires_human_approval() && !ctx.user_approved {
            return Err(AppError::PolicyDenied {
                action: format!(
                    "{:?} requires explicit user approval before execution",
                    ctx.action
                ),
            });
        }

        Ok(())
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn ai(action: Action) -> AuthContext {
        AuthContext {
            action,
            triggered_by_ai: true,
            user_approved: true,
        }
    }

    fn user(action: Action, approved: bool) -> AuthContext {
        AuthContext {
            action,
            triggered_by_ai: false,
            user_approved: approved,
        }
    }

    // ── Prompt injection protection (AI cannot trigger irreversible actions) ──

    #[test]
    fn ai_cannot_send_email() {
        assert!(PolicyEngine::authorize(&ai(Action::SendEmail)).is_err());
    }

    #[test]
    fn ai_cannot_delete_hard() {
        assert!(PolicyEngine::authorize(&ai(Action::DeleteMessageHard)).is_err());
    }

    #[test]
    fn ai_cannot_delete_soft() {
        assert!(PolicyEngine::authorize(&ai(Action::DeleteMessageSoft)).is_err());
    }

    #[test]
    fn ai_cannot_move_message() {
        assert!(PolicyEngine::authorize(&ai(Action::MoveMessage)).is_err());
    }

    #[test]
    fn ai_cannot_archive_message() {
        assert!(PolicyEngine::authorize(&ai(Action::ArchiveMessage)).is_err());
    }

    #[test]
    fn ai_cannot_export_data() {
        assert!(PolicyEngine::authorize(&ai(Action::ExportData)).is_err());
    }

    #[test]
    fn ai_cannot_upload_to_cloud() {
        assert!(PolicyEngine::authorize(&ai(Action::CloudUpload)).is_err());
    }

    #[test]
    fn ai_cannot_revoke_token() {
        assert!(PolicyEngine::authorize(&ai(Action::TokenRevoke)).is_err());
    }

    #[test]
    fn ai_cannot_wipe_account() {
        assert!(PolicyEngine::authorize(&ai(Action::WipeAccount)).is_err());
    }

    // ── AI is allowed to trigger read-only actions ─────────────────────────────

    #[test]
    fn ai_can_read_message() {
        assert!(PolicyEngine::authorize(&ai(Action::ReadMessage)).is_ok());
    }

    #[test]
    fn ai_can_list_messages() {
        assert!(PolicyEngine::authorize(&ai(Action::ListMessages)).is_ok());
    }

    #[test]
    fn ai_can_classify_message() {
        assert!(PolicyEngine::authorize(&ai(Action::ClassifyMessage)).is_ok());
    }

    // ── Human approval gate ────────────────────────────────────────────────────

    #[test]
    fn export_denied_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::ExportData, false)).is_err());
    }

    #[test]
    fn export_allowed_with_approval() {
        assert!(PolicyEngine::authorize(&user(Action::ExportData, true)).is_ok());
    }

    #[test]
    fn send_denied_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::SendEmail, false)).is_err());
    }

    #[test]
    fn send_allowed_with_approval() {
        assert!(PolicyEngine::authorize(&user(Action::SendEmail, true)).is_ok());
    }

    #[test]
    fn wipe_denied_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::WipeAccount, false)).is_err());
    }

    #[test]
    fn token_revoke_denied_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::TokenRevoke, false)).is_err());
    }

    // ── Semi-reversible actions do not need explicit approval ─────────────────

    #[test]
    fn move_allowed_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::MoveMessage, false)).is_ok());
    }

    #[test]
    fn archive_allowed_without_approval() {
        assert!(PolicyEngine::authorize(&user(Action::ArchiveMessage, false)).is_ok());
    }
}
