//! Coordinate math for region cropping and window selection.
//!
//! xcap reports monitor / window geometry in **logical points**, while captured images are
//! in **physical pixels**. Region cropping therefore takes fractions (0..1) of the monitor
//! and multiplies them by the physical image size, which is resolution-independent.

use crate::ipc::WindowInfo;

/// A monitor's position and size in logical points (CGDisplayBounds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A rectangle in physical pixels of a captured image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Convert a fractional selection (0..1 of the monitor) to a pixel rect inside an
/// `img_w × img_h` image. The result is clamped to the image; `None` if it is empty
/// (zero-size, fully outside, or non-finite input).
pub fn crop_rect(x: f64, y: f64, width: f64, height: f64, img_w: u32, img_h: u32) -> Option<PixelRect> {
    let to_px = |frac: f64, size: u32| -> u32 {
        if !frac.is_finite() {
            return 0;
        }
        // `as u32` saturates (negative → 0), and we clamp to the image size.
        ((frac * size as f64).round() as u32).min(size)
    };
    let cx = to_px(x.max(0.0), img_w);
    let cy = to_px(y.max(0.0), img_h);
    let cw = to_px(width, img_w).min(img_w - cx);
    let ch = to_px(height, img_h).min(img_h - cy);
    (cw > 0 && ch > 0).then_some(PixelRect { x: cx, y: cy, width: cw, height: ch })
}

/// A window as reported by the OS (logical points, global coordinates).
#[derive(Clone, Debug, Default)]
pub struct WindowCandidate {
    pub id: u32,
    pub title: String,
    pub app_name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
}

/// Pick the windows that can be selected in the overlay for `monitor`:
/// visible, non-empty, intersecting the monitor, and not owned by `exclude_app`
/// (cheky itself). Coordinates are converted to be relative to the monitor's origin.
/// Untitled windows fall back to their app name.
pub fn selectable_windows(
    candidates: impl IntoIterator<Item = WindowCandidate>,
    monitor: Bounds,
    exclude_app: &str,
) -> Vec<WindowInfo> {
    candidates
        .into_iter()
        .filter(|w| !w.minimized && w.width > 0 && w.height > 0 && w.app_name != exclude_app)
        .filter_map(|w| {
            let rx = w.x - monitor.x;
            let ry = w.y - monitor.y;
            let outside = rx >= monitor.width as i32
                || ry >= monitor.height as i32
                || rx + w.width as i32 <= 0
                || ry + w.height as i32 <= 0;
            if outside {
                return None;
            }
            Some(WindowInfo {
                id: w.id,
                title: if w.title.is_empty() { w.app_name } else { w.title },
                x: rx,
                y: ry,
                width: w.width,
                height: w.height,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(x: u32, y: u32, width: u32, height: u32) -> Option<PixelRect> {
        Some(PixelRect { x, y, width, height })
    }

    #[test]
    fn crop_scales_fractions_to_physical_pixels() {
        // A 2x Retina capture: fractions are independent of the scale factor.
        assert_eq!(crop_rect(0.25, 0.5, 0.5, 0.25, 2000, 1000), px(500, 500, 1000, 250));
    }

    #[test]
    fn crop_full_image() {
        assert_eq!(crop_rect(0.0, 0.0, 1.0, 1.0, 300, 200), px(0, 0, 300, 200));
    }

    #[test]
    fn crop_clamps_to_image_edges() {
        assert_eq!(crop_rect(0.9, 0.9, 0.5, 0.5, 100, 100), px(90, 90, 10, 10));
        assert_eq!(crop_rect(-0.2, -0.1, 0.5, 0.5, 100, 100), px(0, 0, 50, 50));
    }

    #[test]
    fn crop_empty_or_outside_is_none() {
        assert_eq!(crop_rect(0.1, 0.1, 0.0, 0.5, 100, 100), None);
        assert_eq!(crop_rect(0.1, 0.1, 0.001, 0.5, 100, 100), None); // rounds to 0 px
        assert_eq!(crop_rect(1.0, 0.0, 0.5, 0.5, 100, 100), None);
        assert_eq!(crop_rect(1.5, 0.0, 0.5, 0.5, 100, 100), None);
        assert_eq!(crop_rect(0.0, 0.0, -1.0, 0.5, 100, 100), None);
    }

    #[test]
    fn crop_rejects_non_finite_input() {
        assert_eq!(crop_rect(0.0, 0.0, f64::NAN, 0.5, 100, 100), None);
        assert_eq!(crop_rect(f64::NAN, 0.0, 0.5, 0.5, 100, 100), px(0, 0, 50, 50));
        assert_eq!(crop_rect(0.0, 0.0, f64::INFINITY, 0.5, 100, 100), None);
    }

    #[test]
    fn crop_empty_image_is_none() {
        assert_eq!(crop_rect(0.0, 0.0, 1.0, 1.0, 0, 0), None);
    }

    const MON: Bounds = Bounds { x: 1512, y: 0, width: 1920, height: 1080 };

    fn win(id: u32, x: i32, y: i32, width: u32, height: u32) -> WindowCandidate {
        WindowCandidate {
            id,
            title: format!("w{id}"),
            app_name: "App".into(),
            x,
            y,
            width,
            height,
            minimized: false,
        }
    }

    fn ids(list: &[WindowInfo]) -> Vec<u32> {
        list.iter().map(|w| w.id).collect()
    }

    #[test]
    fn windows_are_made_relative_to_the_monitor() {
        let out = selectable_windows([win(1, 1612, 50, 800, 600)], MON, "cheky");
        assert_eq!(out, vec![WindowInfo { id: 1, title: "w1".into(), x: 100, y: 50, width: 800, height: 600 }]);
    }

    #[test]
    fn windows_outside_the_monitor_are_dropped() {
        let out = selectable_windows(
            [
                win(1, 0, 0, 1512, 900),         // entirely on the left display
                win(2, 1512 + 1920, 0, 100, 100), // starts at the right edge
                win(3, 1600, 1080, 100, 100),    // starts at the bottom edge
                win(4, 1600, -100, 100, 100),    // ends exactly at the top edge
                win(5, 1400, 10, 200, 100),      // straddles the left edge → kept
            ],
            MON,
            "cheky",
        );
        assert_eq!(ids(&out), vec![5]);
        assert_eq!(out[0].x, -112);
    }

    #[test]
    fn minimized_empty_and_own_windows_are_dropped() {
        let mut minimized = win(1, 1600, 10, 100, 100);
        minimized.minimized = true;
        let mut own = win(2, 1600, 10, 100, 100);
        own.app_name = "cheky".into();
        let out = selectable_windows(
            [minimized, own, win(3, 1600, 10, 0, 100), win(4, 1600, 10, 100, 0), win(5, 1600, 10, 1, 1)],
            MON,
            "cheky",
        );
        assert_eq!(ids(&out), vec![5]);
    }

    #[test]
    fn untitled_windows_fall_back_to_app_name() {
        let mut w = win(1, 1600, 10, 100, 100);
        w.title.clear();
        w.app_name = "Finder".into();
        assert_eq!(selectable_windows([w], MON, "cheky")[0].title, "Finder");
    }
}
