import { computed, signal } from "nsh";
import type { FilePort, QuoteSource } from "../plugins/host";
import { capture, checked, remap, type Resident, type SavedLayout } from "./backends/layouts";
import type { Backend } from "./backends/Backends";
import type { LocalTerminalRef } from "neko-terminal-native";
import { aggregateHerdrActivity } from "../../../../src/frontend/src/herdr-activity";
import type { WorkspaceSession } from "../workspace/Workspace";
import type { Grid } from "../ui/terminal-geometry";
import { leaves, maxPanes, remove, resize, split, type Direction, type Layout } from "./pane-layout";
import type { SshProfile } from "./ssh/profiles";

export type Viewport = Pick<LocalTerminalRef, "search" | "findMatch" | "scrollToEdge" | "selectAll" | "clearHistory" | "quoteSelection">
  & Partial<Pick<LocalTerminalRef, "quoteContext">>;

export interface LocalTab {
  id: string;
  title: string;
  root: Layout;
  current: string;
  maximized: boolean;
}
export interface Pane {
  id: string;
  ssh?: SshProfile;
  zellij?: { name: string; create: boolean };
  backend?: Backend;
  sessionId?: string;
  label?: string;
  ended?: string;
  agent?: WorkspaceSession["agent"];
  grid?: Grid;
}
interface State { tabs: LocalTab[]; panes: Pane[]; active: string | null }

export function cleanTitle(value: string) {
  return Array.from(value.replace(/[\x00-\x1f\x7f-\x9f\u2028-\u202e\u2066-\u2069]/g, " ").trim()).slice(0, 64).join("");
}

function detach(tab: LocalTab): LocalTab | null {
  const root = remove(tab.root, tab.current);
  if (!root) return null;
  const index = leaves(tab.root).indexOf(tab.current);
  const remaining = leaves(root);
  return { ...tab, root, current: remaining[index] ?? remaining[index - 1], maximized: false };
}

function withoutTab(state: State, id: string): State {
  const index = state.tabs.findIndex(tab => tab.id === id);
  if (index < 0) return state;
  const removed = new Set(leaves(state.tabs[index].root));
  const tabs = state.tabs.filter(tab => tab.id !== id);
  const active = state.active !== id ? state.active : (tabs[index] ?? tabs[index - 1])?.id ?? null;
  return { tabs, active, panes: state.panes.filter(p => !removed.has(p.id)) };
}

/** One atomic state change per operation. The append-only mount order (minus
 * closed panes) is independent of the visual order of tabs and their leaves. */
