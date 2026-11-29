//! Tauri commands invoked from the frontend. Register new ones in `lib.rs`.
//!
//! Synchronous commands run on the **main thread**. Anything that blocks waiting for
//! the UI (e.g. `blocking_save_file`) must be an `async` command, otherwise it deadlocks
//! the event loop and the app freezes.

use std::time::{SystemTime, UNIX_EPOCH};

use cheky_core::geometry;
use cheky_core::imaging;
use cheky_core::ipc::{CapturePayload, DragFiles, OverlayState};
use cheky_core::CaptureMode;
use tauri::{image::Image, AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

use crate::capture;
use crate::flow::{self, on_main};
use crate::state::{lock, AppData};

/// Return the state the overlay webview renders (None when no capture is in progress).
#[tauri::command]
pub fn get_overlay_state(state: State<AppData>) -> Option<OverlayState> {
    lock(&state.overlay).clone()
}

/// Return the most recent capture so the editor can restore it on (re)mount.
#[tauri::command]
pub fn get_last_capture(state: State<AppData>) -> Option<CapturePayload> {
    lock(&state.last_capture).clone()
}

/// Confirm region selection. Receives ratios (0..1) and crops the frozen image in physical pixels.
#[tauri::command]
pub fn finish_region(app: AppHandle, state: State<AppData>, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    let frozen = lock(&state.frozen).take().ok_or("Capture image not found")?;
    let rect = geometry::crop_rect(x, y, width, height, frozen.width(), frozen.height());
    on_main(&app, move |app| {
        flow::end_capture(app);
        if let Some(r) = rect {
            let cropped = image::imageops::crop_imm(&frozen, r.x, r.y, r.width, r.height).to_image();
            if let Err(e) = flow::deliver_to_editor(app, &cropped) {
                flow::notify(app, &e);
            }
        }
    });
    Ok(())
}

/// Confirm window selection. Captures the target window directly via xcap.
#[tauri::command]
pub fn finish_window(app: AppHandle, id: u32) -> Result<(), String> {
    let result = capture::capture_window(id);
    on_main(&app, move |app| {
        flow::end_capture(app);
        if let Err(e) = result.and_then(|img| flow::deliver_to_editor(app, &img)) {
            flow::notify(app, &e);
        }
    });
    Ok(())
}

/// Cancel and hide the overlay (e.g. Esc).
#[tauri::command]
pub fn cancel_overlay(app: AppHandle) {
    on_main(&app, flow::end_capture);
}

/// Start a capture from the editor UI (`"fullscreen" | "region" | "window"`).
#[tauri::command]
pub fn start_capture(app: AppHandle, mode: String) -> Result<(), String> {
    let mode = CaptureMode::from_name(&mode).ok_or_else(|| format!("Unknown capture mode: {mode}"))?;
    flow::trigger(&app, mode);
    Ok(())
}

/// Write a base64 PNG to a file via the save dialog (S-01). Returns true if saved.
///
/// Must stay `async`: `blocking_save_file` waits for the main thread to run the dialog.
#[tauri::command]
pub async fn save_png(app: AppHandle, base64: String) -> Result<bool, String> {
    let bytes = imaging::decode_base64(&base64)?;
    let Some(picked) = app
        .dialog()
        .file()
        .add_filter("PNG image", &["png"])
        .set_file_name("screenshot.png")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| format!("Failed to save: {e}"))?;
    Ok(true)
}

/// Write a base64 PNG to a temp file and generate a small drag-image thumbnail
/// (for drag-out S-03). `async` so the encoding work stays off the main thread.
#[tauri::command]
pub async fn save_temp_png(base64: String) -> Result<DragFiles, String> {
    let bytes = imaging::decode_base64(&base64)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    imaging::write_drag_files(&std::env::temp_dir(), stamp, &bytes)
}

/// Copy a base64 PNG to the clipboard as an image (S-02).
#[tauri::command]
pub fn copy_png(app: AppHandle, base64: String) -> Result<(), String> {
    let bytes = imaging::decode_base64(&base64)?;
    let image = Image::from_bytes(&bytes).map_err(|e| format!("Failed to load the image: {e}"))?;
    app.clipboard()
        .write_image(&image)
        .map_err(|e| format!("Failed to copy to the clipboard: {e}"))
}
