//! Recording state machine, O(1) SPSC ring buffer, and dedicated buffered disk writer thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ringbuf::traits::{Consumer, Split};
use ringbuf::{HeapCons, HeapRb};

use crate::core::models::{
    AudioDevice, RecorderError, RecordingConfig, RecordingSession, StopResult, TelemetryFrame,
};
use crate::core::naming::resolve_output_path;
use crate::core::traits::{AudioEncoder, CaptureBackend, CaptureTarget, TelemetrySink};
use crate::encoders::create_encoder;

const RINGBUF_SECONDS: usize = 2;
const SCRATCH_SAMPLES: usize = 4096;
const TELEMETRY_INTERVAL: Duration = Duration::from_millis(50);

struct ActiveSession {
    wav_path: PathBuf,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
    writer_handle: Option<JoinHandle<Result<u64, RecorderError>>>,
}

pub struct RecorderEngine {
    backend: Box<dyn CaptureBackend>,
    active: Option<ActiveSession>,
}

impl RecorderEngine {
    pub fn new(backend: Box<dyn CaptureBackend>) -> Self {
        Self { backend, active: None }
    }

    pub fn list_devices(&self) -> Result<Vec<AudioDevice>, RecorderError> {
        self.backend.list_devices()
    }

    pub fn start(
        &mut self,
        cfg: RecordingConfig,
        on_telemetry: TelemetrySink,
    ) -> Result<RecordingSession, RecorderError> {
        if self.active.is_some() {
            return Err(RecorderError::AlreadyRecording);
        }
        let probed = self.backend.probe_stream(cfg.device_id.as_deref())?;
        let wav_path = resolve_output_path(&cfg.output_dir)?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let started_at = Instant::now();

        let (spec, writer_handle) = if self.backend.prefers_direct_file() {
            let target = CaptureTarget::DirectFile {
                path: wav_path.clone(),
                format: cfg.format,
                on_telemetry,
            };
            (self.backend.start(cfg.device_id.as_deref(), target)?, None)
        } else {
            let cap = (probed.sample_rate as usize * probed.channels as usize * RINGBUF_SECONDS)
                .max(SCRATCH_SAMPLES * 2);
            // Single fixed SPSC ring buffer (~384 KB at 48 kHz mono f32), dropped on stop.
            let (prod, cons) = HeapRb::<f32>::new(cap).split();
            let encoder = create_encoder(&wav_path, cfg.format, probed.sample_rate, probed.channels)?;
            let spec = self.backend.start(cfg.device_id.as_deref(), CaptureTarget::RingBuffer(prod))?;
            let flag = Arc::clone(&stop_flag);
            let (sr, ch) = (spec.sample_rate, spec.channels);
            let handle = thread::Builder::new()
                .name("raw-audio-writer".into())
                .spawn(move || writer_loop(cons, encoder, flag, on_telemetry, sr, ch))
                .map_err(|e| RecorderError::Io(e.to_string()))?;
            (spec, Some(handle))
        };

        let session = RecordingSession {
            wav_path: wav_path.to_string_lossy().to_string(),
            spec,
            format: cfg.format,
        };
        self.active = Some(ActiveSession { wav_path, started_at, stop_flag, writer_handle });
        Ok(session)
    }

    pub fn stop(&mut self) -> Result<StopResult, RecorderError> {
        let mut session = self.active.take().ok_or(RecorderError::NotRecording)?;
        let stats = self.backend.stop()?;
        session.stop_flag.store(true, Ordering::Release);

        let duration_ms = match session.writer_handle.take() {
            Some(h) => h.join().map_err(|_| RecorderError::Backend("Writer thread panicked".into()))??,
            None if stats.duration_ms > 0 => stats.duration_ms,
            None => session.started_at.elapsed().as_millis() as u64,
        };
        Ok(StopResult {
            wav_path: session.wav_path.to_string_lossy().to_string(),
            duration_ms,
            dropped_samples: stats.dropped_samples,
        })
    }
}

fn writer_loop(
    mut cons: HeapCons<f32>,
    mut encoder: Box<dyn AudioEncoder>,
    stop_flag: Arc<AtomicBool>,
    on_telemetry: TelemetrySink,
    sample_rate: u32,
    channels: u16,
) -> Result<u64, RecorderError> {
    // Reused fixed stack buffer: zero heap allocations per drain iteration.
    let mut scratch = [0.0f32; SCRATCH_SAMPLES];
    let mut total_samples = 0u64;
    let (mut win_peak, mut win_sq, mut win_n, mut clipped) = (0.0f32, 0.0f64, 0u64, false);
    let mut last_emit = Instant::now();
    let frame_rate = (sample_rate as u64 * channels.max(1) as u64).max(1);

    loop {
        let n = cons.pop_slice(&mut scratch);
        if n > 0 {
            let chunk = &scratch[..n];
            encoder.write_samples(chunk)?;
            total_samples += n as u64;
            for &s in chunk {
                let a = s.abs();
                if a > win_peak { win_peak = a; }
                if a >= 0.9999 { clipped = true; }
                win_sq += (s as f64) * (s as f64);
            }
            win_n += n as u64;
        } else if stop_flag.load(Ordering::Acquire) {
            break;
        } else {
            thread::sleep(Duration::from_millis(2));
        }
        if last_emit.elapsed() >= TELEMETRY_INTERVAL {
            let rms = if win_n > 0 { (win_sq / win_n as f64).sqrt() as f32 } else { 0.0 };
            on_telemetry(TelemetryFrame {
                peak_dbfs: lin_to_dbfs(win_peak),
                rms_dbfs: lin_to_dbfs(rms),
                elapsed_ms: total_samples * 1000 / frame_rate,
                clipped,
                dropped_samples: 0,
            });
            win_peak = 0.0;
            win_sq = 0.0;
            win_n = 0;
            last_emit = Instant::now();
        }
    }
    encoder.finalize()?;
    let duration_ms = total_samples * 1000 / frame_rate;
    on_telemetry(TelemetryFrame {
        peak_dbfs: -96.0, rms_dbfs: -96.0, elapsed_ms: duration_ms, clipped, dropped_samples: 0,
    });
    Ok(duration_ms)
}

fn lin_to_dbfs(v: f32) -> f32 {
    if v <= 1e-5 { -96.0 } else { (20.0 * v.log10()).clamp(-96.0, 0.0) }
}
