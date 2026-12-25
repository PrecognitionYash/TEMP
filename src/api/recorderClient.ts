/**
 * IPC boundary: the ONLY frontend module permitted to import `@tauri-apps/*`.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';

import type {
  AudioDevice,
  RecordingConfig,
  RecordingSession,
  StopResult,
  TelemetryFrame,
} from './types';

export function listInputDevices(): Promise<AudioDevice[]> {
  return invoke<AudioDevice[]>('list_input_devices');
}

export function getDefaultOutputDir(): Promise<string> {
  return invoke<string>('get_default_output_dir');
}

export async function pickOutputDir(defaultPath?: string): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    defaultPath: defaultPath || undefined,
  });
  return typeof selected === 'string' ? selected : null;
}

export function startRecording(
  config: RecordingConfig,
  onTelemetry: (frame: TelemetryFrame) => void,
): Promise<RecordingSession> {
  const channel = new Channel<TelemetryFrame>();
  channel.onmessage = onTelemetry;
  return invoke<RecordingSession>('start_recording', { config, onTelemetry: channel });
}

export function stopRecording(): Promise<StopResult> {
  return invoke<StopResult>('stop_recording');
}

export function openMicSettings(): Promise<void> {
  return invoke<void>('open_mic_settings');
}
