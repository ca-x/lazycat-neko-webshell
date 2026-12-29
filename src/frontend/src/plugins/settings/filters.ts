const filters = ["all", "enabled", "disabled"] as const;
type Filter = typeof filters[number];

export function renderPluginFilters(): string {
  return `<div class="plugin-toolbar">
    <div class="plugin-filters" role="group" data-i18n-aria="settings.filterPlugins">
      ${filters.map(filter => `<button type="button" data-plugin-filter="${filter}" aria-pressed="${filter === "all"}" aria-controls="pluginList">
        <span data-i18n="settings.filter.${filter}"></span><span data-filter-count></span>
      </button>`).join("")}
    </div>
    <button class="icon-button" id="refreshPlugins" type="button" data-i18n-aria="action.refreshPlugins" data-i18n-title="action.refreshPlugins">
      <i data-lucide="refresh-cw" aria-hidden="true"></i>
    </button>
  </div>
  <p class="plugin-filter-empty" role="status" data-i18n="settings.noMatchingPlugins" hidden></p>`;
}

export function bindPluginFilters(page: HTMLElement) {
  const list = page.querySelector<HTMLElement>("#pluginList")!;
  page.querySelectorAll<HTMLButtonElement>("[data-plugin-filter]").forEach(button => {
    button.addEventListener("click", () => updatePluginFilters(list, button.dataset.pluginFilter as Filter));
  });
}

/** Keep the filter outside the replaceable plugin views. Never tear down a form to filter it. */
export function updatePluginFilters(list: HTMLElement, requested?: Filter) {
  const panel = list.closest("#pluginSettingsPanel");
  if (!panel) return;
  const current = requested ?? panel.querySelector<HTMLElement>('[data-plugin-filter][aria-pressed="true"]')?.dataset.pluginFilter ?? "all";
  const items = list.querySelectorAll<HTMLElement>(".plugin-item");
  const counts = { all: items.length, enabled: 0, disabled: 0 };
  for (const item of items) {
    const status = item.dataset.enabled === "true" ? "enabled" : "disabled";
    counts[status]++;
    item.hidden = current !== "all" && current !== status && !item.querySelector('[aria-modal="true"]');
  }
  for (const button of panel.querySelectorAll<HTMLButtonElement>("[data-plugin-filter]")) {
    const filter = button.dataset.pluginFilter as Filter;
    button.setAttribute("aria-pressed", String(current === filter));
    button.querySelector("[data-filter-count]")!.textContent = String(counts[filter]);
  }
  panel.querySelector<HTMLElement>(".plugin-filter-empty")!.hidden = !items.length || Boolean(list.querySelector(".plugin-item:not([hidden])"));
}
