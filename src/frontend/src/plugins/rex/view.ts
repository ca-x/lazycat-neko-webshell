import { createElement, Plus, PanelsTopLeft, Columns2, Rows2, RefreshCw, SquarePlus } from "lucide";
import type { TerminalPane } from "../../types";
import type { Translate } from "../host";
import { choiceLabel, rexInput, selectionKey, type RexState } from "./model";
import { createWorkspace } from "./workspace";
import "./view.css";

const views = new WeakMap<TerminalPane, ReturnType<typeof createView>>();

export function rexMount(pane: TerminalPane, tr: Translate): HTMLElement {
  const view = createView(pane, tr);
  views.set(pane, view);
  return view.surface;
}

export function attachRex(pane: TerminalPane) { views.get(pane)?.attach(); }
export function updateRex(pane: TerminalPane, state: RexState) { views.get(pane)?.update(state); }
export function rexControl(pane: TerminalPane, writable: boolean) { views.get(pane)?.control(writable); }
export function rexImageTarget(pane: TerminalPane) { return views.get(pane)?.imageTarget(); }
export function sendRex(pane: TerminalPane, data: string) { return views.get(pane)?.send(data) ?? false; }

function createView(pane: TerminalPane, tr: Translate) {
  const bar = document.createElement("div");
  bar.className = "rex-bar";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", "Rex");
  for (const name of ["pointerdown", "dblclick", "keydown"]) bar.addEventListener(name, event => event.stopPropagation());
  const surface = document.createElement("div");
  surface.className = "rex-surface";
  const hint = document.createElement("div");
  hint.className = "rex-hint";
  hint.setAttribute("role", "status");
  hint.hidden = true;
  pane.mount.classList.add("rex-viewer");
  pane.mount.append(bar, surface, hint);
  const session = document.createElement("select");
  const block = document.createElement("select");
  session.setAttribute("aria-label", tr("rex.session"));
  block.setAttribute("aria-label", tr("rex.pane"));
  const button = (icon: typeof Plus, label: string, action: () => void) => {
    const element = document.createElement("button");
    element.type = "button";
    element.title = label;
    element.setAttribute("aria-label", label);
    element.append(createElement(icon));
    element.addEventListener("click", action);
    return element;
  };
  const addSession = button(Plus, tr("rex.newSession"), () => request("rex-new-session"));
  const addWindow = button(SquarePlus, tr("rex.newWindow"), () => request("rex-new-window"));
  const splitRight = button(Columns2, tr("rex.splitRight"), () => request("rex-split-right", session.value, selected));
  const splitDown = button(Rows2, tr("rex.splitDown"), () => request("rex-split-down", session.value, selected));
  const refresh = button(RefreshCw, tr("rex.refresh"), restore);
  let catalog: RexState | undefined;
  const workspace = createWorkspace(pane.mount, tr,
    (id, next) => request("rex-select", id, next),
    (action, label, confirmed, other) => {
      const window = catalog?.panes.find(item => item.id === selected)?.windowId;
      request("rex-action", session.value, selected, { action, label, confirmed, window, other });
    }, () => inspect("rex-history"));
  function inspect(type: "rex-details" | "rex-history") {
    if (selected && connection === pane.socket && connection?.readyState === WebSocket.OPEN) {
      connection.send(JSON.stringify({ type, session: session.value, block: selected }));
    }
  }
  const browse = button(PanelsTopLeft, tr("rex.workspace"), () => {
    if (!catalog) return;
    workspace.open(catalog, writable);
    inspect("rex-details");
  });
  const controls = [session, addSession, block, addWindow, splitRight, splitDown, refresh, browse];
  bar.append(...controls);
  let selected = "";
  let writable = true;
  let connection: WebSocket | undefined;
  let target = { session: "", block: "" };
  try {
    const saved = JSON.parse(localStorage.getItem(selectionKey(pane)) ?? "null");
    if (typeof saved?.session === "string" && typeof saved.block === "string") target = saved;
  } catch { target = { session: "", block: "" }; }
  function restore() { request("rex-select", target.session, target.block); }
  session.onchange = () => request("rex-select", session.value);
  block.onchange = () => request("rex-select", session.value, block.value);
  function lock() {
    workspace.close();
    selected = "";
    bar.setAttribute("aria-busy", "true");
    controls.forEach(control => { control.disabled = true; });
  }
  lock();
  function request(type: string, sessionId = "", blockId = "", args: Record<string, unknown> = {}) {
    if (!connection || connection !== pane.socket || connection.readyState !== WebSocket.OPEN) return;
    if (!writable && type !== "rex-select") return;
    if (bar.contains(document.activeElement)) pane.term?.focus();
    lock();
    connection.send(JSON.stringify({ ...args, type, session: sessionId, block: blockId }));
  }
  function fill(select: HTMLSelectElement, items: RexState["panes"], current: string) {
    select.replaceChildren(...items.map((item, index) => new Option(choiceLabel(item, index), item.id)));
    if (!current) select.prepend(new Option(select.getAttribute("aria-label") ?? "", "", true, true));
    select.value = current;
    select.disabled = !items.length;
    select.title = select.selectedOptions[0]?.text ?? "";
  }
  return {
    surface,
    control(allowed: boolean) {
      if (writable !== allowed) workspace.close();
      writable = allowed;
      addSession.disabled = !allowed || bar.hasAttribute("aria-busy");
      addWindow.disabled = addSession.disabled || !session.value;
      splitRight.disabled = splitDown.disabled = addSession.disabled || !selected;
    },
    attach() {
      if (connection !== pane.socket) {
        writable = true;
        connection = pane.socket;
        connection?.addEventListener("close", event => { if (event.target === connection) lock(); }, { once: true });
      }
      restore();
    },
    update(state: RexState) {
      if (connection !== pane.socket) return;
      if (state.passive && bar.hasAttribute("aria-busy")) return;
      if (state.history !== undefined) {
        if (state.session === catalog?.session && state.block === selected) workspace.history(state.history);
        return;
      }
      if (state.details) {
        if (state.session === catalog?.session && state.block === selected) workspace.details(state.details);
        return;
      }
      if (state.passive) workspace.close();
      if (!state.passive || selected !== state.block) pane.term?.reset();
      catalog = state;
      browse.disabled = false;
      selected = state.block;
      bar.removeAttribute("aria-busy");
      fill(session, state.sessions, state.session);
      fill(block, state.panes, state.block);
      refresh.disabled = false;
      addSession.disabled = !writable;
      addWindow.disabled = !writable || !state.session;
      splitRight.disabled = splitDown.disabled = !writable || !selected;
      hint.hidden = Boolean(selected) && !state.notice;
      hint.textContent = state.notice ? tr("rex.failed") + " · " + state.notice : selected ? "" : tr(state.sessions.length ? "rex.select" : "rex.empty");
      if (state.notice) {
        workspace.close();
        setTimeout(() => { if (catalog === state && selected) hint.hidden = true; }, 4000);
      }
      if (!selected) return;
      target = { session: state.session, block: selected };
      try {
        localStorage.setItem(selectionKey(pane), JSON.stringify(target));
      } catch { return; }
    },
    imageTarget: () => writable && connection === pane.socket ? selected : undefined,
    send: (data: string) => writable && connection === pane.socket && rexInput(pane, selected, data),
  };
}
