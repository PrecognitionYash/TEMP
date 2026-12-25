//! Thin Tauri IPC command wrappers delegating directly to `RecorderEngine`.

use std::sync::{Arc, Mutex};

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::core::engine::RecorderEngine;
use crate::core::models::{
    AudioDevice, RecorderError, RecordingConfig, RecordingSession, StopResult, TelemetryFrame,
};

pub struct AppState(pub Arc<Mutex<RecorderEngine>>);

#[tauri::command]
pub fn list_input_devices(state: State<'_, AppState>) -> Result<Vec<AudioDevice>, RecorderError> {
    let engine = state.0.lock().map_err(|_| RecorderError::Backend("Engine lock poisoned".into()))?;
    engine.list_devices()
}

#[tauri::command]
pub fn get_default_output_dir(app: AppHandle) -> Result<String, RecorderError> {
    #[cfg(target_os = "android")]
    let base = app
        .path()
        .audio_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| RecorderError::Io(e.to_string()))?;
    #[cfg(not(target_os = "android"))]
    let base = app
        .path()
        .audio_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| RecorderError::Io(e.to_string()))?;
    Ok(base.join("RawRecorder").to_string_lossy().to_string())
}

#[tauri::command]
pub async fn start_recording(
    state: State<'_, AppState>,
    config: RecordingConfig,
    on_telemetry: Channel<TelemetryFrame>,
) -> Result<RecordingSession, RecorderError> {
    let engine_arc = Arc::clone(&state.0);
    let sink = Arc::new(move |frame: TelemetryFrame| {
        let _ = on_telemetry.send(frame);
    });
    // Run off the main thread so macOS can present its TCC mic dialog without blocking the runloop.
    tauri::async_runtime::spawn_blocking(move || {
        let mut engine = engine_arc.lock().map_err(|_| RecorderError::Backend("Engine lock poisoned".into()))?;
        engine.start(config, sink)
    })
    .await
    .map_err(|e| RecorderError::Backend(format!("Start task failed: {e}")))?
}

#[tauri::command]
pub fn stop_recording(state: State<'_, AppState>) -> Result<StopResult, RecorderError> {
    let mut engine = state.0.lock().map_err(|_| RecorderError::Backend("Engine lock poisoned".into()))?;
    engine.stop()
}

#[tauri::command]
pub fn open_mic_settings() -> Result<(), RecorderError> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
            .spawn()
            .map_err(|e| RecorderError::Io(e.to_string()))?;
    }
    Ok(())
}
