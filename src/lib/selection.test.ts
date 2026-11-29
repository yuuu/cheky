import { describe, expect, it } from "vitest";
import type { WindowInfo } from "./ipc";
import {
  actionsPosition,
  hitTestWindow,
  isReady,
  moveRect,
  normalize,
  physicalLabel,
  resizeRect,
  toFractions,
  windowScale,
} from "./selection";

const view = { width: 1000, height: 800 };

describe("normalize", () => {
  it("orders swapped edges", () => {
    expect(normalize(300, 200, 100, 50, view)).toEqual({ left: 100, top: 50, width: 200, height: 150 });
  });
  it("clamps to the viewport", () => {
    expect(normalize(-50, -10, 1200, 900, view)).toEqual({ left: 0, top: 0, width: 1000, height: 800 });
  });
});

describe("moveRect", () => {
  const start = { left: 100, top: 100, width: 200, height: 100 };
  it("moves by the delta", () => {
    expect(moveRect(start, 50, -20, view)).toEqual({ left: 150, top: 80, width: 200, height: 100 });
  });
  it("stays inside the viewport and keeps its size", () => {
    expect(moveRect(start, 5000, 5000, view)).toEqual({ left: 800, top: 700, width: 200, height: 100 });
    expect(moveRect(start, -5000, -5000, view)).toEqual({ left: 0, top: 0, width: 200, height: 100 });
  });
});

describe("resizeRect", () => {
  const start = { left: 100, top: 100, width: 200, height: 100 };
  it("drags a corner", () => {
    expect(resizeRect(start, "se", 10, 20, view)).toEqual({ left: 100, top: 100, width: 210, height: 120 });
    expect(resizeRect(start, "nw", 10, 20, view)).toEqual({ left: 110, top: 120, width: 190, height: 80 });
  });
  it("drags an edge on one axis only", () => {
    expect(resizeRect(start, "e", 30, 999, view)).toEqual({ left: 100, top: 100, width: 230, height: 100 });
    expect(resizeRect(start, "n", 999, -30, view)).toEqual({ left: 100, top: 70, width: 200, height: 130 });
  });
  it("flips when dragged past the opposite edge", () => {
    expect(resizeRect(start, "w", 250, 0, view)).toEqual({ left: 300, top: 100, width: 50, height: 100 });
  });
  it("clamps to the viewport", () => {
    expect(resizeRect(start, "se", 5000, 5000, view)).toEqual({ left: 100, top: 100, width: 900, height: 700 });
  });
});

describe("isReady", () => {
  it("requires at least 3px on each side", () => {
    expect(isReady(null)).toBe(false);
    expect(isReady({ left: 0, top: 0, width: 2, height: 100 })).toBe(false);
    expect(isReady({ left: 0, top: 0, width: 3, height: 3 })).toBe(true);
  });
});

describe("toFractions", () => {
  it("is relative to the viewport", () => {
    expect(toFractions({ left: 250, top: 200, width: 500, height: 400 }, view)).toEqual({
      x: 0.25,
      y: 0.25,
      width: 0.5,
      height: 0.5,
    });
  });
});

describe("physicalLabel", () => {
  it("scales by the screenshot's pixel ratio", () => {
    expect(physicalLabel({ left: 0, top: 0, width: 100, height: 50 }, 2000, 1000)).toBe("200 × 100");
  });
  it("falls back to 1:1 before the image has loaded", () => {
    expect(physicalLabel({ left: 0, top: 0, width: 100.4, height: 50.6 }, 0, 1000)).toBe("100 × 51");
  });
});

describe("actionsPosition", () => {
  it("sits right-aligned below the selection", () => {
    expect(actionsPosition({ left: 100, top: 100, width: 400, height: 200 }, view)).toEqual({ left: 332, top: 310 });
  });
  it("moves above the selection near the bottom edge", () => {
    expect(actionsPosition({ left: 100, top: 500, width: 400, height: 280 }, view).top).toBe(454);
  });
  it("stays on screen horizontally", () => {
    expect(actionsPosition({ left: 0, top: 0, width: 10, height: 10 }, view).left).toBe(8);
    expect(actionsPosition({ left: 900, top: 0, width: 100, height: 10 }, view).left).toBe(824);
  });
});

describe("hitTestWindow", () => {
  const win = (id: number, x: number, y: number, width: number, height: number): WindowInfo => ({
    id,
    title: "",
    x,
    y,
    width,
    height,
  });
  const windows = [win(1, 0, 0, 500, 400), win(2, 100, 100, 100, 100), win(3, 600, 0, 100, 100)];
  const one = { x: 1, y: 1 };

  it("returns the window under the point", () => {
    expect(hitTestWindow(windows, 650, 50, one)).toBe(3);
    expect(hitTestWindow(windows, 50, 50, one)).toBe(1);
  });
  it("prefers the smallest window on overlap", () => {
    expect(hitTestWindow(windows, 150, 150, one)).toBe(2);
  });
  it("returns null over empty space", () => {
    expect(hitTestWindow(windows, 900, 700, one)).toBeNull();
    expect(hitTestWindow([], 0, 0, one)).toBeNull();
  });
  it("applies the monitor→viewport scale", () => {
    const scale = windowScale({ width: 750, height: 600 }, { width: 1000, height: 800 });
    expect(scale).toEqual({ x: 0.75, y: 0.75 });
    // Window 3 spans 600..700 logical → 450..525 viewport px.
    expect(hitTestWindow(windows, 500, 30, scale)).toBe(3);
    expect(hitTestWindow(windows, 650, 30, scale)).toBeNull();
  });
});
