/**
 * Payloads and event names shared with the Rust backend.
 * Must match `cheky_core::ipc` (serialized in camelCase) and `src-tauri/src/flow.rs`.
 */

export type CaptureMode = "region" | "fullscreen" | "window";

/** A selectable window (logical points, relative to the captured monitor's origin). */
export type WindowInfo = { id: number; title: string; x: number; y: number; width: number; height: number };

/** What the overlay renders; returned by `get_overlay_state` (null when idle). */
export type OverlayState = {
  mode: "region" | "window";
  dataUrl: string;
  monitorWidth: number;
  monitorHeight: number;
  windows: WindowInfo[];
};

/** A finished capture delivered to the editor. */
export type CapturePayload = { dataUrl: string; width: number; height: number };

/** Temp files written for drag-out. */
export type DragFiles = { path: string; icon: string };

/** Emitted to the editor with a `CapturePayload`. */
export const CAPTURE_IMAGE_EVENT = "capture-image";
/** Emitted to the overlay when it should re-read `get_overlay_state`. */
export const OVERLAY_REFRESH_EVENT = "overlay-refresh";
