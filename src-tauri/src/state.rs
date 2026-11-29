//! State shared across the whole app (managed by Tauri).

use std::sync::{Mutex, MutexGuard};

use cheky_core::ipc::{CapturePayload, OverlayState};
use cheky_core::session::CaptureSession;
use image::RgbaImage;
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub struct AppData {
    /// Content the overlay webview retrieves via `get_overlay_state` (None when idle).
    pub overlay: Mutex<Option<OverlayState>>,
    /// The frozen capture image (physical pixels), kept for region cropping.
    pub frozen: Mutex<Option<RgbaImage>>,
    /// The most recent capture delivered to the editor, so the editor can
    /// recover it on (re)mount (HMR / reload). Retrieved via `get_last_capture`.
    pub last_capture: Mutex<Option<CapturePayload>>,
    /// Guards against overlapping captures (see `cheky_core::session`).
    pub session: Mutex<CaptureSession>,
}

pub fn data(app: &AppHandle) -> State<'_, AppData> {
    app.state::<AppData>()
}

/// Lock a mutex, recovering from poisoning: a panic elsewhere must not
/// leave capture permanently broken.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
