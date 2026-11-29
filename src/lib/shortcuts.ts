import type { CaptureMode } from "./ipc";

/**
 * Display labels for the global capture shortcuts.
 * Keep in sync with `BINDINGS` in `src-tauri/crates/cheky-core/src/shortcuts.rs`.
 */
export const CAPTURE_SHORTCUTS: Record<CaptureMode, string> = {
  region: "⌘⇧5",
  fullscreen: "⌘⇧6",
  window: "⌘⇧7",
};
