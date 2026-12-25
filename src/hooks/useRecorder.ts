import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import {
  getDefaultOutputDir,
  listInputDevices,
  openMicSettings as openMicSettingsIpc,
  pickOutputDir,
  startRecording,
  stopRecording,
} from '../api/recorderClient';
import type {
  AudioDevice,
  AudioFormat,
  StopResult,
  StreamSpec,
  TelemetryFrame,
} from '../api/types';

const KEYS = {
  outputDir: 'raw-recorder.outputDir',
  format: 'raw-recorder.format',
};

const EMPTY_TELEMETRY: TelemetryFrame = {
  peakDbfs: -96,
  rmsDbfs: -96,
  elapsedMs: 0,
  clipped: false,
  droppedSamples: 0,
};

function readStoredFormat(): AudioFormat {
  return localStorage.getItem(KEYS.format) === 'WavI24' ? 'WavI24' : 'WavF32';
}

function formatError(err: unknown): string {
  if (typeof err === 'string') return err;
  if (err && typeof err === 'object') {
    const vals = Object.values(err as Record<string, unknown>);
    if (vals.length === 1 && typeof vals[0] === 'string') return vals[0];
  }
  return String(err);
}

export function useRecorder() {
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [deviceId, setDeviceId] = useState<string>('');
  const [outputDir, setOutputDir] = useState<string>(() => localStorage.getItem(KEYS.outputDir) ?? '');
  const [format, setFormat] = useState<AudioFormat>(readStoredFormat);

  const [isRecording, setIsRecording] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const [activeSpec, setActiveSpec] = useState<StreamSpec | null>(null);
  const [clipped, setClipped] = useState(false);
  const [elapsedSec, setElapsedSec] = useState(0);
  const [lastResult, setLastResult] = useState<StopResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  /** High-frequency 20 Hz telemetry stays in a ref so React never re-renders per frame. */
  const telemetryRef = useRef<TelemetryFrame>({ ...EMPTY_TELEMETRY });
  const clippedRef = useRef(false);
  const elapsedSecRef = useRef(0);

  const refreshDevices = useCallback(async () => {
    try {
      const list = await listInputDevices();
      setDevices(list);
      setDeviceId((curr) => {
        if (curr && list.some((d) => d.id === curr)) return curr;
        return list.find((d) => d.isDefault)?.id ?? list[0]?.id ?? '';
      });
    } catch (err) {
      setError(String(err));
    }
  }, []);

  useEffect(() => {
    void refreshDevices();
    if (!outputDir) {
      getDefaultOutputDir()
        .then((dir) => {
          setOutputDir(dir);
          localStorage.setItem(KEYS.outputDir, dir);
        })
        .catch((err) => setError(String(err)));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => { localStorage.setItem(KEYS.outputDir, outputDir); }, [outputDir]);
  useEffect(() => { localStorage.setItem(KEYS.format, format); }, [format]);

  const selectedDevice = useMemo(
    () => devices.find((d) => d.id === deviceId) ?? devices[0],
    [devices, deviceId],
  );

  const isAndroid = /Android/i.test(navigator.userAgent);

  const resetOutputDir = useCallback(async () => {
    try {
      const dir = await getDefaultOutputDir();
      setOutputDir(dir);
    } catch (err) {
      setError(formatError(err));
    }
  }, []);

  const browseOutputDir = useCallback(async () => {
    try {
      const chosen = await pickOutputDir(outputDir);
      if (chosen) setOutputDir(chosen);
    } catch (err) {
      setError(formatError(err));
    }
  }, [outputDir]);

  const toggleRecording = useCallback(async () => {
    if (isBusy) return;
    setError(null);
    setIsBusy(true);
    try {
      if (!isRecording) {
        telemetryRef.current = { ...EMPTY_TELEMETRY };
        clippedRef.current = false;
        elapsedSecRef.current = 0;
        setClipped(false);
        setElapsedSec(0);
        setLastResult(null);

        const session = await startRecording(
          {
            deviceId: deviceId || null,
            outputDir,
            format,
          },
          (frame) => {
            telemetryRef.current = frame;
            // Trigger React state ONLY for discrete transitions.
            if (frame.clipped && !clippedRef.current) {
              clippedRef.current = true;
              setClipped(true);
            }
            const nextSec = Math.floor(frame.elapsedMs / 1000);
            if (nextSec !== elapsedSecRef.current) {
              elapsedSecRef.current = nextSec;
              setElapsedSec(nextSec);
            }
          },
        );
        setActiveSpec(session.spec);
        setIsRecording(true);
      } else {
        const result = await stopRecording();
        setLastResult(result);
        setIsRecording(false);
        setActiveSpec(null);
      }
    } catch (err) {
      setError(formatError(err));
      setIsRecording(false);
    } finally {
      setIsBusy(false);
    }
  }, [isBusy, isRecording, deviceId, outputDir, format]);

  const isPermissionError = Boolean(error && /microphone|permission|record_audio/i.test(error));

  const openMicSettings = useCallback(async () => {
    try {
      await openMicSettingsIpc();
    } catch (err) {
      setError(formatError(err));
    }
  }, []);

  return {
    devices, deviceId, setDeviceId, selectedDevice, refreshDevices,
    outputDir, setOutputDir, browseOutputDir, resetOutputDir, isAndroid,
    format, setFormat,
    isRecording, isBusy, activeSpec, clipped, elapsedSec, lastResult, error,
    isPermissionError, openMicSettings, telemetryRef, toggleRecording,
  };
}
