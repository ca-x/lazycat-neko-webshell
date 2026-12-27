import type { Point, Size } from "nsh";

export type Grid = { cols: number; rows: number };

// Ghostty PaintMetrics at 1:1 (observer::fit). Convert grid cells to local
// drawing points only; the window never supplies terminal columns or rows.
export const cell = { width: 8, height: 18 } as const;
const padding = 8;

export function surfaceSize(grid: Grid, viewport: Size): Size {
  return {
    width: Math.max(viewport.width, grid.cols * cell.width + 2 * padding),
    height: Math.max(viewport.height, grid.rows * cell.height + 2 * padding),
  };
}

export function clampOrigin(at: Point, surface: Size, viewport: Size): Point {
  return {
    x: Math.max(viewport.width - surface.width, Math.min(0, at.x)),
    y: Math.max(viewport.height - surface.height, Math.min(0, at.y)),
  };
}

export function firstVisibleCell(at: Point) {
  return {
    row: 1 + Math.floor(Math.max(0, -at.y - padding) / cell.height),
    col: 1 + Math.floor(Math.max(0, -at.x - padding) / cell.width),
  };
}
