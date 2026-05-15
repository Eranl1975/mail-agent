/// Audio capture stub.
/// Full implementation uses `cpal` for cross-platform audio input.
/// Recorded audio is held in memory only; never written to disk unencrypted.
/// Audio data is zeroized after transcription.
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecorderState {
    Idle,
    Recording,
    Stopped,
}

/// In-memory audio buffer. Zeroized on drop.
pub struct AudioBuffer {
    pub samples: Zeroizing<Vec<f32>>,
    pub sample_rate: u32,
    pub channels: u16,
}

pub struct VoiceRecorder {
    state: RecorderState,
}

impl VoiceRecorder {
    pub fn new() -> Self {
        VoiceRecorder {
            state: RecorderState::Idle,
        }
    }

    pub fn state(&self) -> &RecorderState {
        &self.state
    }

    /// Begin audio capture. Returns immediately; audio accumulates in background.
    pub fn start(&mut self) -> AppResult<()> {
        if self.state != RecorderState::Idle {
            return Err(AppError::VoiceRecorder("already recording".into()));
        }
        // TODO(P0): Initialize cpal input stream, accumulate PCM f32 samples
        self.state = RecorderState::Recording;
        Err(AppError::VoiceRecorder(
            "audio capture not yet implemented (cpal integration pending)".into(),
        ))
    }

    /// Stop capture and return the recorded buffer.
    pub fn stop(&mut self) -> AppResult<AudioBuffer> {
        if self.state != RecorderState::Recording {
            return Err(AppError::VoiceRecorder("not currently recording".into()));
        }
        // TODO(P0): Stop cpal stream, collect and return PCM buffer
        self.state = RecorderState::Stopped;
        Err(AppError::VoiceRecorder(
            "audio capture not yet implemented".into(),
        ))
    }
}

impl Default for VoiceRecorder {
    fn default() -> Self {
        Self::new()
    }
}
