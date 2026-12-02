// Geometry of the workflow graph: arrow paths, the canvas size while tiles move, and
// telling a click from a drag. Pure functions, tested in graph.test.ts.
import type { GraphTile } from "$lib/ipc/bindings";
import { own } from "./own";

export type Point = { x: number; y: number };

/** Moving less than this between press and release is a click, not a drag. */
export const DRAG_THRESHOLD = 4;
export const MIN_ZOOM = 0.5;
export const MAX_ZOOM = 1.5;

export function isDrag(dx: number, dy: number): boolean {
  return Math.abs(dx) + Math.abs(dy) > DRAG_THRESHOLD;
}

/**
 * Whether a press at (`x`, `y`) inside a scrolling box lands on its scrollbars: past the
 * content area (`clientWidth` × `clientHeight`). Dragging a scrollbar must not also pan.
 */
export function onScrollbar(x: number, y: number, clientWidth: number, clientHeight: number): boolean {
  return x >= clientWidth || y >= clientHeight;
}

/**
 * A curve from the middle of the source tile's right edge to the middle of the target's
 * left edge, leaving room at the end for the arrowhead. The bend grows with distance so
 * long arrows stay smooth and short ones stay readable.
 */
export function edgePath(from: Point, to: Point, width: number, height: number): string {
  const start = { x: from.x + width, y: from.y + height / 2 };
  const end = { x: to.x - 2, y: to.y + height / 2 };
  const bend = Math.max(Math.abs(end.x - start.x) * 0.5, 32);
  const r = (value: number) => Math.round(value * 10) / 10;
  return `M ${r(start.x)} ${r(start.y)} C ${r(start.x + bend)} ${r(start.y)}, ${r(end.x - bend)} ${r(end.y)}, ${r(end.x)} ${r(end.y)}`;
}

/** Each tile's position: where it is being dragged, else where Rust placed it. */
export function tilePositions(tiles: GraphTile[], moved: Record<string, Point>): Record<string, Point> {
  return Object.fromEntries(tiles.map((tile) => [tile.substepId, own(moved, tile.substepId) ?? { x: tile.x, y: tile.y }]));
}

/** The canvas grows to hold a tile dragged past its edge. */
export function canvasSize(base: { width: number; height: number }, positions: Point[], tile: { width: number; height: number; padding: number }) {
  let { width, height } = base;
  for (const point of positions) {
    width = Math.max(width, point.x + tile.width + tile.padding);
    height = Math.max(height, point.y + tile.height + tile.padding);
  }
  return { width, height };
}

/** Where a dragged tile shows: never past the canvas's top or left padding. */
export function dragTo(start: Point, dx: number, dy: number, zoom: number, padding: number): Point {
  return { x: Math.max(padding, start.x + dx / zoom), y: Math.max(padding, start.y + dy / zoom) };
}

export function clampZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(zoom * 100) / 100));
}

/** The zoom that fits the canvas's width in the viewport, never enlarging it. */
export function fitZoom(canvasWidth: number, viewportWidth: number): number {
  if (canvasWidth <= 0 || viewportWidth <= 0) return 1;
  return clampZoom(Math.min(1, (viewportWidth - 2) / canvasWidth));
}
