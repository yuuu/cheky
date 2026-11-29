import { describe, expect, it } from "vitest";
import { History } from "./history";

describe("History", () => {
  it("has nothing to undo or redo when empty or freshly reset", () => {
    const h = new History<string>();
    expect(h.canUndo()).toBe(false);
    expect(h.canRedo()).toBe(false);
    expect(h.undo()).toBeUndefined();
    h.reset("a");
    expect(h.canUndo()).toBe(false);
    expect(h.redo()).toBeUndefined();
  });

  it("undoes and redoes in order", () => {
    const h = new History<string>();
    h.reset("a");
    h.push("b");
    h.push("c");
    expect(h.undo()).toBe("b");
    expect(h.undo()).toBe("a");
    expect(h.undo()).toBeUndefined();
    expect(h.redo()).toBe("b");
    expect(h.redo()).toBe("c");
    expect(h.redo()).toBeUndefined();
  });

  it("drops the redo branch when pushing after an undo", () => {
    const h = new History<string>();
    h.reset("a");
    h.push("b");
    h.push("c");
    h.undo();
    h.push("d");
    expect(h.canRedo()).toBe(false);
    expect(h.undo()).toBe("b");
    expect(h.redo()).toBe("d");
  });

  it("reset discards previous entries", () => {
    const h = new History<number>();
    h.reset(1);
    h.push(2);
    h.reset(10);
    expect(h.canUndo()).toBe(false);
    expect(h.canRedo()).toBe(false);
  });
});
