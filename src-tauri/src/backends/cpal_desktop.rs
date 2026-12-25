//! Desktop capture adapter using `cpal` 0.18 at native hardware rate with lock-free ringbuf output.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Sample, SampleFormat, Stream, StreamConfig};
use ringbuf::traits::Producer;
use ringbuf::HeapProd;

use crate::core::models::{AudioDevice, RecorderError, StreamSpec};
use crate::core::traits::{CaptureBackend, CaptureSummary, CaptureTarget};

pub struct CpalDesktopBackend {
    active_stream: Option<Stream>,
    dropped_samples: Arc<AtomicU64>,
}

impl CpalDesktopBackend {
    pub fn new() -> Self {
        Self {
            active_stream: None,
            dropped_samples: Arc::new(AtomicU64::new(0)),
        }
    }

    fn resolve_device(&self, device_id: Option<&str>) -> Result<(Device, StreamSpec), RecorderError> {
        let host = cpal::default_host();
        let device = match device_id.filter(|s| !s.is_empty()) {
            Some(target_id) => host
                .input_devices()
                .map_err(|e| RecorderError::Backend(e.to_string()))?
                .find(|d| d.id().map(|id| id.to_string() == target_id).unwrap_or(false))
                .ok_or_else(|| RecorderError::Backend(format!("Input device not found: {target_id}")))?,
            None => host.default_input_device().ok_or(RecorderError::NoInputDevice)?,
        };
        let cfg = device
            .default_input_config()
            .map_err(|e| RecorderError::Backend(e.to_string()))?;
        let spec = StreamSpec {
            device_id: device.id().map(|id| id.to_string()).unwrap_or_default(),
            device_name: device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Mic".into()),
            sample_rate: cfg.sample_rate(),
            channels: cfg.channels(),
            platform: std::env::consts::OS.to_string(),
            // Desktop OS audio APIs (CoreAudio/ALSA/WASAPI) do not expose Android's UNPROCESSED flag.
            raw_mode_granted: true,
        };
        Ok((device, spec))
    }

    fn build_stream<T>(
        device: &Device,
        config: StreamConfig,
        mut prod: HeapProd<f32>,
        dropped: Arc<AtomicU64>,
        convert: fn(T) -> f32,
    ) -> Result<Stream, RecorderError>
    where
        T: cpal::SizedSample + 'static,
    {
        device
            .build_input_stream(
                config,
                // Real-time callback: zero heap allocation, zero mutexes, zero I/O.
                move |data: &[T], _info| {
                    let mut missed = 0u64;
                    for &s in data {
                        if prod.try_push(convert(s)).is_err() {
                            missed += 1;
                        }
                    }
                    if missed > 0 {
                        dropped.fetch_add(missed, Ordering::Relaxed);
                    }
                },
                |_err| {},
                None,
            )
            .map_err(|e| RecorderError::Backend(e.to_string()))
    }
}

impl CaptureBackend for CpalDesktopBackend {
    fn list_devices(&self) -> Result<Vec<AudioDevice>, RecorderError> {
        let host = cpal::default_host();
        let default_id = host.default_input_device().and_then(|d| d.id().ok()).map(|id| id.to_string());
        let devices = host.input_devices().map_err(|e| RecorderError::Backend(e.to_string()))?;
        let mut out = Vec::new();
        for device in devices {
            let Ok(cfg) = device.default_input_config() else { continue };
            let id = device.id().map(|v| v.to_string()).unwrap_or_default();
            let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Unknown".into());
            out.push(AudioDevice {
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
                name,
                sample_rate: cfg.sample_rate(),
                channels: cfg.channels(),
            });
        }
        Ok(out)
    }

    fn probe_stream(&self, device_id: Option<&str>) -> Result<StreamSpec, RecorderError> {
        #[cfg(target_os = "macos")]
        if let Err(err) = super::macos_mic_perm::ensure_microphone_permission() {
            eprintln!("[raw-recorder] {err}");
            return Err(err);
        }
        self.resolve_device(device_id).map(|(_, spec)| spec)
    }

    fn start(
        &mut self,
        device_id: Option<&str>,
        target: CaptureTarget,
    ) -> Result<StreamSpec, RecorderError> {
        let CaptureTarget::RingBuffer(prod) = target else {
            return Err(RecorderError::Backend("Desktop backend requires ring buffer target".into()));
        };
        let (device, spec) = self.resolve_device(device_id)?;
        let supported = device
            .default_input_config()
            .map_err(|e| RecorderError::Backend(e.to_string()))?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();

        self.dropped_samples.store(0, Ordering::Relaxed);
        let dropped = Arc::clone(&self.dropped_samples);
        let stream = match format {
            SampleFormat::F32 => {
                let mut prod = prod;
                device
                    .build_input_stream(
                        config,
                        // Fast path: bulk memcpy slice directly into the lock-free SPSC ring buffer.
                        move |data: &[f32], _info| {
                            let pushed = prod.push_slice(data);
                            if pushed < data.len() {
                                dropped.fetch_add((data.len() - pushed) as u64, Ordering::Relaxed);
                            }
                        },
                        |_err| {},
                        None,
                    )
                    .map_err(|e| RecorderError::Backend(e.to_string()))?
            }
            SampleFormat::I16 => Self::build_stream::<i16>(&device, config, prod, dropped, Sample::to_sample)?,
            SampleFormat::U16 => Self::build_stream::<u16>(&device, config, prod, dropped, Sample::to_sample)?,
            SampleFormat::I32 => Self::build_stream::<i32>(&device, config, prod, dropped, Sample::to_sample)?,
            SampleFormat::I24 => Self::build_stream::<cpal::I24>(&device, config, prod, dropped, Sample::to_sample)?,
            other => return Err(RecorderError::Backend(format!("Unsupported sample format: {other:?}"))),
        };
        stream.play().map_err(|e| RecorderError::Backend(e.to_string()))?;
        self.active_stream = Some(stream);
        Ok(spec)
    }

    fn stop(&mut self) -> Result<CaptureSummary, RecorderError> {
        drop(self.active_stream.take());
        Ok(CaptureSummary {
            duration_ms: 0,
            dropped_samples: self.dropped_samples.load(Ordering::Relaxed),
        })
    }
}
