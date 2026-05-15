pub mod gmail;
pub mod imap;
pub mod microsoft;
pub mod traits;

pub use traits::MailProvider;

use std::sync::Arc;

use crate::error::{AppError, AppResult};

/// Resolve a provider implementation by name.
pub fn get_provider(provider: &str) -> AppResult<Arc<dyn MailProvider>> {
    match provider {
        "gmail" => Ok(Arc::new(gmail::GmailProvider::new())),
        "microsoft" => Ok(Arc::new(microsoft::MicrosoftProvider::new())),
        "imap" => Ok(Arc::new(imap::ImapProvider::new())),
        other => Err(AppError::Provider {
            provider: other.into(),
            message: "unknown provider".into(),
        }),
    }
}
