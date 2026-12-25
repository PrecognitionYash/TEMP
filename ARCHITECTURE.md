# Architecture Invariants

Binding rules for future edits to **Raw Recorder**. For the file-by-file walkthrough and rebuild guide, see [`GUIDE.md`](GUIDE.md).

## Hard Boundaries
1. **IPC Isolation:** Never import `@tauri-apps/*` outside `src/api/`. All frontend calls go through `src/api/recorderClient.ts`.
2. **Real-Time Audio Safety:** Never allocate heap memory, lock mutexes, block on channels, or perform disk I/O inside audio callbacks (`cpal` input closure or Android `AudioRecord` hot path).
3. **Contract Alignment:** Keep `src-tauri/src/core/models.rs` and `src/api/types.ts` mirrored 1-to-1, and keep `src-tauri/src/core/traits.rs` free of Tauri imports.
4. **Package Manager:** Use `pnpm` exclusively (`pnpm install`, `pnpm build`, `pnpm tauri dev`). Keep `packageManager` pinned in `package.json`.

## Memory & Efficiency Rules
- **Constant O(1) Recording RAM:** One fixed-size lock-free SPSC `ringbuf` (`2 s` at native sample rate) is allocated on recording start and dropped on stop.
- **Zero Per-Iteration Allocations:** The writer thread owns one reusable `[f32; 4096]` scratch buffer and drains the ring buffer in batches.
- **Batched Canonical WAV Writes:** Wrap output `File` handles in `BufWriter::with_capacity(64 * 1024, file)` and write canonical 44-byte RIFF/WAVE headers (`PCM` / `IEEE Float`, no `WAVE_FORMAT_EXTENSIBLE` mono `Left` mask). Explicitly `flush()` and patch chunk sizes on stop.
- **No PCM Over IPC:** Compute `peakDbfs` and `rmsDbfs` in native code; emit `TelemetryFrame` (~24 bytes) at ~20 Hz (50 ms) over `tauri::ipc::Channel`.
- **Zero-Re-Render Meter:** Keep 20 Hz telemetry inside `useRef` and mutate `style.transform = scaleX(...)` inside `requestAnimationFrame`. Trigger React state only on discrete transitions (idle/recording, clipped flag flip, elapsed second change).

## Cross-Platform Capture
- **Desktop (`cpal_desktop.rs`):** Captures hardware native rate into the engine's SPSC ring buffer; checks/requests macOS microphone TCC permission via `macos_mic_perm.rs` before starting CoreAudio.
- **Android (`plugins/raw-audio` + `android_plugin.rs`):** `AudioRecord` runs in Kotlin using `UNPROCESSED` when supported (else `VOICE_RECOGNITION` with `rawModeGranted: false`), writes canonical 44-byte WAV directly via a 64 KiB `BufferedOutputStream`, and pushes 20 Hz telemetry over `app.tauri.plugin.Channel`.
