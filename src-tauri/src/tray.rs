//! Application menu and the menu-bar (tray) icon.

use cheky_core::shortcuts::accelerator_for;
use cheky_core::CaptureMode;
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder},
    tray::TrayIconBuilder,
    AppHandle, Manager, Wry,
};
use tauri_plugin_autostart::ManagerExt;

use crate::flow;

/// Menu id of the app-menu item that hides the editor (bound to ⌘Q).
pub const HIDE_WINDOW_ID: &str = "hide-window";

/// Build and install the application menu.
///
/// The default Tauri menu's Quit item uses the native `terminate:` selector, which
/// bypasses our `ExitRequested` handler and quits on ⌘Q. We replace the menu so ⌘Q
/// maps to our own `hide-window` item (hide, don't quit). An Edit submenu is kept so
/// standard text shortcuts (copy/paste/undo/select-all) still work while editing.
pub fn build_app_menu(app: &AppHandle) -> tauri::Result<()> {
    let hide_window = MenuItem::with_id(app, HIDE_WINDOW_ID, "Close Window", true, Some("CmdOrCtrl+Q"))?;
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

/// A tray item that starts a capture; shows the global shortcut as its key equivalent.
fn capture_item(app: &AppHandle, mode: CaptureMode, label: &str) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, mode.as_str(), label, true, accelerator_for(mode))
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let region = capture_item(app, CaptureMode::Region, "Capture a Selected Region")?;
    let fullscreen = capture_item(app, CaptureMode::Fullscreen, "Capture Full Screen")?;
    let window = capture_item(app, CaptureMode::Window, "Capture a Window")?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let editor = MenuItem::with_id(app, "editor", "Open Editor", true, None::<&str>)?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(app, "autostart", "Launch at Login", true, autostart_on, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit cheky", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&region, &fullscreen, &window, &sep1, &editor, &autostart, &sep2, &quit],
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
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if let Some(mode) = CaptureMode::from_name(id) {
                flow::trigger(app, mode);
                return;
            }
            match id {
                "editor" => flow::show_editor(app),
                "autostart" => toggle_autostart(app),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .build(app)?;
    Ok(())
}

fn toggle_autostart(app: &AppHandle) {
    let mgr = app.autolaunch();
    let enabled = mgr.is_enabled().unwrap_or(false);
    let _ = if enabled { mgr.disable() } else { mgr.enable() };
    let now = mgr.is_enabled().unwrap_or(!enabled);
    if let Some(item) = app.try_state::<AutostartItem>() {
        let _ = item.0.set_checked(now);
    }
}
