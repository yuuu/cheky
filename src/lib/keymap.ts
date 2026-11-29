import type { Tool } from "./stores";

/** What a key press in the editor should do. */
export type EditorAction =
  | { type: "undo" }
  | { type: "redo" }
  | { type: "save" }
  | { type: "copy" }
  | { type: "delete" }
  | { type: "tool"; tool: Tool };

/** The subset of a KeyboardEvent the keymap looks at. */
export type KeyInput = {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  /** Tag name of the event target (e.g. "TEXTAREA"); typing in fields is never intercepted. */
  targetTag?: string;
};

/** Single-key tool shortcuts (spec 3.5). */
export const TOOL_KEYS: Record<string, Tool> = {
  v: "select",
  escape: "select",
  a: "arrow",
  t: "text",
  r: "rect",
  l: "line",
  e: "ellipse",
};

/** Map a key press to an editor action, or null to let it through. */
export function resolveEditorKey(e: KeyInput): EditorAction | null {
  if (e.targetTag === "TEXTAREA" || e.targetTag === "INPUT") return null;
  const key = e.key.toLowerCase();

  if (e.metaKey || e.ctrlKey) {
    if (key === "z") return { type: e.shiftKey ? "redo" : "undo" };
    if (key === "s") return { type: "save" };
    if (key === "c") return { type: "copy" };
    return null;
  }
  if (key === "delete" || key === "backspace") return { type: "delete" };
  const tool = TOOL_KEYS[key];
  return tool ? { type: "tool", tool } : null;
}
