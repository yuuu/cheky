//! Global shortcut bindings (single source of truth for the Rust side).
//!
//! Accelerator strings are parsed by both `tauri-plugin-global-shortcut` (global hotkeys)
//! and the tray menu (to display the key equivalent). Keep `src/lib/shortcuts.ts` in sync.
//!
//! ⌘⇧3 / ⌘⇧4 are deliberately not used: they are macOS's own full-screen / region
//! screenshot keys and the system usually wins, leaving cheky's binding dead.

use crate::CaptureMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub mode: CaptureMode,
    /// Accelerator in Tauri syntax, e.g. `"CmdOrCtrl+Shift+5"`.
    pub accelerator: &'static str,
}

pub const BINDINGS: [Binding; 3] = [
    Binding { mode: CaptureMode::Region, accelerator: "CmdOrCtrl+Shift+5" },
    Binding { mode: CaptureMode::Fullscreen, accelerator: "CmdOrCtrl+Shift+6" },
    Binding { mode: CaptureMode::Window, accelerator: "CmdOrCtrl+Shift+7" },
];

/// The accelerator bound to `mode`, if any.
pub fn accelerator_for(mode: CaptureMode) -> Option<&'static str> {
    BINDINGS.iter().find(|b| b.mode == mode).map(|b| b.accelerator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_capture_mode_has_a_shortcut() {
        for m in CaptureMode::ALL {
            assert!(accelerator_for(m).is_some(), "{m:?} has no shortcut");
        }
    }

    #[test]
    fn modes_and_accelerators_are_unique() {
        let modes: HashSet<_> = BINDINGS.iter().map(|b| b.mode).collect();
        let accels: HashSet<_> = BINDINGS.iter().map(|b| b.accelerator.to_ascii_lowercase()).collect();
        assert_eq!(modes.len(), BINDINGS.len());
        assert_eq!(accels.len(), BINDINGS.len());
    }

    #[test]
    fn avoids_macos_builtin_screenshot_keys() {
        for b in BINDINGS {
            let a = b.accelerator.to_ascii_lowercase();
            assert!(a != "cmdorctrl+shift+3" && a != "cmdorctrl+shift+4", "{a} collides with macOS");
        }
    }
}
