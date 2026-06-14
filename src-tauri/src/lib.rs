//! cheky backend.
//!
//! Responsibility split (spec 3.6):
//! - Heavy work and OS integration (capture / global shortcuts / tray / saving / copying) live on the Rust side.
//! - Annotation rendering and non-destructive editing live on the WebView (Svelte + Konva) side.
//!
//! Window layout:
//! - `main`    : the annotation editor. Hidden at startup. Shown when a capture completes, with the image passed via an event.
//! - `overlay` : a transparent, always-on-top window for region/window selection. Created dynamically just before capturing.
//!   Both windows load the same index.html and switch their content based on `getCurrentWindow().label`.

mod capture;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use image::RgbaImage;
use serde::Serialize;
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Capture type.
#[derive(Clone, Copy)]
enum CaptureMode {
    Fullscreen,
    Region,
    Window,
}

/// Info for each window highlighted in the overlay (logical points, relative to the primary monitor's origin).
#[derive(Clone, Serialize)]
struct WindowInfo {
    id: u32,
    title: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// State passed to the overlay webview.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayState {
    /// "region" | "window"
    mode: String,
    /// The frozen background screenshot (Data URL).
    data_url: String,
    /// Logical size of the primary monitor (used to scale the window highlight frames).
    monitor_width: u32,
    monitor_height: u32,
    /// List of target windows when in window mode.
    windows: Vec<WindowInfo>,
}

/// Capture result passed to the editor webview.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CapturePayload {
    data_url: String,
    width: u32,
    height: u32,
}

/// State shared across the whole app.
#[derive(Default)]
struct AppData {
    /// Content the overlay webview retrieves via `get_overlay_state`.
    overlay: Mutex<Option<OverlayState>>,
    /// The frozen capture image (physical pixels), kept for region cropping.
    frozen: Mutex<Option<RgbaImage>>,
    /// The most recent capture delivered to the editor, so the editor can
    /// recover it on (re)mount (HMR / reload). Retrieved via `get_last_capture`.
    last_capture: Mutex<Option<CapturePayload>>,
}

/// Build the default shortcut (Cmd+Shift+<code>).
fn shortcut(code: Code) -> Shortcut {
    Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), code)
}

/// Notify the user of an error (log + non-blocking dialog).
fn notify(app: &AppHandle, msg: &str) {
    eprintln!("[cheky] {msg}");
    app.dialog()
        .message(msg)
        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
        .title("cheky")
        .show(|_| {});
}

/// Whether we have already surfaced the system Screen Recording prompt this run.
static SCREEN_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Ensure Screen Recording (TCC) access before capturing.
///
/// Without this, an unauthorized process keeps re-triggering the macOS prompt on
/// every capture and the granted permission only takes effect after a restart. We
/// preflight first; if not granted, surface the system prompt once and otherwise
/// guide the user — and crucially do **not** hide windows or attempt capture.
#[cfg(target_os = "macos")]
fn ensure_screen_access(app: &AppHandle) -> bool {
    use core_graphics::access::ScreenCaptureAccess;
    let access = ScreenCaptureAccess::default();
    if access.preflight() {
        return true;
    }
    if SCREEN_REQUESTED.swap(true, Ordering::SeqCst) {
        // Already prompted this run: the user must grant and relaunch.
        notify(
            app,
            "Screen Recording permission is required.\n\
             Enable cheky under System Settings → Privacy & Security → Screen Recording, \
             then quit and reopen cheky.",
        );
    } else {
        // First time: surface the system prompt (also registers cheky in the list).
        access.request();
    }
    false
}

#[cfg(not(target_os = "macos"))]
fn ensure_screen_access(_app: &AppHandle) -> bool {
    true
}

/// Capture trigger. Verifies Screen Recording access, hides the main window, waits
/// briefly, then runs the capture.
///
/// Global shortcut / tray callbacks may run on another thread, so the permission
/// check and all window operations are performed on the main thread. The "wait" in
/// hide→wait→capture is done via a sleep on another thread so the main thread can
/// apply the hide in the meantime. If access is missing we abort **without** hiding
/// any windows, so the user never ends up with everything hidden and no capture.
fn trigger(app: &AppHandle, mode: CaptureMode) {
    let app_main = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if !ensure_screen_access(&app_main) {
            return;
        }
        if let Some(w) = app_main.get_webview_window("main") {
            let _ = w.hide();
        }
        let app_thread = app_main.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            let app_capture = app_thread.clone();
            let _ = app_thread.run_on_main_thread(move || perform_capture(&app_capture, mode));
        });
    });
}

/// The capture body, executed on the main thread.
fn perform_capture(app: &AppHandle, mode: CaptureMode) {
    let result = match mode {
        CaptureMode::Fullscreen => do_fullscreen(app),
        CaptureMode::Region => do_region(app),
        CaptureMode::Window => do_window(app),
    };
    if let Err(e) = result {
        notify(app, &e);
    }
}

