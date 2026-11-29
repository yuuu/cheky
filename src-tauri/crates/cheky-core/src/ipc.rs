//! Payloads that cross the IPC boundary. Field names are serialized in camelCase and
//! must match the TypeScript types in `src/lib/ipc.ts`.

use serde::Serialize;

use crate::CaptureMode;

/// A window highlighted in the overlay (logical points, relative to the captured monitor's origin).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// State passed to the overlay webview.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayState {
    /// `Region` or `Window` (serialized as `"region" | "window"`).
    pub mode: CaptureMode,
    /// The frozen background screenshot (Data URL).
    pub data_url: String,
    /// Logical size of the captured monitor (used to scale the window highlight frames).
    pub monitor_width: u32,
    pub monitor_height: u32,
    /// Target windows when in window mode.
    pub windows: Vec<WindowInfo>,
}

/// Capture result passed to the editor webview.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturePayload {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

/// Paths returned for drag-out: the full-resolution file to drop, and a small
/// thumbnail used as the drag image (the full image would be huge as a cursor).
#[derive(Clone, Debug, Serialize)]
pub struct DragFiles {
    pub path: String,
    pub icon: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn overlay_state_uses_camel_case() {
        let s = OverlayState {
            mode: CaptureMode::Window,
            data_url: "data:".into(),
            monitor_width: 1512,
            monitor_height: 982,
            windows: vec![WindowInfo { id: 7, title: "T".into(), x: -1, y: 2, width: 3, height: 4 }],
        };
        assert_eq!(
            to_value(&s).unwrap(),
            json!({
                "mode": "window",
                "dataUrl": "data:",
                "monitorWidth": 1512,
                "monitorHeight": 982,
                "windows": [{ "id": 7, "title": "T", "x": -1, "y": 2, "width": 3, "height": 4 }]
            })
        );
    }

    #[test]
    fn capture_payload_uses_camel_case() {
        let p = CapturePayload { data_url: "d".into(), width: 10, height: 20 };
        assert_eq!(to_value(&p).unwrap(), json!({ "dataUrl": "d", "width": 10, "height": 20 }));
    }

    #[test]
    fn drag_files_shape() {
        let d = DragFiles { path: "/a.png".into(), icon: "/a-icon.png".into() };
        assert_eq!(to_value(&d).unwrap(), json!({ "path": "/a.png", "icon": "/a-icon.png" }));
    }
}
