//! Global shortcut registration, driven by `cheky_core::shortcuts::BINDINGS`.

use cheky_core::shortcuts::BINDINGS;
use cheky_core::CaptureMode;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::flow;

/// The capture mode bound to `shortcut`, if any.
fn mode_for(shortcut: &Shortcut) -> Option<CaptureMode> {
    BINDINGS
        .iter()
        .find(|b| b.accelerator.parse::<Shortcut>().ok().as_ref() == Some(shortcut))
        .map(|b| b.mode)
}

/// The global-shortcut plugin with a handler that starts the bound capture.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if let Some(mode) = mode_for(shortcut) {
                flow::trigger(app, mode);
            }
        })
        .build()
}

/// Register every binding. Failures (e.g. a key taken by the OS or another app) are
/// intentionally non-fatal: the app still starts and captures stay available from the tray.
pub fn register_all(app: &AppHandle) {
    let gs = app.global_shortcut();
    for b in BINDINGS {
        if let Err(e) = gs.register(b.accelerator) {
            eprintln!("[cheky] Failed to register global shortcut {} ({:?}): {e}", b.accelerator, b.mode);
        }
    }
}