/// Full-screen capture → straight to the editor.
fn do_fullscreen(app: &AppHandle) -> Result<(), String> {
    let (img, _mon) = capture::capture_active()?;
    deliver_to_editor(app, &img)
}

/// Region selection: freeze-capture the active monitor (under the cursor) → show the overlay. Confirmed by `finish_region`.
fn do_region(app: &AppHandle) -> Result<(), String> {
    let (img, mon) = capture::capture_active()?;
    let data_url = capture::to_data_url(&img)?;
    {
        let state: State<AppData> = app.state();
        *state.frozen.lock().unwrap() = Some(img);
        *state.overlay.lock().unwrap() = Some(OverlayState {
            mode: "region".into(),
            data_url,
            monitor_width: mon.logical_w,
            monitor_height: mon.logical_h,
            windows: vec![],
        });
    }
    open_overlay(app, mon.x as f64, mon.y as f64, mon.logical_w as f64, mon.logical_h as f64)
}

/// Window selection: freeze-capture the active monitor (under the cursor) + window list → show the overlay. Confirmed by `finish_window`.
fn do_window(app: &AppHandle) -> Result<(), String> {
    let (img, mon) = capture::capture_active()?;
    let data_url = capture::to_data_url(&img)?;

    let mut windows = vec![];
    if let Ok(list) = xcap::Window::all() {
        for win in list {
            if win.is_minimized().unwrap_or(false) {
                continue;
            }
            let ww = win.width().unwrap_or(0);
            let wh = win.height().unwrap_or(0);
            if ww == 0 || wh == 0 {
                continue;
            }
            let rx = win.x().unwrap_or(0) - mon.x;
            let ry = win.y().unwrap_or(0) - mon.y;
            // Exclude windows that do not intersect the primary monitor
            if rx >= mon.logical_w as i32
                || ry >= mon.logical_h as i32
                || rx + ww as i32 <= 0
                || ry + wh as i32 <= 0
            {
                continue;
            }
            let app_name = win.app_name().unwrap_or_default();
            if app_name == "cheky" {
                continue; // Exclude cheky itself
            }
            let title = win.title().unwrap_or_default();
            windows.push(WindowInfo {
                id: win.id().unwrap_or(0),
                title: if title.is_empty() { app_name } else { title },
                x: rx,
                y: ry,
                width: ww,
                height: wh,
            });
        }
    }

    {
        let state: State<AppData> = app.state();
        *state.frozen.lock().unwrap() = Some(img);
        *state.overlay.lock().unwrap() = Some(OverlayState {
            mode: "window".into(),
            data_url,
            monitor_width: mon.logical_w,
            monitor_height: mon.logical_h,
            windows,
        });
    }
    open_overlay(app, mon.x as f64, mon.y as f64, mon.logical_w as f64, mon.logical_h as f64)
}

/// Create a transparent, always-on-top, undecorated overlay window (in logical coordinates).
fn open_overlay(app: &AppHandle, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window("overlay") {
        let _ = existing.close();
    }
    WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("index.html".into()))
        .title("cheky overlay")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .position(x, y)
        .inner_size(w, h)
        .visible(true)
        .focused(true)
        .build()
        .map_err(|e| format!("Failed to create the overlay: {e}"))?;
    Ok(())
}

/// Pass a captured image to the main window (editor) and bring the window to the front.
fn deliver_to_editor(app: &AppHandle, img: &RgbaImage) -> Result<(), String> {
    let payload = CapturePayload {
        data_url: capture::to_data_url(img)?,
        width: img.width(),
        height: img.height(),
    };
    // Keep the latest capture so the editor can recover it on (re)mount.
    {
        let state: State<AppData> = app.state();
        *state.last_capture.lock().unwrap() = Some(payload.clone());
    }
    let main = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let _ = main.show();
    let _ = main.unminimize();
    let _ = main.set_focus();
    main.emit("capture-image", payload)
        .map_err(|e| format!("Failed to deliver the image: {e}"))?;
    Ok(())
}

/// Close the overlay window.
fn close_overlay(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.close();
    }
}

// ---------------------------------------------------------------------------
// Tauri commands (invoked from the frontend)
// ---------------------------------------------------------------------------

/// Return the state the overlay webview loads at startup.
#[tauri::command]
fn get_overlay_state(state: State<AppData>) -> Option<OverlayState> {
    state.overlay.lock().unwrap().clone()
}

/// Return the most recent capture so the editor can restore it on (re)mount.
#[tauri::command]
fn get_last_capture(state: State<AppData>) -> Option<CapturePayload> {
    state.last_capture.lock().unwrap().clone()
}

