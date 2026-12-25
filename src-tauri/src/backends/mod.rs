#[cfg(not(target_os = "android"))]
pub mod cpal_desktop;
#[cfg(target_os = "macos")]
mod macos_mic_perm;
#[cfg(target_os = "android")]
pub mod android_plugin;

use crate::core::traits::CaptureBackend;

#[cfg(not(target_os = "android"))]
pub fn create_backend() -> Box<dyn CaptureBackend> {
    Box::new(cpal_desktop::CpalDesktopBackend::new())
}

#[cfg(target_os = "android")]
pub fn create_backend<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Box<dyn CaptureBackend> {
    Box::new(android_plugin::AndroidPluginBackend::new(app))
}
