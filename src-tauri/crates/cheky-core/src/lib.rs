//! Platform-independent core of cheky.
//!
//! Everything here is pure logic with no dependency on Tauri, xcap or macOS frameworks,
//! so it can be unit-tested on any host. The Tauri app (`cheky_lib`) wires these pieces
//! to the OS (capture, windows, dialogs, clipboard).

pub mod geometry;
pub mod imaging;
pub mod ipc;
pub mod mode;
pub mod permissions;
pub mod session;
pub mod shortcuts;

pub use mode::CaptureMode;
