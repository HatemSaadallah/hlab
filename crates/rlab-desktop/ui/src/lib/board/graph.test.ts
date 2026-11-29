import { describe, expect, it } from "vitest";
import type { GraphTile } from "$lib/ipc/bindings";
import { canvasSize, clampZoom, dragTo, edgePath, fitZoom, isDrag, onScrollbar, tilePositions } from "./graph";

const tile = (substepId: string, x: number, y: number): GraphTile => ({
  substepId,
  cardId: null,
  title: substepId,
  eta: null,
  major: 0,
  x,
  y,
  status: null,
  statusLabel: null,
  selected: false,
});

describe("edgePath", () => {
  it("runs from the source's right edge to the target's left edge at mid height", () => {
    const path = edgePath({ x: 0, y: 0 }, { x: 300, y: 100 }, 200, 80);
    expect(path.startsWith("M 200 40 C")).toBe(true);
    expect(path.endsWith("298 140")).toBe(true);
  });

  it("still bends outwards when the target sits left of the source", () => {
    const path = edgePath({ x: 400, y: 0 }, { x: 0, y: 0 }, 200, 80);
    expect(path).toContain("C 901 40");
  });
});

describe("dragging tiles", () => {
  it("tells a click from a drag", () => {
    expect(isDrag(2, 2)).toBe(false);
    expect(isDrag(5, 0)).toBe(true);
  });

  it("follows the pointer at the current zoom and stops at the padding", () => {
    expect(dragTo({ x: 100, y: 100 }, 50, -20, 0.5, 20)).toEqual({ x: 200, y: 60 });
    expect(dragTo({ x: 30, y: 30 }, -100, -100, 1, 20)).toEqual({ x: 20, y: 20 });
  });

  it("uses a dragged position over the stored one", () => {
    const positions = tilePositions([tile("a", 20, 20), tile("b", 300, 20)], { b: { x: 500, y: 90 } });
    expect(positions).toEqual({ a: { x: 20, y: 20 }, b: { x: 500, y: 90 } });
  });

  it("places a substep whose id is also an object property name", () => {
    expect(tilePositions([tile("constructor", 20, 40)], {})).toEqual({ constructor: { x: 20, y: 40 } });
  });

  it("grows the canvas to hold a tile dragged past its edge", () => {
    const size = canvasSize({ width: 400, height: 200 }, [{ x: 600, y: 20 }], { width: 200, height: 80, padding: 20 });
    expect(size).toEqual({ width: 820, height: 200 });
  });
});

describe("zoom", () => {
  it("fits wide graphs and never enlarges small ones", () => {
    expect(fitZoom(2000, 1002)).toBe(0.5);
    expect(fitZoom(400, 1000)).toBe(1);
    expect(clampZoom(3)).toBe(1.5);
  });
});

describe("onScrollbar", () => {
  it("tells a press on the scrollbars from one on the canvas", () => {
    expect(onScrollbar(120, 80, 600, 400)).toBe(false);
    expect(onScrollbar(604, 80, 600, 400)).toBe(true);
    expect(onScrollbar(120, 400, 600, 400)).toBe(true);
  });
});

describe("graph height", () => {
  it("stays between the minimum and the room the window has", async () => {
    const { clampGraphHeight, GRAPH_MIN_HEIGHT } = await import("./folds.svelte");
    expect(clampGraphHeight(20, 900)).toBe(GRAPH_MIN_HEIGHT);
    expect(clampGraphHeight(500.4, 900)).toBe(500);
    expect(clampGraphHeight(5000, 900)).toBe(900);
  });
});
