# Raw Recorder — Self-Building Guide

Minimal, cross-platform raw-audio recorder built with **Tauri v2 + React + TypeScript (strict) + Rust** using **`pnpm` exclusively**. Recordings save directly as timestamped canonical WAV files (`<YYYYMMDD_HHMMSS>.wav`, with `_1`, `_2` collision suffixes) — no sidecar metadata, no custom naming UI, no database, and no UI/CSS/state libraries.

> Binding invariants live in [`ARCHITECTURE.md`](ARCHITECTURE.md).

---

## 1. Architecture & Data Flow

### Desktop (macOS, Windows, Linux)
```text
Hardware Microphone (native sample rate, zero resampling)
        │  (macOS: AVCaptureDevice TCC check/prompt via macos_mic_perm.rs first)
        ▼
cpal 0.18 input callback (RT thread: NO alloc, NO mutex, NO I/O)
        │  push_slice (f32) / try_push (i16, u16, i24, i32)
        ▼
HeapRb<f32> lock-free SPSC ring buffer (2 s capacity, dropped on stop)
        │
        ▼
Writer thread ("raw-audio-writer")
  • ONE reusable [f32; 4096] stack scratch buffer
  • BufWriter::with_capacity(64 KiB, File) -> canonical 44-byte WAV (PCM 1 / IEEE Float 3)
  • computes peakDbfs, rmsDbfs, and latched clipped flag
  • on stop(): drains tail, flushes, seeks to patch RIFF and data chunk sizes
        │
        ▼  (~20 Hz / 50 ms, ~24 bytes — never raw PCM)
tauri::ipc::Channel<TelemetryFrame>
        │
        ▼
useRecorder.ts (stores frame in telemetryRef) -> LevelMeter.tsx (rAF scaleX transform)
```

### Android (CI-Built APK)
`AudioRecord` (`UNPROCESSED` when supported, else `VOICE_RECOGNITION`) writes canonical 44-byte WAV directly from Kotlin via a 64 KiB `BufferedOutputStream` and sends 20 Hz `TelemetryFrame` updates via `app.tauri.plugin.Channel` -> `android_plugin.rs`.

---

## 2. File-by-File Map

