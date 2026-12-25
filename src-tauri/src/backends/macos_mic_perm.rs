//! macOS microphone TCC check & prompt.
//! CoreAudio silently delivers all-zero PCM buffers when access is not Authorized.

use std::sync::{mpsc, Mutex};
use std::time::Duration;

use block2::RcBlock;
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Bool};

use crate::core::models::RecorderError;

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: *const AnyObject;
}

const AUTH_NOT_DETERMINED: isize = 0;
const AUTH_RESTRICTED: isize = 1;
const AUTH_DENIED: isize = 2;
const AUTH_AUTHORIZED: isize = 3;

const DENIED_MSG: &str = "Microphone access is denied by macOS. Enable it in System Settings → Privacy & Security → Microphone (enable your Terminal/IDE during `pnpm tauri dev`, or Raw Recorder in packaged builds), then restart the app.";

pub fn ensure_microphone_permission() -> Result<(), RecorderError> {
    let cls = AnyClass::get(c"AVCaptureDevice")
        .ok_or_else(|| RecorderError::Backend("AVCaptureDevice class unavailable".into()))?;
    let media_type = unsafe { AVMediaTypeAudio };
    if media_type.is_null() {
        return Err(RecorderError::Backend("AVMediaTypeAudio unavailable".into()));
    }

    let status: isize = unsafe { msg_send![cls, authorizationStatusForMediaType: media_type] };
    match status {
        AUTH_AUTHORIZED => Ok(()),
        AUTH_NOT_DETERMINED => request_access(cls, media_type),
        AUTH_RESTRICTED | AUTH_DENIED => Err(RecorderError::PermissionDenied(DENIED_MSG.into())),
        other => Err(RecorderError::PermissionDenied(format!(
            "Unexpected macOS microphone authorization status: {other}"
        ))),
    }
}

fn request_access(cls: &AnyClass, media_type: *const AnyObject) -> Result<(), RecorderError> {
    let (tx, rx) = mpsc::channel::<bool>();
    let tx = Mutex::new(Some(tx));
    let block = RcBlock::new(move |granted: Bool| {
        if let Ok(mut guard) = tx.lock() {
            if let Some(sender) = guard.take() {
                let _ = sender.send(granted.as_bool());
            }
        }
    });
    let _: () = unsafe {
        msg_send![cls, requestAccessForMediaType: media_type, completionHandler: &*block]
    };
    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(true) => Ok(()),
        Ok(false) => Err(RecorderError::PermissionDenied(DENIED_MSG.into())),
        Err(_) => Err(RecorderError::PermissionDenied(
            "Timed out waiting for macOS microphone permission prompt.".into(),
        )),
    }
}
