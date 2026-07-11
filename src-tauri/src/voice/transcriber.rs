/// Local transcription via Whisper.cpp bindings (feature-gated).
/// Cloud ASR is NEVER called without an explicit, recorded consent.
///
/// Default: local Whisper only.
/// The `whisper` cargo feature enables whisper-rs bindings.
/// Without the feature, `transcribe()` returns an error explaining ASR is not compiled in.
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::voice::recorder::AudioBuffer;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcript {
    /// Raw transcript text. Treated as UNTRUSTED data for all downstream uses.
    pub text: Zeroizing<String>,
    /// Language detected by ASR
    pub language: Option<String>,
    /// ASR backend used ("whisper-local" | "riva-local" | "cloud:<provider>")
    pub backend: String,
    /// Whether a consent record exists for this transcription
    pub consent_ref: Option<String>,
}

pub struct Transcriber;

impl Transcriber {
    pub fn new() -> Self {
        Transcriber
    }

    /// Transcribe `buffer` using the configured backend.
    /// Returns `Err` if no backend is available or consent is missing for cloud.
    pub fn transcribe(&self, buffer: &AudioBuffer) -> AppResult<Transcript> {
        #[cfg(feature = "whisper")]
        {
            return self.transcribe_local_whisper(buffer);
        }

        #[cfg(not(feature = "whisper"))]
        {
            let _ = buffer;
            Err(AppError::Transcription(
                "Local ASR not compiled in. Build with --features whisper, or enable cloud ASR with explicit consent.".into(),
            ))
        }
    }

    #[cfg(feature = "whisper")]
    fn transcribe_local_whisper(&self, buffer: &AudioBuffer) -> AppResult<Transcript> {
        // TODO(whisper feature): Use whisper-rs to run inference locally.
        // The model file path is read from settings; never from user-provided input.
        // Audio samples are passed directly; no temp files written to disk.
        let _ = buffer;
        Err(AppError::Transcription(
            "whisper-rs integration not yet implemented".into(),
        ))
    }
}

impl Default for Transcriber {
    fn default() -> Self {
        Self::new()
    }
}
