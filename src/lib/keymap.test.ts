import { describe, expect, it } from "vitest";
import { resolveEditorKey, type KeyInput } from "./keymap";

const key = (k: string, mods: Partial<KeyInput> = {}): KeyInput => ({
  key: k,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  ...mods,
});

describe("resolveEditorKey", () => {
  it("maps ⌘Z / ⌘⇧Z to undo / redo", () => {
    expect(resolveEditorKey(key("z", { metaKey: true }))).toEqual({ type: "undo" });
    expect(resolveEditorKey(key("Z", { metaKey: true, shiftKey: true }))).toEqual({ type: "redo" });
    expect(resolveEditorKey(key("z", { ctrlKey: true }))).toEqual({ type: "undo" });
  });

  it("maps ⌘S / ⌘C to save / copy", () => {
    expect(resolveEditorKey(key("s", { metaKey: true }))).toEqual({ type: "save" });
    expect(resolveEditorKey(key("c", { metaKey: true }))).toEqual({ type: "copy" });
  });

  it("lets other ⌘ combos through (e.g. ⌘Q, ⌘A)", () => {
    expect(resolveEditorKey(key("q", { metaKey: true }))).toBeNull();
    expect(resolveEditorKey(key("a", { metaKey: true }))).toBeNull();
  });

  it("maps Delete / Backspace to delete", () => {
    expect(resolveEditorKey(key("Delete"))).toEqual({ type: "delete" });
    expect(resolveEditorKey(key("Backspace"))).toEqual({ type: "delete" });
  });

  it("maps single keys to tools", () => {
    expect(resolveEditorKey(key("v"))).toEqual({ type: "tool", tool: "select" });
    expect(resolveEditorKey(key("Escape"))).toEqual({ type: "tool", tool: "select" });
    expect(resolveEditorKey(key("A"))).toEqual({ type: "tool", tool: "arrow" });
    expect(resolveEditorKey(key("t"))).toEqual({ type: "tool", tool: "text" });
    expect(resolveEditorKey(key("r"))).toEqual({ type: "tool", tool: "rect" });
    expect(resolveEditorKey(key("l"))).toEqual({ type: "tool", tool: "line" });
    expect(resolveEditorKey(key("e"))).toEqual({ type: "tool", tool: "ellipse" });
    expect(resolveEditorKey(key("x"))).toBeNull();
  });

  it("never intercepts typing in text fields", () => {
    for (const targetTag of ["TEXTAREA", "INPUT"]) {
      expect(resolveEditorKey(key("Backspace", { targetTag }))).toBeNull();
      expect(resolveEditorKey(key("t", { targetTag }))).toBeNull();
      expect(resolveEditorKey(key("z", { metaKey: true, targetTag }))).toBeNull();
    }
  });
});
