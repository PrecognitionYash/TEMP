/**
 * Shared IPC types mirroring `src-tauri/src/core/models.rs` 1-to-1.
 */

export type AudioFormat = 'WavF32' | 'WavI24';

export interface AudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
  sampleRate: number;
  channels: number;
}

export interface StreamSpec {
  deviceId: string;
  deviceName: string;
  sampleRate: number;
  channels: number;
  platform: string;
  rawModeGranted: boolean;
}

export interface RecordingConfig {
  deviceId: string | null;
  outputDir: string;
  format: AudioFormat;
}

export interface RecordingSession {
  wavPath: string;
  spec: StreamSpec;
  format: AudioFormat;
}

/** Compact ~20 Hz telemetry payload from Rust/Kotlin; never carries raw PCM. */
export interface TelemetryFrame {
  peakDbfs: number;
  rmsDbfs: number;
  elapsedMs: number;
  clipped: boolean;
  droppedSamples: number;
}

export interface StopResult {
  wavPath: string;
  durationMs: number;
  droppedSamples: number;
}
