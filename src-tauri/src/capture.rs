//! OS screen capture via xcap (monitor under the cursor, window list, single window).
//!
//! Note on xcap's coordinate systems:
//! - `Monitor::{x,y,width,height}` and `Window::{x,y,width,height}` return **logical points**
//!   (derived from CGDisplayBounds).
//! - `capture_image()` returns an image in **physical pixels** (points × scale_factor on Retina).
//!
//! The pure math on top of this (cropping, window filtering) lives in `cheky_core::geometry`.

use cheky_core::geometry::{Bounds, WindowCandidate};
use image::RgbaImage;
use xcap::{Monitor, Window};

/// Get the primary monitor. Falls back to the first monitor if `is_primary` is not found.
fn primary_monitor() -> Result<Monitor, String> {
    let monitors = Monitor::all().map_err(|e| format!("Failed to get monitors: {e}"))?;
    let idx = monitors
        .iter()
        .position(|m| m.is_primary().unwrap_or(false))
        .unwrap_or(0);
    monitors
        .into_iter()
        .nth(idx)
        .ok_or_else(|| "No available monitor found".into())
}

/// Global cursor position in CGDisplay coordinates (logical points), matching
/// `Monitor::{x,y}`. Used to pick the display the user is currently working on.
#[cfg(target_os = "macos")]
fn cursor_point() -> Option<(i32, i32)> {
    use core_graphics::event::CGEvent;
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let event = CGEvent::new(source).ok()?;
    let p = event.location();
    Some((p.x as i32, p.y as i32))
}

#[cfg(not(target_os = "macos"))]
fn cursor_point() -> Option<(i32, i32)> {
    None
}

/// The monitor under the cursor (multi-display). Falls back to the primary monitor.
fn active_monitor() -> Result<Monitor, String> {
    if let Some((x, y)) = cursor_point() {
        if let Ok(m) = Monitor::from_point(x, y) {
            return Ok(m);
        }
    }
    primary_monitor()
}

/// Capture the monitor under the cursor and return the image (physical pixels) and
/// the monitor bounds (logical points). This is what makes capture work on whichever
/// display the user is currently using.
pub fn capture_active() -> Result<(RgbaImage, Bounds), String> {
    let m = active_monitor()?;
    let bounds = Bounds {
        x: m.x().unwrap_or(0),
        y: m.y().unwrap_or(0),
        width: m.width().unwrap_or(0),
        height: m.height().unwrap_or(0),
    };
    let img = m.capture_image().map_err(|e| {
        format!(
            "Failed to capture the screen. \
             Please allow cheky under System Settings → Privacy & Security → Screen Recording. ({e})"
        )
    })?;
    Ok((img, bounds))
}

/// All on-screen windows as plain data (empty if the list cannot be read).
pub fn list_windows() -> Vec<WindowCandidate> {
    let Ok(list) = Window::all() else {
        return vec![];
    };
    list.into_iter()
        .map(|w| WindowCandidate {
            id: w.id().unwrap_or(0),
            title: w.title().unwrap_or_default(),
            app_name: w.app_name().unwrap_or_default(),
            x: w.x().unwrap_or(0),
            y: w.y().unwrap_or(0),
            width: w.width().unwrap_or(0),
            height: w.height().unwrap_or(0),
            minimized: w.is_minimized().unwrap_or(false),
        })
        .collect()
}

/// Capture a single window by id.
pub fn capture_window(id: u32) -> Result<RgbaImage, String> {
    let list = Window::all().map_err(|e| format!("Failed to get the window list: {e}"))?;
    let win = list
        .into_iter()
        .find(|w| w.id().unwrap_or(0) == id)
        .ok_or("Target window not found")?;
    win.capture_image()
        .map_err(|e| format!("Failed to capture the window: {e}"))
}
