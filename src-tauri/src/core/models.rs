//! Shared IPC & domain models (1-to-1 mirror of `src/api/types.ts`).

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Supported uncompressed Linear PCM output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFormat {
    WavF32,
    WavI24,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSpec {
    pub device_id: String,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub platform: String,
    /// True when the OS confirms an unprocessed / raw microphone path (false on Android fallback).
    pub raw_mode_granted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingConfig {
    pub device_id: Option<String>,
    pub output_dir: String,
    pub format: AudioFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSession {
    pub wav_path: String,
    pub spec: StreamSpec,
    pub format: AudioFormat,
}

/// Compact ~20 Hz payload sent over `tauri::ipc::Channel`; never carries raw PCM.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryFrame {
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub elapsed_ms: u64,
    pub clipped: bool,
    pub dropped_samples: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopResult {
    pub wav_path: String,
    pub duration_ms: u64,
    pub dropped_samples: u64,
}

#[derive(Debug, Clone, Error, Serialize, Deserialize)]
pub enum RecorderError {
    #[error("Recording is already active")]
    AlreadyRecording,
    #[error("No active recording")]
    NotRecording,
    #[error("No audio input device available")]
    NoInputDevice,
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    #[error("Audio backend error: {0}")]
    Backend(String),
    #[error("Encoder error: {0}")]
    Encoder(String),
    #[error("I/O error: {0}")]
    Io(String),
}
