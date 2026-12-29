import type { LocalTab, Pane } from "../local-workspace";
import { leaves, maxPanes, type Layout } from "../pane-layout";

export type Resident = "hc" | "herdr";
export interface SavedLayout {
  backend: Resident;
  name: string;
  active: number;
  tabs: Omit<LocalTab, "id">[];
}
export interface LayoutPort {
  capture: (backend: Resident, name: string) => SavedLayout;
  restore: (layout: SavedLayout) => void;
}
const plain = (value: unknown): value is string => typeof value === "string" && !!value.trim()
  && Array.from(value).length <= 64 && !/[\x00-\x1f\x7f-\x9f\u2028-\u202e\u2066-\u2069]/.test(value);
export function remap(tree: Layout, map: (id: string) => string): Layout {
  if (typeof tree === "string") return map(tree);
  const first = remap(tree.first, map), second = remap(tree.second, map);
  // Branch IDs identify dividers, never a restored mount. A distinct leaf
  // boundary belongs to exactly one branch, even for a deeply nested split.
  return { id: `split-${leaves(second)[0]}`, first, second, axis: tree.axis, ratio: tree.ratio };
}

// Only plain labels, geometry and opaque identities survive. No SSH host,
// shell, cwd, command, terminal text, or implicit fallback to a fresh session.
export function checked(value: SavedLayout, backend: Resident): SavedLayout {
  const invalid = (): never => { throw new Error("布局数据不完整，请重新保存。"); };
  if (!value || value.backend !== backend || !plain(value.name) || !Array.isArray(value.tabs)
    || value.tabs.length < 1 || value.tabs.length > 32 || !Number.isInteger(value.active)
    || value.active < 0 || value.active >= value.tabs.length) invalid();
  const ids = new Set<string>();
  const pattern = backend === "hc" ? /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/ : /^[0-9a-f]{64}$/;
  const tabs = value.tabs.map(tab => {
    if (!tab || !plain(tab.title) || typeof tab.maximized !== "boolean") invalid();
    let count = 0;
    function parse(node: Layout, depth: number): Layout {
      if (depth >= maxPanes || ++count > 2 * maxPanes - 1) invalid();
      if (typeof node === "string") {
        if (!pattern.test(node) || ids.has(node) || ids.size >= 64) invalid();
        ids.add(node);
        return node;
      }
      if (!node || !["x", "y"].includes(node.axis) || !Number.isFinite(node.ratio) || node.ratio <= 0 || node.ratio >= 1) invalid();
      return { id: "", first: parse(node.first, depth + 1), second: parse(node.second, depth + 1), axis: node.axis, ratio: node.ratio };
    }
    const root = remap(parse(tab.root, 0), id => id);
    if (!leaves(root).includes(tab.current)) invalid();
    return { title: tab.title, current: tab.current, maximized: tab.maximized, root };
  });
  return { name: value.name, backend, active: value.active, tabs };
}

export function capture(state: { active: string | null; tabs: LocalTab[]; panes: Pane[] }, backend: Resident, name: string) {
  const sessions = new Map(state.panes.filter(p => p.backend === backend && !p.ended && p.grid && p.sessionId)
    .map(p => [p.id, p.sessionId!]));
  const candidates = state.tabs.filter(t => leaves(t.root).every(id => sessions.has(id)));
  if (!candidates.length) throw new Error("请先接入终端。仅保存此后端全部窗格均已连接的标签。");
  return checked({ backend, name, active: Math.max(0, candidates.findIndex(t => t.id === state.active)),
    tabs: candidates.map(t => ({ title: t.title, current: sessions.get(t.current)!, maximized: t.maximized,
      root: remap(t.root, id => sessions.get(id)!) })) }, backend);
}

export function readLayouts(data: string | null | undefined, backend: Resident): SavedLayout[] {
  if (data == null) return [];
  if (data.length > 256 * 1024) throw new Error("布局文件过大");
  const layouts = JSON.parse(data);
  if (!Array.isArray(layouts) || layouts.length > 8) throw new Error("布局列表无效");
  return layouts.map(item => checked(item, backend));
}