/// Confirm region selection. Receives ratios (0..1) and crops the frozen image in physical pixels.
#[tauri::command]
fn finish_region(
    app: AppHandle,
    state: State<AppData>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let frozen = state
        .frozen
        .lock()
        .unwrap()
        .take()
        .ok_or("Capture image not found")?;
    let (iw, ih) = (frozen.width(), frozen.height());
    let cx = (x.max(0.0) * iw as f64).round() as u32;
    let cy = (y.max(0.0) * ih as f64).round() as u32;
    let cw = ((width * iw as f64).round() as u32).min(iw.saturating_sub(cx));
    let ch = ((height * ih as f64).round() as u32).min(ih.saturating_sub(cy));

    if cw == 0 || ch == 0 {
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || close_overlay(&app2));
        return Ok(());
    }

    let cropped = image::imageops::crop_imm(&frozen, cx, cy, cw, ch).to_image();
    let app2 = app.clone();
    app.run_on_main_thread(move || {
        close_overlay(&app2);
        if let Err(e) = deliver_to_editor(&app2, &cropped) {
            notify(&app2, &e);
        }
    })
    .map_err(|e| e.to_string())
}

/// Confirm window selection. Captures the target window directly via xcap.
#[tauri::command]
fn finish_window(app: AppHandle, id: u32) -> Result<(), String> {
    let list = xcap::Window::all().map_err(|e| format!("Failed to get the window list: {e}"))?;
    let win = list
        .into_iter()
        .find(|w| w.id().unwrap_or(0) == id)
        .ok_or("Target window not found")?;
    let img = win
        .capture_image()
        .map_err(|e| format!("Failed to capture the window: {e}"))?;

    let app2 = app.clone();
    app.run_on_main_thread(move || {
        close_overlay(&app2);
        if let Err(e) = deliver_to_editor(&app2, &img) {
            notify(&app2, &e);
        }
    })
    .map_err(|e| e.to_string())
}

/// Cancel and close the overlay (e.g. Esc).
#[tauri::command]
fn cancel_overlay(app: AppHandle) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || close_overlay(&app2));
}

/// Capture trigger from sources other than the editor or tray (for future UI).
#[tauri::command]
fn start_capture(app: AppHandle, mode: String) {
    let m = match mode.as_str() {
        "fullscreen" => CaptureMode::Fullscreen,
        "window" => CaptureMode::Window,
        _ => CaptureMode::Region,
    };
    trigger(&app, m);
}

/// Write a base64 PNG to a file via the save dialog (S-01). Returns true if saved.
#[tauri::command]
fn save_png(app: AppHandle, base64: String) -> Result<bool, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64.as_bytes())
        .map_err(|e| format!("Failed to decode the image: {e}"))?;
    let path = app
        .dialog()
        .file()
        .add_filter("PNG image", &["png"])
        .set_file_name("screenshot.png")
        .blocking_save_file();
    match path {
        Some(p) => {
            let path = p.into_path().map_err(|e| e.to_string())?;
            std::fs::write(&path, &bytes).map_err(|e| format!("Failed to save: {e}"))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Paths returned for drag-out: the full-resolution file to drop, and a small
/// thumbnail used as the drag image (the full image would be huge as a cursor).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DragFiles {
    path: String,
    icon: String,
}

/// Write a base64 PNG to a temp file and generate a small drag-image thumbnail
/// (for drag-out S-03). Returns both paths.
#[tauri::command]
fn save_temp_png(base64: String) -> Result<DragFiles, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64.as_bytes())
        .map_err(|e| format!("Failed to decode the image: {e}"))?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir();

    let path = dir.join(format!("cheky-{ts}.png"));
    std::fs::write(&path, &bytes).map_err(|e| format!("Failed to write the temp file: {e}"))?;

    // Downscaled thumbnail for the drag cursor image (keeps aspect ratio).
    let img = image::load_from_memory(&bytes).map_err(|e| format!("Failed to load the image: {e}"))?;
    let icon_path = dir.join(format!("cheky-{ts}-icon.png"));
    img.thumbnail(220, 220)
        .save(&icon_path)
        .map_err(|e| format!("Failed to write the drag thumbnail: {e}"))?;

    Ok(DragFiles {
        path: path.to_string_lossy().into_owned(),
        icon: icon_path.to_string_lossy().into_owned(),
    })
}

/// Copy a base64 PNG to the clipboard as an image (S-02).
#[tauri::command]
fn copy_png(app: AppHandle, base64: String) -> Result<(), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64.as_bytes())
        .map_err(|e| format!("Failed to decode the image: {e}"))?;
    let image = Image::from_bytes(&bytes).map_err(|e| format!("Failed to load the image: {e}"))?;
    app.clipboard()
        .write_image(&image)
        .map_err(|e| format!("Failed to copy to the clipboard: {e}"))
}

