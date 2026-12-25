use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginApi, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime};

#[cfg(target_os = "android")]
use tauri::{ipc::{Channel, InvokeResponseBody}, plugin::PluginHandle};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginStreamSpec {
    pub device_id: String,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub raw_mode_granted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartPayload {
    pub output_path: String,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginStopStats {
    pub duration_ms: u64,
    pub dropped_samples: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginTelemetry {
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub elapsed_ms: u64,
    pub clipped: bool,
    pub dropped_samples: u64,
}

pub struct RawAudio<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    _marker: std::marker::PhantomData<fn() -> R>,
}

impl<R: Runtime> RawAudio<R> {
    pub fn list_devices(&self) -> Result<Vec<PluginDevice>, String> {
        #[cfg(target_os = "android")]
        {
            return self
                .handle
                .run_mobile_plugin("listDevices", serde_json::json!({}))
                .map_err(|e| e.to_string());
        }
        #[cfg(not(target_os = "android"))]
        Err("raw-audio plugin is Android-only".into())
    }

    pub fn probe_stream(&self) -> Result<PluginStreamSpec, String> {
        #[cfg(target_os = "android")]
        {
            return self
                .handle
                .run_mobile_plugin("probeStream", serde_json::json!({}))
                .map_err(|e| e.to_string());
        }
        #[cfg(not(target_os = "android"))]
        Err("raw-audio plugin is Android-only".into())
    }

    pub fn start_capture<F>(
        &self,
        payload: StartPayload,
        on_telemetry: F,
    ) -> Result<PluginStreamSpec, String>
    where
        F: Fn(PluginTelemetry) + Send + Sync + 'static,
    {
        #[cfg(target_os = "android")]
        {
            let channel: Channel<PluginTelemetry> = Channel::new(move |body| {
                if let InvokeResponseBody::Json(raw) = body {
                    if let Ok(frame) = serde_json::from_str::<PluginTelemetry>(&raw) {
                        on_telemetry(frame);
                    }
                }
                Ok(())
            });
            let body = serde_json::json!({
                "outputPath": payload.output_path,
                "format": payload.format,
                "channel": channel,
            });
            return self
                .handle
                .run_mobile_plugin("startCapture", body)
                .map_err(|e| e.to_string());
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (payload, on_telemetry);
            Err("raw-audio plugin is Android-only".into())
        }
    }

    pub fn stop_capture(&self) -> Result<PluginStopStats, String> {
        #[cfg(target_os = "android")]
        {
            return self
                .handle
                .run_mobile_plugin("stopCapture", serde_json::json!({}))
                .map_err(|e| e.to_string());
        }
        #[cfg(not(target_os = "android"))]
        Err("raw-audio plugin is Android-only".into())
    }
}

pub trait RawAudioExt<R: Runtime> {
    fn raw_audio(&self) -> &RawAudio<R>;
}

impl<R: Runtime> RawAudioExt<R> for AppHandle<R> {
    fn raw_audio(&self) -> &RawAudio<R> {
        self.state::<RawAudio<R>>().inner()
    }
}

fn setup_plugin<R: Runtime>(app: &AppHandle<R>, api: PluginApi<R, ()>) -> Result<RawAudio<R>, Box<dyn std::error::Error>> {
    let _ = (app, &api);
    #[cfg(target_os = "android")]
    let plugin = RawAudio {
        handle: api.register_android_plugin("com.rawrecorder.rawaudio", "RawAudioPlugin")?,
    };
    #[cfg(not(target_os = "android"))]
    let plugin = RawAudio {
        _marker: std::marker::PhantomData,
    };
    Ok(plugin)
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("raw-audio")
        .setup(|app, api| {
            let plugin = setup_plugin(app, api)?;
            app.manage(plugin);
            Ok(())
        })
        .build()
}
