//! Screen Recording (TCC) permission guidance shown when a capture is attempted without access.

/// Opens System Settings → Privacy & Security → Screen Recording.
pub const SCREEN_RECORDING_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

pub const SCREEN_RECORDING_TITLE: &str = "Screen Recording permission required";

pub const SCREEN_RECORDING_MESSAGE: &str = "cheky needs Screen Recording permission to take screenshots.\n\n\
     Click \"Open System Settings\", turn on cheky under Privacy & Security → Screen Recording, \
     then quit and reopen cheky (macOS applies the permission only after a restart).";

pub const OPEN_SETTINGS_LABEL: &str = "Open System Settings";

pub const CANCEL_LABEL: &str = "Cancel";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_url_targets_screen_capture_pane() {
        assert!(SCREEN_RECORDING_SETTINGS_URL.starts_with("x-apple.systempreferences:"));
        assert!(SCREEN_RECORDING_SETTINGS_URL.ends_with("?Privacy_ScreenCapture"));
    }

    #[test]
    fn message_explains_restart_and_button() {
        assert!(SCREEN_RECORDING_MESSAGE.contains(OPEN_SETTINGS_LABEL));
        assert!(SCREEN_RECORDING_MESSAGE.contains("reopen"));
    }
}