// ---------------------------------------------------------------------------
// Tray
// ---------------------------------------------------------------------------

/// Build and install the application menu.
///
/// The default Tauri menu's Quit item uses the native `terminate:` selector, which
/// bypasses our `ExitRequested` handler and quits on ⌘Q. We replace the menu so ⌘Q
/// maps to our own `hide-window` item (hide, don't quit). An Edit submenu is kept so
/// standard text shortcuts (copy/paste/undo/select-all) still work while editing.
fn build_app_menu(app: &AppHandle) -> tauri::Result<()> {
    let hide_window =
        MenuItem::with_id(app, "hide-window", "Close Window", true, Some("CmdOrCtrl+Q"))?;
    let app_menu = SubmenuBuilder::new(app, "cheky")
        .about(None)
        .separator()
        .item(&hide_window)
        .build()?;
    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let menu = MenuBuilder::new(app).item(&app_menu).item(&edit_menu).build()?;
    app.set_menu(menu)?;
    Ok(())
}

/// Holds the "Launch at Login" tray item so its checkmark can be updated on toggle.
struct AutostartItem(CheckMenuItem<Wry>);

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let region = MenuItem::with_id(app, "region", "Capture a Selected Region", true, None::<&str>)?;
    let fullscreen = MenuItem::with_id(app, "fullscreen", "Capture Full Screen", true, None::<&str>)?;
    let window = MenuItem::with_id(app, "window", "Capture a Window", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let editor = MenuItem::with_id(app, "editor", "Open Editor", true, None::<&str>)?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Launch at Login",
        true,
        autostart_on,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit cheky", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &region,
            &fullscreen,
            &window,
            &sep1,
            &editor,
            &autostart,
            &sep2,
            &quit,
        ],
    )?;
    app.manage(AutostartItem(autostart.clone()));

    let icon: Image = app
        .default_window_icon()
        .cloned()
        .expect("Default window icon not found");

    TrayIconBuilder::with_id("cheky-tray")
        .icon(icon)
        .tooltip("cheky — Screenshot")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "region" => trigger(app, CaptureMode::Region),
            "fullscreen" => trigger(app, CaptureMode::Fullscreen),
            "window" => trigger(app, CaptureMode::Window),
            "editor" => {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.unminimize();
                    let _ = main.set_focus();
                }
            }
            "autostart" => {
                let mgr = app.autolaunch();
                let enabled = mgr.is_enabled().unwrap_or(false);
                let _ = if enabled { mgr.disable() } else { mgr.enable() };
                let now = mgr.is_enabled().unwrap_or(!enabled);
                if let Some(item) = app.try_state::<AutostartItem>() {
                    let _ = item.0.set_checked(now);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .on_menu_event(|app, event| {
            // App-menu ⌘Q → hide instead of quit (keeps cheky resident).
            if event.id().as_ref() == "hide-window" {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.hide();
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if *sc == shortcut(Code::Digit3) {
                        trigger(app, CaptureMode::Fullscreen);
                    } else if *sc == shortcut(Code::Digit4) {
                        trigger(app, CaptureMode::Region);
                    } else if *sc == shortcut(Code::Digit5) {
                        // Spec 3.5: capture-type chooser. In the MVP, region selection is the default action.
                        trigger(app, CaptureMode::Region);
                    }
                })
                .build(),
        )
        .manage(AppData::default())
        .invoke_handler(tauri::generate_handler![
            get_overlay_state,
            get_last_capture,
            finish_region,
            finish_window,
            cancel_overlay,
            start_capture,
            save_png,
            save_temp_png,
            copy_png,
        ])
        .setup(|app| {
            // Menu-bar resident app: no Dock icon, lives in the tray.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle();

            // Closing the editor must not quit the app — just hide it so cheky stays
            // resident in the menu bar (the hidden `main` window keeps the app alive).
            if let Some(main) = handle.get_webview_window("main") {
                let main_for_event = main.clone();
                main.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = main_for_event.hide();
                    }
                });
            }

            // ⌘⇧3/4/5 conflict with the macOS built-in screenshots, so register may fail.
            // Even on failure, let the app launch so it can be operated from the tray (warn only).
            let gs = handle.global_shortcut();
            for code in [Code::Digit3, Code::Digit4, Code::Digit5] {
                if let Err(e) = gs.register(shortcut(code)) {
                    eprintln!(
                        "[cheky] Failed to register global shortcut (may conflict with the OS built-in): {e}"
                    );
                }
            }
            build_app_menu(handle)?;
            build_tray(handle)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Keep cheky resident on ⌘Q / app-menu Quit (code is None). Only the
            // tray "Quit cheky" — which calls `app.exit(0)` (code is Some) — really quits.
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    if let Some(main) = app.get_webview_window("main") {
                        let _ = main.hide();
                    }
                }
            }
        });
}