export function localWorkspace() {
  let tabSerial = 0, paneSerial = 0;
  const initial = { id: `pty-${++paneSerial}` };
  const state = signal<State>(append({ tabs: [], panes: [initial], active: null }, initial));
  const active = computed(() => state().tabs.find(tab => tab.id === state().active));
  const ids = computed(() => { const tab = active(); return tab ? leaves(tab.root) : []; });
  const panes = computed(() => new Map(state().panes.map(item => [item.id, item])));
  const current = computed(() => panes().get(active()?.current ?? ""));
  const ports = new Map<string, FilePort>();
  const viewports = new Map<string, Viewport>();
  const viewport = () => viewports.get(active()?.current ?? "");
  function filePort(): FilePort | undefined {
    const source = current();
    if (!source || source.ended) return;
    const port = ports.get(source.id);
    if (!port) return;
    // Even a queued dialog response must still refer to the same mounted pane.
    const valid = () => current()?.id === source.id && !current()?.ended && ports.get(source.id) === port;
    return { ...port,
      file: (action, argument) => valid() || action === "cancel" ? port.file(action, argument) : Promise.reject(new Error("Pane changed")),
      append: port.append ? text => { if (valid()) port.append!(text); } : undefined,
    };
  }
  function attach(id: string, ref?: Viewport, files?: FilePort) {
    if (files) ports.set(id, files);
    else ports.delete(id);
    if (ref) viewports.set(id, ref);
    else viewports.delete(id);
  }
  async function quoteSelection(kind: QuoteSource = "selection") {
    const pane = current();
    // The workspace snapshot also changes if the user leaves and comes
    // back to the same tab before the native read resolves.
    const snapshot = state();
    const source = viewport();
    if (!pane || pane.ended || !source) return "";
    const text = kind === "context" ? await source.quoteContext?.() : await source.quoteSelection();
    return state() === snapshot && source === viewport() && text !== undefined ? text : "";
  }
  const running = computed(() => state().panes.filter(p => !p.ended).length);
  const sessions = computed(() => state().tabs.map(tab => {
    const members = leaves(tab.root).map(id => panes().get(id)!);
    const ended = members.every(item => item.ended);
    const suffix = ended ? (members.some(p => p.ended === "异常") ? " · 异常" : " · 已退出") : "";
    const status = aggregateHerdrActivity(members.map(item => item.agent?.status ?? ""));
    const report = members.find(item => item.agent?.status === status);
    return { id: tab.id, title: tab.title + suffix, paneCount: members.length, ssh: !!panes().get(tab.current)?.ssh,
      agent: report?.agent, reportedPane: report?.id };
  }));

  function append(s: State, pane: Pane): State {
    const id = `local-${++tabSerial}`;
    const backend = pane.backend === "hc" ? "hc" : pane.backend === "herdr" ? "Herdr" : "终端";
    const title = pane.ssh?.name || pane.label || `${backend} ${tabSerial}`;
    return { ...s, active: id, tabs: [...s.tabs, { id, title, root: pane.id, current: pane.id, maximized: false }] };
  }
  function create(ssh?: SshProfile, backend: Backend = current()?.backend ?? "pty", sessionId?: string, label?: string) {
    if (ssh) backend = "pty";
    if (backend === "pty") sessionId = undefined;
    if (sessionId) {
      const existing = state().panes.find(p => !p.ended && p.backend === backend && p.sessionId === sessionId);
      const tab = existing && state().tabs.find(t => leaves(t.root).includes(existing.id));
      if (existing && tab) {
        state.update(s => ({ ...s, active: tab.id, tabs: s.tabs.map(t => t === tab ? { ...tab, current: existing.id } : t) }));
        return;
      }
    }
    const pane: Pane = { id: `pty-${++paneSerial}`, ssh, backend, sessionId, label: label && cleanTitle(label) };
    state.update(s => append({ ...s, panes: [...s.panes, pane] }, pane));
  }
  function openZellij(name: string, create: boolean) {
    const existing = state().panes.find(p => !p.ended && p.zellij?.name === name);
    const tab = existing && state().tabs.find(t => leaves(t.root).includes(existing.id));
    if (existing && tab) {
      select(tab.id);
      focus(existing.id);
      return;
    }
    const pane: Pane = { id: `pty-${++paneSerial}`, zellij: { name, create }, label: `Zellij · ${name}` };
    state.update(s => append({ ...s, panes: [...s.panes, pane] }, pane));
  }
  function restore(saved: SavedLayout) {
    const { backend, tabs, active } = checked(saved, saved.backend);
    const sessions = new Map<string, Pane>();
    for (const tab of tabs) for (const id of leaves(tab.root)) {
      if (state().panes.some(p => !p.ended && p.backend === backend && p.sessionId === id)) {
        throw new Error("布局中有已打开的窗格。请先断开对应标签，再恢复布局。");
      }
      sessions.set(id, { id: `pty-${++paneSerial}`, backend, sessionId: id });
    }
    const paneId = (id: string) => sessions.get(id)!.id;
    const added = tabs.map(tab => ({ ...tab, id: `local-${++tabSerial}`, current: paneId(tab.current), root: remap(tab.root, paneId) }));
    state.update(s => ({ active: added[active].id, panes: [...s.panes, ...sessions.values()], tabs: [...s.tabs, ...added] }));
  }
  const layouts = { capture: (backend: Resident, name: string) => capture(state(), backend, name), restore };

  function edit(tab: LocalTab) {
    state.update(s => ({ ...s, tabs: s.tabs.map(t => t.id === tab.id ? tab : t) }));
  }
  function select(id: string) {
    if (id !== state().active && state().tabs.some(t => t.id === id)) state.update(s => ({ ...s, active: id }));
  }
  function focus(id: string) {
    const tab = active();
    if (tab && tab.current !== id && ids().includes(id)) edit({ ...tab, current: id });
  }
  // Reports can change in the background. Only an explicit click may jump to
  // the reported pane; never switch the input sink on a status update.
  function jumpToReport(tab: string) {
    const pane = sessions().find(item => item.id === tab)?.reportedPane;
    if (!pane) return;
    // Tabs may dispatch Press and Change in the same batch. Address the
    // pressed tab directly rather than consulting a stale active tab.
    const target = state().tabs.find(t => t.id === tab);
    if (target && target.current !== pane) edit({ ...target, current: pane });
  }
  function nextPane(step: number) {
    const list = ids();
    if (list.length > 1) focus(list[(list.indexOf(active()!.current) + step + list.length) % list.length]);
  }
  function divide(direction: Direction) {
    const tab = active();
    if (!tab || ids().length >= maxPanes) return;
    const pane: Pane = { id: `pty-${++paneSerial}`, ssh: current()?.ssh, backend: current()?.backend };
    const root = split(tab.root, tab.current, pane.id, direction);
    state.update(s => ({ ...s, panes: [...s.panes, pane], tabs: s.tabs.map(t => t.id === tab.id
      ? { ...tab, root, current: pane.id, maximized: false } : t) }));
  }
  function adjust(id: string, ratio: number) {
    const tab = active();
    if (tab && ratio > 0 && ratio < 1) edit({ ...tab, root: resize(tab.root, id, ratio) });
  }
  function maximize() {
    const tab = active();
    if (tab && ids().length > 1) edit({ ...tab, maximized: !tab.maximized });
  }
  function rename(id: string, value: string) {
    const title = cleanTitle(value);
    const tab = state().tabs.find(t => t.id === id);
    if (title && tab) edit({ ...tab, title });
  }
  function closeTab(id: string) { state.update(s => withoutTab(s, id)); }
  function moveOut(promote: boolean) {
    const tab = active(), pane = current();
    if (!tab || !pane) return;
    const remaining = detach(tab);
    if (!remaining) {
      if (!promote) closeTab(tab.id);
      return;
    }
    const next = { ...state(), tabs: state().tabs.map(t => t.id === tab.id ? remaining : t) };
    state.set(promote ? append(next, pane) : { ...next, panes: next.panes.filter(p => p.id !== pane.id) });
  }
  function update(id: string, patch: Pick<Pane, "ended" | "agent" | "grid" | "sessionId">) {
    const item = panes().get(id);
    if (!item || (item.ended && !patch.grid)) return;
    if (patch.grid && item.grid?.cols === patch.grid.cols && item.grid.rows === patch.grid.rows) return;
    state.update(s => ({ ...s, panes: s.panes.map(p => p.id === id ? { ...p, ...patch } : p) }));
  }

  return { state, layouts, openZellij, sessions, active, ids, current, viewport, filePort, attach, quoteSelection, running, create, select, focus, jumpToReport, nextPane, divide, adjust,
    maximize, rename, closeTab, closePane: () => moveOut(false), promote: () => moveOut(true), update };
}
export type LocalWorkspace = ReturnType<typeof localWorkspace>;
