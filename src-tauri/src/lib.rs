pub mod backends;
pub mod commands;
pub mod core;
pub mod encoders;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use crate::commands::AppState;
use crate::core::engine::RecorderEngine;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());

    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_raw_audio::init());

    builder
        .setup(|app| {
            #[cfg(not(target_os = "android"))]
            let backend = backends::create_backend();
            #[cfg(target_os = "android")]
            let backend = backends::create_backend(app.handle().clone());

            app.manage(AppState(Arc::new(Mutex::new(RecorderEngine::new(backend)))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_input_devices,
            commands::get_default_output_dir,
            commands::start_recording,
            commands::stop_recording,
            commands::open_mic_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Raw Recorder");
}
