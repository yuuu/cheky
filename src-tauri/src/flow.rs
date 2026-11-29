//! The capture flow: trigger → (hide editor) → capture → overlay selection → editor.
//!
//! Threading: global-shortcut / tray callbacks and command handlers may run off the main
//! thread, so every window operation goes through `run_on_main_thread`.
//!
//! Only one capture runs at a time (`AppData::session`). Triggers that arrive while a
//! capture is in flight are ignored, so hammering a shortcut can neither screenshot the
//! overlay itself nor race to create a second `overlay` window.

use std::time::Duration;

use cheky_core::geometry::{self, Bounds};
use cheky_core::imaging;
use cheky_core::ipc::{CapturePayload, OverlayState};
use cheky_core::session::Phase;
use cheky_core::CaptureMode;
use image::RgbaImage;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use crate::capture;
use crate::state::{data, lock};

pub const OVERLAY_LABEL: &str = "overlay";
pub const MAIN_LABEL: &str = "main";
/// Emitted to the overlay when its state changed; it re-reads `get_overlay_state`.
pub const OVERLAY_REFRESH_EVENT: &str = "overlay-refresh";
/// Emitted to the editor with a `CapturePayload`.
pub const CAPTURE_IMAGE_EVENT: &str = "capture-image";

/// Time for the hidden editor window to actually disappear before the screenshot.
const HIDE_SETTLE: Duration = Duration::from_millis(250);

/// Notify the user of an error (log + non-blocking dialog).
pub fn notify(app: &AppHandle, msg: &str) {
    eprintln!("[cheky] {msg}");
    app.dialog()
        .message(msg)
        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
        .title("cheky")
        .show(|_| {});
}

/// Run `f` on the main thread (window operations must happen there).
pub fn on_main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || f(&handle)) {
        eprintln!("[cheky] Failed to dispatch to the main thread: {e}");
    }
}

/// Show, unminimize and focus the editor window.
pub fn show_editor(app: &AppHandle) {
    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
}

/// Ensure Screen Recording (TCC) access before capturing.
///
/// We preflight first; if not granted, show a dialog (every time) that can open the
/// Screen Recording settings pane directly — and crucially do **not** hide windows or
/// attempt capture. macOS shows its own prompt only once per app, so relying on it
/// alone leaves the user without guidance after the first denial. The granted
/// permission only takes effect after a restart.
#[cfg(target_os = "macos")]
fn ensure_screen_access(app: &AppHandle) -> bool {
    use cheky_core::permissions as perm;
    use core_graphics::access::ScreenCaptureAccess;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogKind};
    use tauri_plugin_opener::OpenerExt;
    /// Whether we have already called `CGRequestScreenCaptureAccess` this run.
    static SCREEN_REQUESTED: AtomicBool = AtomicBool::new(false);

    if ScreenCaptureAccess.preflight() {
        return true;
    }
    eprintln!("[cheky] Screen Recording permission is missing");
    let handle = app.clone();
    app.dialog()
        .message(perm::SCREEN_RECORDING_MESSAGE)
        .title(perm::SCREEN_RECORDING_TITLE)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            perm::OPEN_SETTINGS_LABEL.into(),
            perm::CANCEL_LABEL.into(),
        ))
        .show(move |open| {
            if !open {
                return;
            }
            // Registers cheky in the Screen Recording list so it can be switched on.
            if !SCREEN_REQUESTED.swap(true, Ordering::SeqCst) {
                ScreenCaptureAccess.request();
            }
            if let Err(e) = handle
                .opener()
                .open_url(perm::SCREEN_RECORDING_SETTINGS_URL, None::<&str>)
            {
                eprintln!("[cheky] Failed to open System Settings: {e}");
            }
        });
    false
}

#[cfg(not(target_os = "macos"))]
fn ensure_screen_access(_app: &AppHandle) -> bool {
    true
}

/// Capture trigger (tray / global shortcut / `start_capture`).
///
/// Ignored while another capture is in progress (an open overlay is just brought back
/// to the front). Otherwise verifies Screen Recording access, hides the editor, waits
/// briefly on another thread so the main thread can apply the hide, then captures on
/// the main thread. If access is missing we abort **without** hiding any windows.
pub fn trigger(app: &AppHandle, mode: CaptureMode) {
    {
        let state = data(app);
        let mut session = lock(&state.session);
        if !session.begin(mode) {
            if let Phase::Selecting(_) = session.phase() {
                on_main(app, |app| {
                    if let Some(w) = app.get_webview_window(OVERLAY_LABEL) {
                        let _ = w.set_focus();
                    }
                });
            }
            return;
        }
    }
    on_main(app, move |app| {
        if !ensure_screen_access(app) {
            end_capture(app);
            return;
        }
        if let Some(w) = app.get_webview_window(MAIN_LABEL) {
            let _ = w.hide();
        }
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(HIDE_SETTLE);
            on_main(&app, move |app| perform_capture(app, mode));
        });
    });
}