### Root & CI
- `.gitignore` — excludes `node_modules/`, `dist/`, `src-tauri/target/`, `src-tauri/gen/`, and local keystores.
- `package.json` — pins `"packageManager": "pnpm@12.18.0"`; zero UI/CSS/state libraries.
- `tsconfig.json` — `strict: true`, `noUnusedLocals`, `noUnusedParameters`, `ES2022`.
- `vite.config.ts` — `target: 'es2022'`, `sourcemap: false` (uses Vite 8's built-in Oxc minifier).
- `index.html` — applies saved/OS `data-theme` before first paint (no theme flash).
- `.github/workflows/release.yml` — desktop matrix (`macos-arm64`, `macos-x64`, `ubuntu-22.04`, `windows-latest`) + Android APK build (`v*` tags and `workflow_dispatch`).

### Frontend (`src/`)
- `src/main.tsx` — mounts `<App />` and imports `src/styles/theme.css`.
- `src/styles/theme.css` — pure CSS variables for dark/light theme, alert banner, layout, GPU-composited meter bars.
- `src/api/types.ts` — 1-to-1 mirror of `src-tauri/src/core/models.rs`.
- `src/api/recorderClient.ts` — **sole** module importing `@tauri-apps/*` (`listInputDevices`, `getDefaultOutputDir`, `pickOutputDir`, `startRecording`, `stopRecording`, `openMicSettings`).
- `src/hooks/useTheme.ts` — light/dark toggle persisted in `localStorage`.
- `src/hooks/useRecorder.ts` — device list, `outputDir`/`format` persistence, `telemetryRef`, discrete state transitions, readable error formatting, mic Settings trigger.
- `src/features/capture/CapturePanel.tsx` — mic picker, `WavF32`/`WavI24` format selector, output folder + Browse button, native-rate/`RAW`/`FALLBACK` badges, Record/Stop button.
- `src/features/telemetry/LevelMeter.tsx` — `requestAnimationFrame` DOM-ref meter (`scaleX(...)`, zero React re-renders per frame).
- `src/App.tsx` — header, prominent top error alert banner (with `Open Mic Settings` when permission fails), `CapturePanel`, `LevelMeter`, and saved-file summary.

### Rust Backend (`src-tauri/`)
- `Cargo.toml` — lean deps + size-optimized `[profile.release]` (`codegen-units = 1`, `lto = true`, `opt-level = "s"`, `panic = "abort"`, `strip = true`).
- `tauri.conf.json` — `removeUnusedCommands: true`, strict CSP, macOS `entitlements.plist`.
- `Info.plist` / `entitlements.plist` — `NSMicrophoneUsageDescription` and `com.apple.security.device.audio-input`.
- `capabilities/default.json` — only `core:default` and `dialog:allow-open`.
- `src/main.rs` / `src/lib.rs` — app setup, `AppState(Arc<Mutex<RecorderEngine>>)`, command registration.
- `src/commands.rs` — `list_input_devices`, `get_default_output_dir`, async `start_recording` (`spawn_blocking` so macOS TCC dialog never blocks main thread), `stop_recording`, `open_mic_settings`.
- `src/core/models.rs` — `AudioFormat`, `AudioDevice`, `StreamSpec`, `RecordingConfig`, `RecordingSession`, `TelemetryFrame`, `StopResult`, `RecorderError`.
- `src/core/traits.rs` — `CaptureBackend`, `AudioEncoder`, `CaptureTarget`, `CaptureSummary`, `TelemetrySink`.
- `src/core/naming.rs` — `resolve_output_path` (`<YYYYMMDD_HHMMSS>.wav` with `_1`, `_2` collision guard + unit test).
- `src/core/engine.rs` — `RecorderEngine`, `writer_loop`, `lin_to_dbfs`.
- `src/encoders/mod.rs` / `src/encoders/wav.rs` — canonical 44-byte RIFF/WAVE writer (`BufWriter` 64 KiB; avoids `WAVE_FORMAT_EXTENSIBLE` mono `Left` channel mask bug) + unit test.
- `src/backends/mod.rs` / `cpal_desktop.rs` / `macos_mic_perm.rs` / `android_plugin.rs`.

### Local Android Plugin (`src-tauri/plugins/raw-audio/`)
- `Cargo.toml`, `build.rs`, `src/lib.rs` — registers Kotlin `RawAudioPlugin` and bridges 20 Hz `Channel` telemetry.
- `android/build.gradle.kts`, `AndroidManifest.xml` (`RECORD_AUDIO`), `RawAudioPlugin.kt` (`UNPROCESSED` probe + `VOICE_RECOGNITION` fallback + 64 KiB `BufferedOutputStream` canonical WAV writer).

---

## 3. Dependency Ledger
- **JS:** `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `react`, `react-dom`; dev: `@tauri-apps/cli`, `@types/react`, `@types/react-dom`, `@vitejs/plugin-react`, `typescript`, `vite`.
- **Rust:** `tauri`, `tauri-build`, `tauri-plugin-dialog`, `serde`, `thiserror`, `chrono` (`clock`, `std`), `ringbuf`; non-Android: `cpal`; macOS: `objc2`, `block2`; Android: `tauri-plugin-raw-audio` (`tauri-plugin`, `serde_json`).

---

## 4. Rebuild & Run
```bash
pnpm install
pnpm tauri icon src-tauri/app-icon.svg
cargo test --manifest-path src-tauri/Cargo.toml
pnpm build
# Dev (requires mic permission enabled for your terminal/IDE on macOS):
pnpm tauri dev
# Standalone macOS app (gets its own macOS mic permission prompt):
pnpm tauri build --bundles app
codesign --force --deep --sign - --entitlements src-tauri/entitlements.plist "src-tauri/target/release/bundle/macos/Raw Recorder.app"
open "src-tauri/target/release/bundle/macos/Raw Recorder.app"
```
