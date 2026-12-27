export type Grid = { cols: number; rows: number };
export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type Cursor = { col: number; row: number };

// Same limits as the Provider. A hidden pane is not a 1x1 terminal.
export function localGrid(box: Size, cell: Size, dpr: number): Grid | undefined {
  const cols = Math.floor(box.width * dpr / cell.width);
  const rows = Math.floor(box.height * dpr / cell.height);
  if (!(cols > 1 && rows > 1)) return;
  return { cols: Math.min(500, cols), rows: Math.min(200, rows) };
}

function offset(previous: number, limit: number, content: number, cell: number, cursor?: number): number {
  let next = previous;
  if (cursor !== undefined) {
    const margin = Math.max(0, Math.min(cell * 2, (limit - cell) / 2));
    const start = cursor * cell;
    next = Math.min(start - margin, Math.max(previous, start + cell + margin - limit));
  }
  return Math.max(0, Math.min(content - limit, next));
}

// All offsets are CSS pixels. Keep a small dead zone so following a cursor
// doesn't continuously scroll while the user types in the middle of the view.
export function projectGrid(box: Size, grid: Grid, cell: Size, dpr: number,
  zoom: number | 'fit', pan: Point, cursor?: Cursor) {
  const naturalWidth = grid.cols * cell.width / dpr;
  const naturalHeight = grid.rows * cell.height / dpr;
  const scale = zoom === 'fit' ? Math.min(2, box.width / naturalWidth, box.height / naturalHeight) : zoom;
  const width = naturalWidth * scale;
  const height = naturalHeight * scale;
  return {
    width, height, scale,
    x: offset(pan.x, box.width, width, width / grid.cols, cursor?.col),
    y: offset(pan.y, box.height, height, height / grid.rows, cursor?.row),
  };
}
