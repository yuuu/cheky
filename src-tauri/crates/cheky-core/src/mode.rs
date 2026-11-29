//! Capture types.

use serde::Serialize;

/// Capture type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    Fullscreen,
    Region,
    Window,
}

impl CaptureMode {
    pub const ALL: [CaptureMode; 3] = [CaptureMode::Region, CaptureMode::Fullscreen, CaptureMode::Window];

    /// Parse the name used across the IPC boundary (`"fullscreen" | "region" | "window"`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "fullscreen" => Some(Self::Fullscreen),
            "region" => Some(Self::Region),
            "window" => Some(Self::Window),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fullscreen => "fullscreen",
            Self::Region => "region",
            Self::Window => "window",
        }
    }

    /// Whether this mode goes through the selection overlay before reaching the editor.
    pub fn needs_overlay(self) -> bool {
        !matches!(self, Self::Fullscreen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_round_trips() {
        for m in CaptureMode::ALL {
            assert_eq!(CaptureMode::from_name(m.as_str()), Some(m));
        }
    }

    #[test]
    fn unknown_name_is_rejected() {
        assert_eq!(CaptureMode::from_name(""), None);
        assert_eq!(CaptureMode::from_name("Region"), None);
        assert_eq!(CaptureMode::from_name("scroll"), None);
    }

    #[test]
    fn serializes_as_lowercase_name() {
        for m in CaptureMode::ALL {
            assert_eq!(serde_json::to_string(&m).unwrap(), format!("\"{}\"", m.as_str()));
        }
    }

    #[test]
    fn only_fullscreen_skips_the_overlay() {
        assert!(!CaptureMode::Fullscreen.needs_overlay());
        assert!(CaptureMode::Region.needs_overlay());
        assert!(CaptureMode::Window.needs_overlay());
    }
}