/// The capture body, executed on the main thread. Any failure ends the session.
fn perform_capture(app: &AppHandle, mode: CaptureMode) {
    let result = match mode {
        CaptureMode::Fullscreen => do_fullscreen(app),
        CaptureMode::Region | CaptureMode::Window => do_select(app, mode),
    };
    if let Err(e) = result {
        end_capture(app);
        notify(app, &e);
    }
}

/// Full-screen capture → straight to the editor.
fn do_fullscreen(app: &AppHandle) -> Result<(), String> {
    let (img, _) = capture::capture_active()?;
    deliver_to_editor(app, &img)?;
    end_capture(app);
    Ok(())
}

/// Region / window selection: freeze-capture the monitor under the cursor (plus the window
/// list in window mode) → show the overlay. Confirmed by `finish_region` / `finish_window`.
fn do_select(app: &AppHandle, mode: CaptureMode) -> Result<(), String> {
    let (img, mon) = capture::capture_active()?;
    let data_url = imaging::to_data_url(&img)?;
    let windows = match mode {
        CaptureMode::Window => geometry::selectable_windows(capture::list_windows(), mon, "cheky"),
        _ => vec![],
    };
    {
        let state = data(app);
        if !lock(&state.session).start_selecting() {
            return Err("The capture was cancelled".into());
        }
        *lock(&state.frozen) = Some(img);
        *lock(&state.overlay) = Some(OverlayState {
            mode,
            data_url,
            monitor_width: mon.width,
            monitor_height: mon.height,
            windows,
        });
    }
    show_overlay(app, mon)
}

/// Show the transparent, always-on-top, undecorated overlay over `mon` (logical coordinates).
///
/// The overlay window is created once and then kept (hidden) between captures, so a
/// capture never tries to create a second window with the same label, and the page does
/// not have to reload every time. A reused overlay is told to re-read its state.
fn show_overlay(app: &AppHandle, mon: Bounds) -> Result<(), String> {
    let pos = LogicalPosition::new(mon.x as f64, mon.y as f64);
    let size = LogicalSize::new(mon.width as f64, mon.height as f64);
    if let Some(w) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = w.set_position(pos);
        let _ = w.set_size(size);
        w.emit_to(OVERLAY_LABEL, OVERLAY_REFRESH_EVENT, ())
            .map_err(|e| format!("Failed to update the overlay: {e}"))?;
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("index.html".into()))
        .title("cheky overlay")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .position(pos.x, pos.y)
        .inner_size(size.width, size.height)
        .visible(true)
        .focused(true)
        .build()
        .map_err(|e| format!("Failed to create the overlay: {e}"))?;
    // Should the overlay ever be destroyed (e.g. by the OS), don't leave the session stuck.
    let app = app.clone();
    w.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            lock(&data(&app).session).end();
        }
    });
    Ok(())
}

/// Finish the current capture (confirmed, cancelled or failed): hide the overlay, drop the
/// frozen screenshot and return the session to idle. Must run on the main thread.
pub fn end_capture(app: &AppHandle) {
    let state = data(app);
    *lock(&state.overlay) = None;
    *lock(&state.frozen) = None;
    if let Some(w) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = w.hide();
        // Let the hidden page release the (large) screenshot.
        let _ = w.emit_to(OVERLAY_LABEL, OVERLAY_REFRESH_EVENT, ());
    }
    lock(&state.session).end();
}

/// Pass a captured image to the editor and bring it to the front.
pub fn deliver_to_editor(app: &AppHandle, img: &RgbaImage) -> Result<(), String> {
    let payload = CapturePayload {
        data_url: imaging::to_data_url(img)?,
        width: img.width(),
        height: img.height(),
    };
    // Keep the latest capture so the editor can recover it on (re)mount.
    *lock(&data(app).last_capture) = Some(payload.clone());
    let main = app.get_webview_window(MAIN_LABEL).ok_or("Main window not found")?;
    show_editor(app);
    main.emit(CAPTURE_IMAGE_EVENT, payload)
        .map_err(|e| format!("Failed to deliver the image: {e}"))
}
