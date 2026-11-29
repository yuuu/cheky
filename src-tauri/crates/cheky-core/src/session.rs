//! Capture session state machine.
//!
//! Only one capture may be in flight at a time. Without this, repeated shortcut presses
//! start overlapping captures: the second one may screenshot the first overlay, and both
//! race to create the `overlay` window ("a webview with label `overlay` already exists").
//!
//! ```text
//!   Idle ──begin(mode)──▶ Capturing(mode) ──start_selecting()──▶ Selecting(mode)
//!     ▲                        │ (fullscreen done / error)            │ (confirm / cancel / error)
//!     └────────── end() ───────┴──────────────────────────────────────┘
//! ```

use crate::CaptureMode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// No capture in progress; a trigger may start one.
    #[default]
    Idle,
    /// Hiding windows / taking the screenshot.
    Capturing(CaptureMode),
    /// The overlay is shown and waiting for the user's region/window selection.
    Selecting(CaptureMode),
}

#[derive(Debug, Default)]
pub struct CaptureSession {
    phase: Phase,
}

impl CaptureSession {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_idle(&self) -> bool {
        self.phase == Phase::Idle
    }

    /// Start a capture. Returns `false` and leaves the state unchanged if one is already in progress.
    pub fn begin(&mut self, mode: CaptureMode) -> bool {
        if !self.is_idle() {
            return false;
        }
        self.phase = Phase::Capturing(mode);
        true
    }

    /// The frozen screenshot is ready and the overlay is being shown. Returns `false`
    /// (no change) unless a region/window capture is currently in the `Capturing` phase.
    pub fn start_selecting(&mut self) -> bool {
        match self.phase {
            Phase::Capturing(mode) if mode.needs_overlay() => {
                self.phase = Phase::Selecting(mode);
                true
            }
            _ => false,
        }
    }

    /// The capture finished, was cancelled, or failed. Always returns to `Idle`.
    pub fn end(&mut self) {
        self.phase = Phase::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CaptureMode::*;

    #[test]
    fn starts_idle() {
        assert_eq!(CaptureSession::default().phase(), Phase::Idle);
    }

    #[test]
    fn region_flow() {
        let mut s = CaptureSession::default();
        assert!(s.begin(Region));
        assert_eq!(s.phase(), Phase::Capturing(Region));
        assert!(s.start_selecting());
        assert_eq!(s.phase(), Phase::Selecting(Region));
        s.end();
        assert!(s.is_idle());
    }

    #[test]
    fn repeated_triggers_are_ignored_while_busy() {
        let mut s = CaptureSession::default();
        assert!(s.begin(Region));
        assert!(!s.begin(Region), "second press while capturing");
        assert!(!s.begin(Fullscreen));
        assert!(s.start_selecting());
        assert!(!s.begin(Region), "press while the overlay is shown");
        assert!(!s.begin(Window));
        assert_eq!(s.phase(), Phase::Selecting(Region));
    }

    #[test]
    fn can_capture_again_after_end() {
        let mut s = CaptureSession::default();
        assert!(s.begin(Window));
        s.end();
        assert!(s.begin(Fullscreen));
    }

    #[test]
    fn fullscreen_never_enters_selecting() {
        let mut s = CaptureSession::default();
        assert!(s.begin(Fullscreen));
        assert!(!s.start_selecting());
        assert_eq!(s.phase(), Phase::Capturing(Fullscreen));
    }

    #[test]
    fn start_selecting_requires_capturing() {
        let mut s = CaptureSession::default();
        assert!(!s.start_selecting());
        assert!(s.begin(Region));
        assert!(s.start_selecting());
        assert!(!s.start_selecting());
    }

    #[test]
    fn end_is_idempotent() {
        let mut s = CaptureSession::default();
        s.end();
        s.end();
        assert!(s.is_idle());
    }
}
