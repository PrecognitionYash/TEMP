//! Android capture adapter delegating to `tauri-plugin-raw-audio` (Kotlin `AudioRecord`).

use std::sync::Arc;

use tauri::{AppHandle, Runtime};
use tauri_plugin_raw_audio::{RawAudioExt, StartPayload};

use crate::core::models::{
    AudioDevice, AudioFormat, RecorderError, StreamSpec, TelemetryFrame,
};
use crate::core::traits::{CaptureBackend, CaptureSummary, CaptureTarget};

pub struct AndroidPluginBackend<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> AndroidPluginBackend<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }
}

impl<R: Runtime> CaptureBackend for AndroidPluginBackend<R> {
    fn list_devices(&self) -> Result<Vec<AudioDevice>, RecorderError> {
        self.app
            .raw_audio()
            .list_devices()
            .map(|devices| {
                devices
                    .into_iter()
                    .map(|device| AudioDevice {
                        id: device.id,
                        name: device.name,
                        is_default: device.is_default,
                        sample_rate: device.sample_rate,
                        channels: device.channels,
                    })
                    .collect()
            })
            .map_err(RecorderError::Backend)
    }

    fn probe_stream(&self, _device_id: Option<&str>) -> Result<StreamSpec, RecorderError> {
        let spec = self
            .app
            .raw_audio()
            .probe_stream()
            .map_err(RecorderError::PermissionDenied)?;
        Ok(StreamSpec {
            device_id: spec.device_id,
            device_name: spec.device_name,
            sample_rate: spec.sample_rate,
            channels: spec.channels,
            platform: "android".to_string(),
            raw_mode_granted: spec.raw_mode_granted,
        })
    }

    /// Kotlin writes WAV directly on a native thread to avoid copying raw PCM across JNI/IPC.
    fn prefers_direct_file(&self) -> bool {
        true
    }

    fn start(
        &mut self,
        _device_id: Option<&str>,
        target: CaptureTarget,
    ) -> Result<StreamSpec, RecorderError> {
        let CaptureTarget::DirectFile {
            path,
            format,
            on_telemetry,
        } = target
        else {
            return Err(RecorderError::Backend("Android backend requires direct-file target".into()));
        };
        let fmt_str = match format {
            AudioFormat::WavF32 => "WavF32",
            AudioFormat::WavI24 => "WavI24",
        };
        let payload = StartPayload {
            output_path: path.to_string_lossy().to_string(),
            format: fmt_str.to_string(),
        };
        let sink = Arc::clone(&on_telemetry);
        let spec = self
            .app
            .raw_audio()
            .start_capture(payload, move |f| {
                sink(TelemetryFrame {
                    peak_dbfs: f.peak_dbfs,
                    rms_dbfs: f.rms_dbfs,
                    elapsed_ms: f.elapsed_ms,
                    clipped: f.clipped,
                    dropped_samples: f.dropped_samples,
                });
            })
            .map_err(RecorderError::Backend)?;
        Ok(StreamSpec {
            device_id: spec.device_id,
            device_name: spec.device_name,
            sample_rate: spec.sample_rate,
            channels: spec.channels,
            platform: "android".to_string(),
            raw_mode_granted: spec.raw_mode_granted,
        })
    }

    fn stop(&mut self) -> Result<CaptureSummary, RecorderError> {
        let stats = self
            .app
            .raw_audio()
            .stop_capture()
            .map_err(RecorderError::Backend)?;
        Ok(CaptureSummary {
            duration_ms: stats.duration_ms,
            dropped_samples: stats.dropped_samples,
        })
    }
}
