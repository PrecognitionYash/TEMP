//! LOCKED CONTRACT: Defines the seams between engine, capture backends, and encoders.
//! Requires explicit approval before modification.

use std::path::PathBuf;
use std::sync::Arc;

use ringbuf::HeapProd;

use crate::core::models::{
    AudioDevice, AudioFormat, RecorderError, StreamSpec, TelemetryFrame,
};

/// Engine-supplied callback for throttled (~20 Hz) metering updates.
pub type TelemetrySink = Arc<dyn Fn(TelemetryFrame) + Send + Sync + 'static>;

/// Destination selected by the engine according to `CaptureBackend::prefers_direct_file`.
pub enum CaptureTarget {
    /// Desktop path: real-time callback pushes interleaved `f32` samples into a lock-free SPSC ring buffer.
    RingBuffer(HeapProd<f32>),
    /// Mobile path: native plugin writes WAV straight to `path` (avoids copying PCM across JNI/IPC).
    DirectFile {
        path: PathBuf,
        format: AudioFormat,
        on_telemetry: TelemetrySink,
    },
}

/// Statistics returned by a direct-file backend when stopping capture.
#[derive(Debug, Clone, Copy, Default)]
pub struct CaptureSummary {
    pub duration_ms: u64,
    pub dropped_samples: u64,
}

/// Platform audio input adapter implemented by desktop (`cpal`) and Android (`AudioRecord` plugin).
pub trait CaptureBackend: Send {
    fn list_devices(&self) -> Result<Vec<AudioDevice>, RecorderError>;
    fn probe_stream(&self, device_id: Option<&str>) -> Result<StreamSpec, RecorderError>;

    /// Returns true when the backend writes PCM directly to disk instead of feeding the Rust ring buffer.
    fn prefers_direct_file(&self) -> bool {
        false
    }

    fn start(
        &mut self,
        device_id: Option<&str>,
        target: CaptureTarget,
    ) -> Result<StreamSpec, RecorderError>;

    fn stop(&mut self) -> Result<CaptureSummary, RecorderError>;
}

/// Streaming uncompressed audio encoder owned by the engine's writer thread.
pub trait AudioEncoder: Send {
    fn write_samples(&mut self, samples: &[f32]) -> Result<(), RecorderError>;
    fn finalize(self: Box<Self>) -> Result<(), RecorderError>;
}
