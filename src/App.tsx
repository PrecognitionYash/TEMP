import { CapturePanel } from './features/capture/CapturePanel';
import { LevelMeter } from './features/telemetry/LevelMeter';
import { useRecorder } from './hooks/useRecorder';
import { useTheme } from './hooks/useTheme';

export function App() {
  const { theme, toggleTheme } = useTheme();
  const rec = useRecorder();

  return (
    <main className="app-shell">
      <header className="app-header">
        <div>
          <h1 className="app-title">Raw Recorder</h1>
          <p className="app-subtitle">Uncompressed native-rate Linear PCM capture</p>
        </div>
        <button type="button" onClick={toggleTheme} aria-label="Toggle color theme">
          {theme === 'dark' ? 'Light' : 'Dark'}
        </button>
      </header>

      {rec.error && (
        <div className="alert-error" role="alert">
          <span>{rec.error}</span>
          {rec.isPermissionError && (
            <button type="button" onClick={() => void rec.openMicSettings()}>
              Open Mic Settings
            </button>
          )}
        </div>
      )}

      <CapturePanel
        devices={rec.devices}
        deviceId={rec.deviceId}
        onDeviceChange={rec.setDeviceId}
        onRefreshDevices={() => void rec.refreshDevices()}
        format={rec.format}
        onFormatChange={rec.setFormat}
        outputDir={rec.outputDir}
        onOutputDirChange={rec.setOutputDir}
        onBrowseDir={() => void rec.browseOutputDir()}
        isAndroid={rec.isAndroid}
        isRecording={rec.isRecording}
        isBusy={rec.isBusy}
        activeSpec={rec.activeSpec}
        onToggleRecording={() => void rec.toggleRecording()}
      />

      <LevelMeter
        telemetryRef={rec.telemetryRef}
        isRecording={rec.isRecording}
        clipped={rec.clipped}
        elapsedSec={rec.elapsedSec}
      />

      {rec.lastResult && !rec.isRecording && (
        <p className="notice mono">
          Saved {(rec.lastResult.durationMs / 1000).toFixed(2)}s
          {rec.lastResult.droppedSamples > 0 ? ` (${rec.lastResult.droppedSamples} dropped)` : ''} →{' '}
          {rec.isAndroid
            ? `Recordings/RawRecorder/${rec.lastResult.wavPath.split(/[/\\]/).pop()}`
            : rec.lastResult.wavPath}
        </p>
      )}
    </main>
  );
}
