import { translate, type MessageKey } from "../i18n";
import { updatePluginFilters } from "../plugins/settings/filters";
import { escapeHtml } from "../utils";

const sectionTerms: Record<string, string> = {
  "remote-hosts": "SSH OpenSSH key hosts 密钥 服务器",
  "remote-control": "relay pairing devices 配对 设备 中继",
  voice: "ASR TTS speech 语音识别 朗读 麦克风",
  plugins: "plugins tools 插件 工具",
};

// Only index public UI labels. Never read values, user-supplied profiles, paths or draft dialogs.
const labels = [
  ".settings-panel-intro h3", ".settings-disclosure-title", "[data-font-tab]",
  "label.field > span[data-i18n]", "label.field > span > span[data-i18n]", "label.switch > span[data-i18n]",
  ".ai-voice-enable-row strong", ".plugin-name",
].join(",");

type Match = { title: string; context: string; section: string; label: HTMLElement; plugin?: string; rank: number };

function search(page: HTMLElement, query: string) {
  const words = query.toLowerCase().split(/\s+/);
  const matches: Match[] = [];
  for (const panel of page.querySelectorAll<HTMLElement>("[data-settings-panel]")) {
    const section = panel.dataset.settingsPanel!;
    const heading = panel.querySelector(".settings-panel-intro h3")!.textContent!;
    for (const label of panel.querySelectorAll<HTMLElement>(labels)) {
      const plugin = label.closest<HTMLElement>(".plugin-item");
      if (plugin && !label.matches(".plugin-name")) continue;
      if (panel.contains(label.closest('[aria-modal="true"]')) || label.closest('[hidden]:not([data-settings-panel],[data-font-panel],.plugin-item)')) continue;
      const title = label.textContent?.trim();
      if (!title) continue;
      const key = label.dataset.i18n as MessageKey | undefined;
      const group = label.closest(".settings-disclosure")?.querySelector(".settings-disclosure-title");
      const context = group && group !== label ? `${heading} / ${group.textContent}` : heading;
      const extra = label.matches("h3") ? sectionTerms[section] : plugin?.querySelector(".plugin-description")?.textContent
        ?? label.closest("summary")?.querySelector(".settings-disclosure-description")?.textContent;
      const primary = [title, plugin?.dataset.pluginId, key && translate("en", key), key && translate("zh-CN", key)].join(" ").toLowerCase();
      const text = `${primary} ${extra ?? ""} ${context}`.toLowerCase();
      if (!words.every(word => text.includes(word)) || !words.some(word => `${primary} ${extra ?? ""}`.toLowerCase().includes(word))) continue;
      const rank = title.toLowerCase() === query.toLowerCase() ? 0 : words.every(word => primary.includes(word)) ? 1 : 2;
      matches.push({ title, context, section, label, plugin: plugin?.dataset.pluginId, rank });
    }
  }
  return matches.sort((a, b) => a.rank - b.rank);
}

function reveal(page: HTMLElement, match: Match, select: (section: string) => void) {
  select(match.section);
  let target = match.label;
  if (match.plugin) {
    // Switching to Plugins replaces its markup. Resolve the live row by id, not by index.
    const list = page.querySelector<HTMLElement>("#pluginList")!;
    const row = list.querySelector<HTMLElement>(`[data-plugin-id="${CSS.escape(match.plugin)}"]`);
    if (!row) return;
    if (row.hidden) updatePluginFilters(list, "all");
    const config = row.querySelector("details");
    if (config) config.open = true;
    target = config?.querySelector("summary") ?? row.querySelector<HTMLElement>("[data-plugin-toggle]")!;
  } else if (target.matches("h3")) {
    target = target.closest<HTMLElement>("[data-settings-panel]")!;
  } else {
    const fontTab = target.dataset.fontTab ?? target.closest<HTMLElement>("[data-font-panel]")?.dataset.fontPanel;
    if (fontTab) page.querySelector<HTMLButtonElement>(`[data-font-tab="${fontTab}"]`)?.click();
    for (let node = target.parentElement; node && node !== page; node = node.parentElement) {
      if (node instanceof HTMLDetailsElement) node.open = true;
    }
    target = target.closest("summary") ?? target.closest("label")?.control ?? target;
  }
  if (target.tabIndex < 0 || target.matches(":disabled")) {
    target = target.closest<HTMLElement>("label") ?? target;
    target.tabIndex = -1;
  }
  target.focus({ preventScroll: true });
  target.scrollIntoView({ block: match.plugin ? "start" : "nearest", behavior: "instant" });
}

export function bindSettingsSearch(page: HTMLElement, select: (section: string) => void) {
  const root = page.querySelector<HTMLElement>(".settings-search")!;
  const input = root.querySelector("input")!;
  const clear = root.querySelector("button")!;
  const popup = root.querySelector<HTMLElement>(".settings-search-popup")!;
  const results = root.querySelector<HTMLElement>("[role=listbox]")!;
  const empty = root.querySelector("p")!;
  let matches: Match[] = [];
  let index = 0;

  function reset() {
    input.value = "";
    clear.hidden = popup.hidden = true;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
    results.replaceChildren();
    matches = [];
  }
  function highlight(next: number) {
    results.children[index]?.setAttribute("aria-selected", "false");
    index = next;
    const result = results.children[index];
    result.setAttribute("aria-selected", "true");
    input.setAttribute("aria-activedescendant", result.id);
    result.scrollIntoView({ block: "nearest", behavior: "instant" });
  }
  function choose(match: Match) {
    reset();
    reveal(page, match, select);
  }
  input.addEventListener("input", () => {
    const query = input.value.trim();
    if (!query) return reset();
    matches = search(page, query);
    results.innerHTML = matches.map(({ title, context }, i) => `<div role="option" id="setting-result-${i}" data-result="${i}">
      <span>${escapeHtml(title)}</span>${title === context ? "" : `<small>${escapeHtml(context)}</small>`}</div>`).join("");
    clear.hidden = popup.hidden = false;
    empty.hidden = Boolean(matches.length);
    input.setAttribute("aria-expanded", "true");
    input.removeAttribute("aria-activedescendant");
    if (matches.length) highlight(0);
  });
  root.addEventListener("keydown", event => {
    if (event.isComposing || popup.hidden) return;
    if (event.key === "Escape") {
      event.stopPropagation();
      event.preventDefault();
      reset();
      input.focus();
    } else if (event.target === input && matches.length && ["ArrowUp", "ArrowDown", "Enter"].includes(event.key)) {
      event.preventDefault();
      if (event.key === "Enter") choose(matches[index]);
      else highlight((index + (event.key === "ArrowUp" ? -1 : 1) + matches.length) % matches.length);
    }
  });
  results.addEventListener("mousedown", event => event.preventDefault());
  results.addEventListener("click", event => {
    const option = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-result]") : null;
    if (option) choose(matches[Number(option.dataset.result)]);
  });
  clear.addEventListener("click", () => { reset(); input.focus(); });
  root.addEventListener("focusout", event => {
    if (!root.contains(event.relatedTarget as Node | null)) reset();
  });
}
