import { writable, type Writable } from "svelte/store";

/** Annotation tool type. */
export type Tool =
  | "select"
  | "arrow"
  | "text"
  | "rect"
  | "roundrect"
  | "ellipse"
  | "line";

/**
 * A writable store backed by localStorage, so the value persists across restarts.
 * The Tauri WebView keeps localStorage on disk, so the last-used parameters become
 * the defaults next launch. Access is guarded for non-browser (build/prerender) contexts.
 */
function persisted<T>(key: string, initial: T): Writable<T> {
  let start = initial;
  if (typeof localStorage !== "undefined") {
    const raw = localStorage.getItem(key);
    if (raw !== null) {
      try {
        start = JSON.parse(raw) as T;
      } catch {
        /* ignore malformed values */
      }
    }
  }
  const store = writable<T>(start);
  if (typeof localStorage !== "undefined") {
    store.subscribe((v) => {
      try {
        localStorage.setItem(key, JSON.stringify(v));
      } catch {
        /* ignore quota / serialization errors */
      }
    });
  }
  return store;
}

/** The currently selected tool (always starts on "select"). */
export const tool = writable<Tool>("select");
/** Annotation color (stroke / fill / text color) — remembered across launches. */
export const color = persisted<string>("cheky.color", "#ff3b30");
/** Stroke width — remembered across launches. */
export const strokeWidth = persisted<number>("cheky.strokeWidth", 4);
/** Text font size — remembered across launches. */
export const fontSize = persisted<number>("cheky.fontSize", 28);
