//! Low-level screen capture and image encoding (xcap / image).
//!
//! Note on xcap's coordinate systems:
//! - `Monitor::{x,y,width,height}` and `Window::{x,y,width,height}` return **logical points**
//!   (derived from CGDisplayBounds).
//! - `capture_image()` returns an image in **physical pixels** (points × scale_factor on Retina).
//! To absorb this difference, region cropping receives ratios (0..1) from the frontend and
//! multiplies them by the physical pixel image size to crop.

use base64::Engine;
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder, RgbaImage};
use xcap::Monitor;

/// Position and size of a monitor, in logical points.
pub struct MonInfo {
    pub x: i32,
    pub y: i32,
    pub logical_w: u32,
    pub logical_h: u32,
}

/// Get the primary monitor. Falls back to the first monitor if `is_primary` is not found.
fn primary_monitor() -> Result<Monitor, String> {
    let monitors = Monitor::all().map_err(|e| format!("Failed to get monitors: {e}"))?;
    if monitors.is_empty() {
        return Err("No available monitor found".into());
    }
    let idx = monitors
        .iter()
        .position(|m| m.is_primary().unwrap_or(false))
        .unwrap_or(0);
    monitors
        .into_iter()
        .nth(idx)
        .ok_or_else(|| "Failed to get monitor".into())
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
/// monitor info (logical points). This is what makes capture work on whichever
/// display the user is currently using.
pub fn capture_active() -> Result<(RgbaImage, MonInfo), String> {
    let m = active_monitor()?;
    let info = MonInfo {
        x: m.x().unwrap_or(0),
        y: m.y().unwrap_or(0),
        logical_w: m.width().unwrap_or(0),
        logical_h: m.height().unwrap_or(0),
    };
    let img = m.capture_image().map_err(|e| {
        format!(
            "Failed to capture the screen. \
             Please allow cheky under System Settings → Privacy & Security → Screen Recording. ({e})"
        )
    })?;
    Ok((img, info))
}

/// Encode an RgbaImage into PNG bytes.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
        .map_err(|e| format!("Failed to encode to PNG: {e}"))?;
    Ok(buf)
}

/// Convert an RgbaImage into a `data:image/png;base64,...` Data URL.
pub fn to_data_url(img: &RgbaImage) -> Result<String, String> {
    let png = encode_png(img)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Ok(format!("data:image/png;base64,{b64}"))
}
