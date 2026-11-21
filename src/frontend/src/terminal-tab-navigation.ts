export function revealTerminalTab(list: HTMLElement, tab: HTMLElement) {
  const viewport = list.getBoundingClientRect();
  const item = (tab.closest(".tab") ?? tab).getBoundingClientRect();
  const nearest = (start: number, end: number) => start < 0 ? start : Math.max(0, end);
  const left = nearest(item.left - viewport.left, item.right - viewport.right);
  const top = nearest(item.top - viewport.top, item.bottom - viewport.bottom);
  if (left || top) list.scrollBy({ left, top, behavior: "instant" });
}

export function bindTerminalTabNavigation(list: HTMLElement, rename: (id: string) => void) {
  let previousAxis: string | null = null;
  let previousExtent = 0;
  const revealAfterResize = () => {
    const axis = list.getAttribute("aria-orientation") ?? "horizontal";
    const extent = axis === "vertical" ? list.clientHeight : list.clientWidth;
    if (axis === previousAxis && extent === previousExtent) return;
    previousAxis = axis;
    previousExtent = extent;
    const selected = list.querySelector<HTMLElement>(".tab.active");
    if (extent && selected) revealTerminalTab(list, selected);
  };
  new ResizeObserver(revealAfterResize).observe(list);
  new MutationObserver(revealAfterResize).observe(list, { attributes: true, attributeFilter: ["aria-orientation"] });

  list.addEventListener("keydown", (event) => {
    const current = event.target;
    if (!(current instanceof HTMLElement) || !current.matches(".tab-main[data-tab-id]")) return;
    if (event.isComposing || event.keyCode === 229 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const vertical = Boolean(list.closest('[data-tab-layout="vertical"]'));
    const tabs = Array.from(list.querySelectorAll<HTMLElement>(".tab-main[data-tab-id]"));
    const index = tabs.indexOf(current);
    let next: HTMLElement | undefined;
    switch (event.key) {
      case "Home": next = tabs[0]; break;
      case "End": next = tabs.at(-1); break;
      case "ArrowRight": if (vertical) return; next = tabs[(index + 1) % tabs.length]; break;
      case "ArrowLeft": if (vertical) return; next = tabs[(index + tabs.length - 1) % tabs.length]; break;
      case "ArrowDown": if (!vertical) return; next = tabs[(index + 1) % tabs.length]; break;
      case "ArrowUp": if (!vertical) return; next = tabs[(index + tabs.length - 1) % tabs.length]; break;
      case "F2": rename(current.dataset.tabId!); break;
      case "Enter":
      case " ": current.click(); break;
      default: return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (next) {
      next.focus({ preventScroll: true });
      revealTerminalTab(list, next);
    }
  });
}
