import type { Size } from "nsh";

// Leaves name mounted terminals. Branches describe geometry only: they never
// own a terminal, so even promoting a leaf to another tab is a layout change.
export type Direction = "up" | "down" | "left" | "right";
type Axis = "x" | "y";
export type Layout = string | {
  id: string; axis: Axis; ratio: number; first: Layout; second: Layout;
};
export interface Rect extends Size { left: number; top: number }
export interface Divider extends Rect {
  id: string; axis: Axis; offset: number; span: number; min: number; max: number;
}
const gutter = 6;
const leafSize = { width: 228, height: 124 };
export const maxPanes = 16;

export function leaves(tree: Layout): string[] {
  return typeof tree === "string" ? [tree] : [...leaves(tree.first), ...leaves(tree.second)];
}

export function split(tree: Layout, target: string, id: string, direction: Direction): Layout {
  if (typeof tree !== "string") return {
    ...tree, first: split(tree.first, target, id, direction), second: split(tree.second, target, id, direction),
  };
  if (tree !== target) return tree;
  const before = direction === "up" || direction === "left";
  return {
    id, axis: direction === "left" || direction === "right" ? "x" : "y", ratio: 0.5,
    first: before ? id : target, second: before ? target : id,
  };
}

export function remove(tree: Layout, target: string): Layout | null {
  if (typeof tree === "string") return tree === target ? null : tree;
  const first = remove(tree.first, target);
  const second = remove(tree.second, target);
  return first && second ? { ...tree, first, second } : first ?? second;
}

export function resize(tree: Layout, id: string, ratio: number): Layout {
  if (typeof tree === "string") return tree;
  if (tree.id === id) return { ...tree, ratio };
  return { ...tree, first: resize(tree.first, id, ratio), second: resize(tree.second, id, ratio) };
}

function minimum(tree: Layout): Size {
  if (typeof tree === "string") return leafSize;
  const a = minimum(tree.first), b = minimum(tree.second);
  return tree.axis === "x"
    ? { width: a.width + gutter + b.width, height: Math.max(a.height, b.height) }
    : { height: a.height + gutter + b.height, width: Math.max(a.width, b.width) };
}

export function arrange(tab: { root: Layout; current: string; maximized: boolean } | undefined, size: Size) {
  const frames = new Map<string, Rect>();
  const dividers: Divider[] = [];
  function place(tree: Layout, rect: Rect) {
    if (typeof tree === "string") {
      frames.set(tree, rect);
      return;
    }
    const horizontal = tree.axis === "x";
    const dimension = horizontal ? "width" : "height";
    const origin = horizontal ? "left" : "top";
    const span = rect[dimension] - gutter;
    const min = minimum(tree.first)[dimension], max = span - minimum(tree.second)[dimension];
    const offset = Math.max(min, Math.min(max, Math.round(span * tree.ratio)));
    place(tree.first, { ...rect, [dimension]: offset });
    dividers.push({ ...rect, [origin]: rect[origin] + offset, [dimension]: gutter,
      id: tree.id, axis: tree.axis, span, min, max, offset });
    place(tree.second, { ...rect, [origin]: rect[origin] + offset + gutter, [dimension]: span - offset });
  }
  // A small window must not destroy splits, overwrite user proportions, or
  // resize an invisible PTY to zero. Only the active pane is shown until it fits.
  const min = tab && minimum(tab.root);
  const folded = !!min && typeof tab?.root !== "string" && !tab?.maximized &&
    (size.width < min.width || size.height < min.height);
  if (tab && size.width > 0 && size.height > 0) {
    place(tab.maximized || folded ? tab.current : tab.root, { ...size, left: 0, top: 0 });
  }
  return { frames, dividers, folded };
}

/** The innermost split, and which side the active pane occupies. */
export function parentSplit(tree: Layout, target: string): { id: string; first: boolean } | undefined {
  if (typeof tree === "string") return;
  if (tree.first === target || tree.second === target) return { id: tree.id, first: tree.first === target };
  return parentSplit(tree.first, target) ?? parentSplit(tree.second, target);
}
