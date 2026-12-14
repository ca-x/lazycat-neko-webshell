import { createElement, X } from "lucide";
import type { Translate } from "../host";
import { choiceLabel, type RexDetails, type RexState } from "./model";
import "./workspace.css";

type Action = "swap" | "focus" | "zoom" | "clear" | `${"rename" | "close"}-${"session" | "window" | "pane"}`;
type Manage = (action: Action, label?: string, confirmed?: boolean, other?: string) => void;

function element<K extends keyof HTMLElementTagNameMap>(tag: K, text = "") {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

function button(text: string, run: () => void) {
  const item = element("button", text);
  item.type = "button";
  item.onclick = run;
  return item;
}

export function createWorkspace(mount: HTMLElement, tr: Translate, select: (session: string, block?: string) => void, manage: Manage, readHistory: () => void) {
  const dialog = element("dialog");
  dialog.className = "rex-workspace";
  dialog.setAttribute("aria-label", tr("rex.workspace"));
  for (const type of ["keydown", "pointerdown", "dblclick"]) dialog.addEventListener(type, event => event.stopPropagation());
  const close = () => dialog.close();
  const heading = element("header");
  const dismiss = button("", close);
  dismiss.setAttribute("aria-label", tr("action.close"));
  dismiss.append(createElement(X));
  heading.append(element("strong", tr("rex.workspace")), dismiss);
  const search = element("input");
  search.type = "search";
  search.placeholder = tr("rex.search");
  search.setAttribute("aria-label", search.placeholder);
  const results = element("section");
  const info = element("aside");
  const actions = element("footer");
  const form = element("form");
  const body = element("div");
  const map = element("div");
  map.className = "rex-map";
  map.setAttribute("aria-label", tr("rex.layout"));
  const historyView = element("div");
  const filter = element("input");
  filter.placeholder = tr("rex.filter");
  filter.setAttribute("aria-label", filter.placeholder);
  filter.type = "search";
  const output = element("pre");
  const back = button(tr("rex.back"), () => {
    historyView.hidden = true;
    body.hidden = false;
    search.focus();
  });
  historyView.append(back, filter, output);
  function history(text: string) {
    if (!dialog.open || historyView.hidden) return;
    const lines = text.split("\n");
    filter.oninput = () => {
      const query = filter.value.toLocaleLowerCase();
      output.textContent = query ? lines.filter(line => line.toLocaleLowerCase().includes(query)).join("\n") || tr("rex.noMatch") : text;
    };
    output.textContent = text;
    output.scrollTop = output.scrollHeight;
  }
  dialog.addEventListener("close", () => {
    output.textContent = "";
    filter.oninput = null;
    info.replaceChildren();
  });
  body.append(search, map, results, info, actions);
  dialog.append(heading, body, form, historyView);
  mount.append(dialog);

  function details(value: RexDetails) {
    if (!dialog.open) return;
    const process = value.process ? `${value.process} · PID ${value.pid}` : "";
    const exit = value.exit == null ? "" : `${tr("rex.exit")} ${value.exit}`;
    info.replaceChildren(...[value.title, value.cwd, [process, exit, `${value.columns} × ${value.rows}`, `${value.clients} ${tr("rex.clients")}`].filter(Boolean).join(" · ")]
      .filter(Boolean).map(line => element("div", line)));
  }

  function edit(action: Action, current: string) {
    const rename = action.startsWith("rename-");
    const title = tr(`rex.${action}`);
    const input = element("input");
    input.maxLength = 128;
    input.value = current;
    input.setAttribute("aria-label", title);
    const cancel = button(tr("action.cancel"), () => { form.hidden = true; body.hidden = false; search.focus(); });
    const submit = element("button", rename ? tr("action.save") : title);
    submit.type = "submit";
    if (!rename) submit.className = "danger";
    form.replaceChildren(element("strong", title), rename ? input : element("p", current));
    if (!rename) form.append(element("p", tr(action === "clear" ? "rex.erase" : "rex.warning")));
    form.append(cancel, submit);
    form.onsubmit = event => {
      event.preventDefault();
      close();
      manage(action, rename ? input.value : undefined, !rename);
    };
    body.hidden = true;
    form.hidden = false;
    if (rename) input.select(); else cancel.focus();
  }

  function open(state: RexState, writable: boolean) {
    const pane = state.panes.find(item => item.id === state.block);
    const session = state.sessions.find(item => item.id === state.session);
    info.replaceChildren();
    actions.replaceChildren();
    historyView.hidden = true;
    map.replaceChildren();
    const siblings = state.panes.filter(item => item.windowId === pane?.windowId && item.layer === pane?.layer && item.rect?.length === 4);
    if (siblings.length > 1) {
      siblings.forEach((item, index) => {
        const rect = item.rect!;
        if (!rect.every(n => Number.isFinite(n) && n >= 0 && n <= 1)) return;
        const tile = button(item.label || String(index + 1), () => { close(); select(state.session, item.id); });
        tile.title = choiceLabel(item, index);
        if (item.id === state.block) tile.setAttribute("aria-current", "true");
        const [left, top, width, height] = rect.map(n => String(n * 100) + "%");
        Object.assign(tile.style, { left, top, width, height });
        map.append(tile);
      });
    }
    search.value = "";
    form.hidden = true;
    body.hidden = false;
    const render = () => {
      results.replaceChildren();
      map.hidden = !!search.value;
      const query = search.value.trim().toLocaleLowerCase();
      for (const [category, items] of [["sessions", state.sessions], ["panes", state.panes]] as const) {
        const group = element("div");
        items.forEach((item, index) => {
          const label = choiceLabel(item, index);
          if (!label.toLocaleLowerCase().includes(query)) return;
          const isPane = category === "panes";
          const row = button(label, () => {
            close();
            if (isPane) select(state.session, item.id); else select(item.id);
          });
          if (item.id === (isPane ? state.block : state.session)) row.setAttribute("aria-current", "true");
          if (item.focused) row.append(element("small", tr("rex.active")));
          group.append(row);
        });
        if (group.childElementCount) results.append(element("h3", tr(`rex.${category}`)), group);
      }
      if (!results.childElementCount) results.append(element("p", tr("rex.noMatch")));
    };
    search.oninput = render;
    search.onkeydown = event => {
      if (event.key === "Enter" && !event.isComposing) results.querySelector("button")?.click();
    };
    render();
    const add = (action: Action, value = "") => {
      const label = tr(action === "zoom" && pane?.zoomed ? "rex.restore" : `rex.${action}`);
      const control = button(label, () => {
        if (action === "focus" || action === "zoom") { close(); manage(action); }
        else edit(action, value);
      });
      if (action.startsWith("close-")) control.className = "danger";
      actions.append(control);
    };
    if (pane) actions.append(button(tr("rex.history"), () => {
      body.hidden = true;
      historyView.hidden = false;
      filter.value = "";
      filter.oninput = null;
      output.textContent = tr("rex.loading");
      filter.focus();
      readHistory();
    }));
    if (writable && siblings.length > 1) actions.append(button(tr("rex.swap"), () => {
      body.hidden = true;
      form.hidden = false;
      form.onsubmit = event => event.preventDefault();
      form.replaceChildren(element("p", tr("rex.swap")));
      siblings.forEach((item, index) => {
        if (item.id !== state.block) form.append(button(choiceLabel(item, index), () => {
          close(); manage("swap", undefined, false, item.id);
        }));
      });
      form.append(button(tr("action.cancel"), () => { form.hidden = true; body.hidden = false; search.focus(); }));
    }));
    if (!writable) actions.append(element("small", tr("rex.readonly")));
    if (writable && session) {
      if (pane) { add("focus"); add("zoom"); add("rename-pane", pane.label); add("rename-window", pane.window); }
      add("rename-session", session.label);
      if (pane) {
        add("clear", pane.label || pane.id);
        add("close-pane", pane.label || pane.id);
        add("close-window", pane.window || pane.windowId);
      }
      add("close-session", session.label || session.id);
    }
    dialog.showModal();
    search.focus();
  }
  return { open, close, details, history };
}
