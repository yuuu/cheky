/**
 * Geometry for the capture overlay (region drag-select and window hit-testing).
 * All rects are in viewport CSS px unless stated otherwise.
 */
import type { WindowInfo } from "./ipc";

export type Rect = { left: number; top: number; width: number; height: number };
export type Size = { width: number; height: number };
export type Dir = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export const HANDLES: Dir[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

/** Minimum selection size (each side) before it can be captured. */
export const MIN_SELECTION = 3;

/** Size of the "Start over / Capture" button bar, used to keep it on screen. */
export const ACTIONS_BAR = { width: 176, height: 46, gap: 10, margin: 8 };

export function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

/** Build a rect from two (possibly swapped) edges, clamped to the viewport. */
export function normalize(l: number, t: number, r: number, b: number, view: Size): Rect {
  l = clamp(l, 0, view.width);
  r = clamp(r, 0, view.width);
  t = clamp(t, 0, view.height);
  b = clamp(b, 0, view.height);
  return { left: Math.min(l, r), top: Math.min(t, b), width: Math.abs(r - l), height: Math.abs(b - t) };
}

/** Move a selection by (dx, dy), keeping it fully inside the viewport. */
export function moveRect(start: Rect, dx: number, dy: number, view: Size): Rect {
  return {
    left: clamp(start.left + dx, 0, view.width - start.width),
    top: clamp(start.top + dy, 0, view.height - start.height),
    width: start.width,
    height: start.height,
  };
}

/** Resize a selection by dragging the `dir` handle by (dx, dy). Dragging past the opposite edge flips it. */
export function resizeRect(start: Rect, dir: Dir, dx: number, dy: number, view: Size): Rect {
  let l = start.left;
  let t = start.top;
  let r = start.left + start.width;
  let b = start.top + start.height;
  if (dir.includes("w")) l += dx;
  if (dir.includes("e")) r += dx;
  if (dir.includes("n")) t += dy;
  if (dir.includes("s")) b += dy;
  return normalize(l, t, r, b, view);
}

/** Whether the selection is big enough to capture. */
export function isReady(sel: Rect | null): sel is Rect {
  return !!sel && sel.width >= MIN_SELECTION && sel.height >= MIN_SELECTION;
}

/** The selection as fractions (0..1) of the viewport, as `finish_region` expects. */
export function toFractions(sel: Rect, view: Size) {
  return {
    x: sel.left / view.width,
    y: sel.top / view.height,
    width: sel.width / view.width,
    height: sel.height / view.height,
  };
}

/** Selection size in physical pixels of the screenshot, e.g. "200 × 100". */
export function physicalLabel(sel: Rect, naturalWidth: number, viewWidth: number): string {
  const ratio = naturalWidth && viewWidth ? naturalWidth / viewWidth : 1;
  return `${Math.round(sel.width * ratio)} × ${Math.round(sel.height * ratio)}`;
}

/** Where to put the action bar: right-aligned below the selection, or above it near the bottom edge. */
export function actionsPosition(sel: Rect, view: Size): { left: number; top: number } {
  const { width, height, gap, margin } = ACTIONS_BAR;
  const left = clamp(sel.left + sel.width - (width - margin), margin, view.width - width);
  const below = sel.top + sel.height + gap;
  const top = below > view.height - (height + 2) ? sel.top - height : below;
  return { left, top };
}

/** Scale from monitor logical points to viewport px. */
export function windowScale(view: Size, monitor: Size) {
  return { x: view.width / monitor.width, y: view.height / monitor.height };
}

/** A window's rect in viewport px. */
export function windowRect(w: WindowInfo, scale: { x: number; y: number }): Rect {
  return { left: w.x * scale.x, top: w.y * scale.y, width: w.width * scale.x, height: w.height * scale.y };
}

/**
 * The window under (px, py). On overlap the smallest one wins, which is usually the
 * frontmost (e.g. a dialog over its parent window).
 */
export function hitTestWindow(
  windows: WindowInfo[],
  px: number,
  py: number,
  scale: { x: number; y: number },
): number | null {
  let bestId: number | null = null;
  let bestArea = Infinity;
  for (const w of windows) {
    const r = windowRect(w, scale);
    const inside = px >= r.left && px <= r.left + r.width && py >= r.top && py <= r.top + r.height;
    const area = w.width * w.height;
    if (inside && area < bestArea) {
      bestArea = area;
      bestId = w.id;
    }
  }
  return bestId;
}
