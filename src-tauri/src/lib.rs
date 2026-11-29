//! cheky backend.
//!
//! Responsibility split (spec 3.6):
//! - Heavy work and OS integration (capture / global shortcuts / tray / saving / copying) live on the Rust side.
//! - Annotation rendering and non-destructive editing live on the WebView (Svelte + Konva) side.
//!
//! Window layout:
//! - `main`    : the annotation editor. Hidden at startup. Shown when a capture completes, with the image passed via an event.
//! - `overlay` : a transparent, always-on-top window for region/window selection. Created on the first
//!   region/window capture and then kept hidden between captures.
//!   Both windows load the same index.html and switch their content based on `getCurrentWindow().label`.
//!
//! Modules:
//! - `capture`   : xcap (OS) capture
//! - `flow`      : trigger → capture → overlay → editor, guarded by the capture session
//! - `commands`  : `#[tauri::command]`s
//! - `shortcuts` : global shortcuts
//! - `tray`      : app menu + tray
//! - `state`     : shared `AppData`
//!
//! Platform-independent logic (and its unit tests) lives in the `cheky-core` crate.

mod capture;
mod commands;
mod flow;
mod shortcuts;
mod state;
mod tray;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .on_menu_event(|app, event| {
            // App-menu ⌘Q → hide instead of quit (keeps cheky resident).
            if event.id().as_ref() == tray::HIDE_WINDOW_ID {
                if let Some(main) = app.get_webview_window(flow::MAIN_LABEL) {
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
        .plugin(shortcuts::plugin())
        .manage(state::AppData::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_overlay_state,
            commands::get_last_capture,
            commands::finish_region,
            commands::finish_window,
            commands::cancel_overlay,
            commands::start_capture,
            commands::save_png,
            commands::save_temp_png,
            commands::copy_png,
        ])
        .setup(|app| {
            // Menu-bar resident app: no Dock icon, lives in the tray.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle();

            // Closing the editor must not quit the app — just hide it so cheky stays
            // resident in the menu bar (the hidden `main` window keeps the app alive).
            if let Some(main) = handle.get_webview_window(flow::MAIN_LABEL) {
                let main_for_event = main.clone();
                main.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = main_for_event.hide();
                    }
                });
            }

            shortcuts::register_all(handle);
            tray::build_app_menu(handle)?;
            tray::build_tray(handle)?;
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
                    if let Some(main) = app.get_webview_window(flow::MAIN_LABEL) {
                        let _ = main.hide();
                    }
                }
            }
        });
}
