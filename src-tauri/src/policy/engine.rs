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
