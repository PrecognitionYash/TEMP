import type { AudioDevice, AudioFormat, StreamSpec } from '../../api/types';

interface CapturePanelProps {
  devices: AudioDevice[];
  deviceId: string;
  onDeviceChange: (id: string) => void;
  onRefreshDevices: () => void;
  format: AudioFormat;
  onFormatChange: (fmt: AudioFormat) => void;
  outputDir: string;
  onOutputDirChange: (dir: string) => void;
  onBrowseDir: () => void;
  isAndroid: boolean;
  isRecording: boolean;
  isBusy: boolean;
  activeSpec: StreamSpec | null;
  onToggleRecording: () => void;
}

export function CapturePanel({
  devices,
  deviceId,
  onDeviceChange,
  onRefreshDevices,
  format,
  onFormatChange,
  outputDir,
  onOutputDirChange,
  onBrowseDir,
  isAndroid,
  isRecording,
  isBusy,
  activeSpec,
  onToggleRecording,
}: CapturePanelProps) {
  const selected = devices.find((d) => d.id === deviceId) ?? devices[0];

  return (
    <section className="card" aria-label="Capture controls">
      <span className="section-label">Capture</span>
      <div className="grid-2">
        <div className="field">
          <label htmlFor="device-select">Input device</label>
          <div className="row" style={{ flexWrap: 'nowrap', gap: 6 }}>
            <select
              id="device-select"
              value={deviceId}
              onChange={(e) => onDeviceChange(e.target.value)}
              disabled={isRecording}
            >
              {devices.length === 0 && <option value="">Default microphone</option>}
              {devices.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name} ({Math.round(d.sampleRate / 1000)} kHz · {d.channels}ch)
                </option>
              ))}
            </select>
            <button type="button" onClick={onRefreshDevices} disabled={isRecording} title="Refresh devices">
              ↻
            </button>
          </div>
        </div>
        <div className="field">
          <label htmlFor="format-select">Format</label>
          <select
            id="format-select"
            value={format}
            onChange={(e) => onFormatChange(e.target.value as AudioFormat)}
            disabled={isRecording}
          >
            <option value="WavF32">WAV 32-bit Float</option>
            <option value="WavI24">WAV 24-bit PCM</option>
          </select>
        </div>
      </div>

      <div className="field">
        <label htmlFor="output-dir">Output folder</label>
        {isAndroid ? (
          <>
            <input
              id="output-dir"
              type="text"
              className="mono"
              value="Recordings/RawRecorder"
              readOnly
            />
            <span className="field-hint">
              Saved directly to your phone&apos;s public Recordings (or Music on Android 10–11) folder.
            </span>
          </>
        ) : (
          <div className="row" style={{ flexWrap: 'nowrap', gap: 6 }}>
            <input
              id="output-dir"
              type="text"
              className="mono"
              value={outputDir}
              onChange={(e) => onOutputDirChange(e.target.value)}
              disabled={isRecording}
              autoComplete="off"
              autoCorrect="off"
              spellCheck={false}
            />
            <button type="button" onClick={onBrowseDir} disabled={isRecording}>
              Browse
            </button>
          </div>
        )}
      </div>

      <div className="row" style={{ justifyContent: 'space-between' }}>
        <div className="row" style={{ gap: 6 }}>
          <span className="badge mono">
            {activeSpec
              ? `${activeSpec.sampleRate} Hz · ${activeSpec.channels}ch`
              : selected
                ? `${selected.sampleRate} Hz · ${selected.channels}ch`
                : 'native rate'}
          </span>
          {activeSpec && (
            <span className={`badge ${activeSpec.rawModeGranted ? 'badge-ok' : 'badge-warn'}`}>
              {activeSpec.rawModeGranted ? 'RAW' : 'FALLBACK'}
            </span>
          )}
        </div>
        <button
          type="button"
          className={`btn-record ${isRecording ? 'recording' : ''}`}
          onClick={onToggleRecording}
          disabled={isBusy || !outputDir.trim()}
        >
          {isRecording ? '■ Stop' : '● Record'}
        </button>
      </div>
    </section>
  );
}
