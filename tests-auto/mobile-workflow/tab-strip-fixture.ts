import { createIcons, icons } from "lucide";
import { syncTabsView, type TabViewItem } from "../../src/frontend/src/navigation-views";
import { tabLabelPresentation } from "../../src/frontend/src/tab-labels";
import { bindTerminalTabNavigation } from "../../src/frontend/src/terminal-tab-navigation";
import "../../src/frontend/src/program-status.css";

export function mountStrip() {
  const shell = document.querySelector<HTMLElement>("#webshell")!;
  const original = document.querySelector<HTMLElement>("#tabList")!;
  const list = original.cloneNode(false) as HTMLElement;
  original.replaceWith(list);
  const savedLayout = shell.dataset.tabLayout;
  const hadNamed = shell.classList.contains("has-named-tabs");
  bindTerminalTabNavigation(list, () => {});

  const labels = {
    empty: "", rename: "Rename", close: "Close", pin: "Pin", unpin: "Unpin",
    movePinnedNext: "Next", movePinnedPrevious: "Previous",
  };
  let tabs: TabViewItem[] = [];
  function render(axis: string, onlyPinned: boolean, remote: boolean, agent = false, activePinned = true) {
    shell.dataset.tabLayout = axis;
    shell.classList.toggle("has-named-tabs", !onlyPinned);
    list.setAttribute("aria-orientation", axis);
    tabs = Array.from({ length: 12 }, (_, index) => {
      const active = index === 11;
      const pinned = onlyPinned || (activePinned && active);
      const label = tabLabelPresentation({
        active, pinned, remote, terminalHasText: true, sourceName: "Workspace", terminalName: `Shell ${index}`,
      });
      return {
        id: String(index), ...label, active, pinned, pinnedGlyph: "S", renaming: false,
        canMovePinnedNext: false, canMovePinnedPrevious: false, tone: "ok" as const,
        programStatus: active && agent ? { paneId: "pane", state: "working" as const, icon: "codex" as const, label: "Codex", tone: "ok" as const } : undefined,
        icon: remote ? "monitor-smartphone" : undefined,
      };
    });
    syncTabsView(list, tabs, labels);
    createIcons({ icons });
    list.querySelector(".tab.active")!.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  function selectedVisible() {
    const viewport = list.getBoundingClientRect();
    const active = list.querySelector(".tab.active")!;
    const tab = active.getBoundingClientRect();
    return active.getAttribute("data-tab-view-id") === "11"
      && tab.left >= viewport.left - 1 && tab.right <= viewport.right + 1
      && tab.top >= viewport.top - 1 && tab.bottom <= viewport.bottom + 1;
  }

  function closeTargetReachable() {
    const active = list.querySelector(".tab.active")!;
    const button = active.querySelector<HTMLButtonElement>(".tab-close")!;
    const identity = (active.querySelector(".tab-program-status:not([hidden])")
      ?? active.querySelector(".tab-pin-glyph, .tab-remote-icon"))!.getBoundingClientRect();
    const close = button.getBoundingClientRect();
    return identity.width > 0 && identity.height > 0 && close.width >= 24 && close.height >= 24
      && (close.left >= identity.right || close.top >= identity.bottom)
      && button.contains(document.elementFromPoint(close.left + close.width / 2, close.top + close.height / 2));
  }

  async function browsePastSelection() {
    list.scrollLeft = 0;
    syncTabsView(list, tabs, labels);
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    return list.scrollLeft === 0 && !selectedVisible() && list.querySelector(".tab.active")?.getAttribute("data-tab-view-id") === "11";
  }

  function restore() {
    list.replaceWith(original);
    if (savedLayout) shell.dataset.tabLayout = savedLayout;
    else delete shell.dataset.tabLayout;
    shell.classList.toggle("has-named-tabs", hadNamed);
  }
  return { render, selectedVisible, closeTargetReachable, browsePastSelection, restore };
}
