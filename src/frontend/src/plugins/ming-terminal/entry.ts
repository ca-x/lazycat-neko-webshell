import "./styles.css";
import type { CommonResources, PluginEntry } from "../host";
import { requestShare } from "./api.ts";
import { createShareController } from "./controller.ts";
import { selectedShareTarget, type Selection } from "./target.ts";
import { renderShareTool } from "./tool-view.ts";

export type EntryResources = CommonResources & {
  root: HTMLElement;
  sidebar: HTMLElement;
  selection: () => Selection;
  refresh: () => void;
};

export function createEntry(resources: EntryResources): PluginEntry {
  const { root, sidebar, tr } = resources;
  const active = () => !sidebar.hidden && !!root.querySelector("[data-ming-terminal]");
  const controller = createShareController({
    target: () => selectedShareTarget(resources.selection()),
    send: requestShare,
    refresh: () => { if (active()) resources.refresh(); },
  });
  let timer: number | undefined;
  const observer = new MutationObserver(() => { if (!active()) close(); });
  function close() {
    observer.disconnect();
    window.clearInterval(timer);
    timer = undefined;
    controller.reset();
    root.querySelector("[data-ming-terminal]")?.remove();
  }

  return {
    id: "ming-terminal",
    configured(plugin) { if (!plugin.enabled) close(); },
    render(plugin) {
      if (sidebar.hidden || resources.disabled(plugin)) { close(); return ""; }
      controller.syncTarget();
      return renderShareTool(controller.state(), tr);
    },
    rendered() {
      const tool = root.querySelector<HTMLElement>("[data-ming-terminal]");
      if (!tool) return;
      const field = (name: string) => tool.querySelector<HTMLInputElement>(`[name="${name}"]`);
      tool.oninput = () => {
        const hub = field("hub");
        if (hub) controller.state().hub = hub.value;
        const approve = tool.querySelector<HTMLButtonElement>('[data-share="approve"]');
        if (approve) {
          const operate = field("operate")?.checked;
          const files = field("files");
          if (files) {
            files.disabled = controller.state().busy || !operate;
            if (files.disabled) files.checked = false;
          }
          approve.disabled = controller.state().busy || !field("verified")?.checked;
          approve.textContent = tr(operate ? "plugin.mingTerminal.approveOperate" : "plugin.mingTerminal.approveRead");
        }
      };
      tool.onclick = event => {
        const button = event.target instanceof Element ? event.target.closest<HTMLButtonElement>("[data-share]") : null;
        if (!button || button.disabled || !root.contains(button) || !active()) return;
        const action = button.dataset.share!;
        if (action === "forget" && !window.confirm(tr("plugin.mingTerminal.confirmForget"))) return;
        void controller.act(action, {
          verified: field("verified")?.checked, operate: field("operate")?.checked, files: field("files")?.checked,
        });
      };
      if (timer !== undefined) return;
      // The tool host replaces its body on tab switches and hides the whole
      // sidebar on close. Neither must retain a pairing code or a live poll.
      observer.observe(root, { childList: true });
      observer.observe(sidebar, { attributes: true, attributeFilter: ["hidden"] });
      timer = window.setInterval(() => { if (active() && !document.hidden) void controller.poll(); }, 2500);
      void controller.act("status");
    },
  };
}
export function renderSettings(): string { return ""; }
export function isSettingsOpen(): boolean { return false; }
