import { cleanup, computed, signal, Storage } from "nsh";
import { parseThemeSource, themePatch, type ThemeColors } from "./theme-source";

interface Theme extends ThemeColors {
  id: string;
  label: string;
  ghostty_source: string;
}

interface Catalog {
  version: number;
  defaults: { theme_id: string };
  themes: Theme[];
}

interface Library {
  themeId: string;
  customThemes: Theme[];
}

const key = "desktop.terminal.theme";
const maxCustom = 256;
const customId = /^custom-theme:[a-zA-Z0-9_-]{1,80}$/;
const empty: Library = { themeId: "", customThemes: [] };

// scripts/export-native-terminal-themes.mjs exports the Web recommendations
// first and prefixes the full Ghostty collection with `ghostty:`.
async function readCatalog() {
  const response = await fetch("asset:/@neko-terminal-native/themes/catalog.json");
  if (!response.ok) throw new Error("Missing bundled terminal themes");
  const catalog: Catalog = await response.json();
  const byId = new Map(catalog.themes.map(theme => [theme.id, theme]));
  const fallback = byId.get(catalog.defaults.theme_id);
  const base = byId.get("ghostty");
  if (catalog.version !== 1 || !fallback || !base || byId.size !== catalog.themes.length ||
      catalog.themes.some(theme => theme.palette.length !== 256 || !theme.ghostty_source || customId.test(theme.id))) {
    throw new Error("Invalid terminal themes");
  }
  const items = catalog.themes.map(({ id, label }) => ({ value: id, title: label, group: id.startsWith("ghostty:") ? "内置" : "推荐" }));
  return { items, byId, fallback, base };
}

function validName(name: string) {
  return name.length > 0 && name.length <= 80 && !/[\x00-\x1f\x7f-\x9f\u200b-\u200f\u2028-\u202e\u2066-\u2069]/.test(name);
}

/** One write commits the source and its selection together. Preserve the original
 * bare-ID format when there are no custom themes. Recompute colors, never trust
 * serialized patches, and never replace a damaged library with an empty one. */
function serialize({ themeId, customThemes }: Library) {
  if (!customThemes.length) return themeId;
  return JSON.stringify({ version: 1, themeId, customThemes: customThemes.map(({ id, label, ghostty_source }) =>
    ({ id, label, ghosttySource: ghostty_source })) });
}

function restore(raw: string | null, base: ThemeColors) {
  // Older versions store only an ID. A truncated JSON document isn't an ID.
  if (!raw || /^[a-z0-9-]+$|^ghostty:[^"{}\r\n]+$/i.test(raw)) {
    return { library: { themeId: raw ?? "", customThemes: [] }, damaged: false };
  }
  const saved = JSON.parse(raw);
  if (saved.version !== 1 || typeof saved.themeId !== "string" || !Array.isArray(saved.customThemes) ||
      saved.customThemes.length > maxCustom) throw new Error("Invalid theme library");
  const customThemes: Theme[] = [];
  for (const entry of saved.customThemes) {
    if (typeof entry?.id !== "string" || !customId.test(entry.id) || typeof entry.label !== "string" ||
        !validName(entry.label.trim()) || typeof entry.ghosttySource !== "string" ||
        customThemes.some(t => t.id === entry.id || t.label === entry.label.trim())) continue;
    const parsed = parseThemeSource(entry.ghosttySource, base);
    if (parsed.colors) customThemes.push({ id: entry.id, label: entry.label.trim(), ghostty_source: parsed.source, ...parsed.colors });
  }
  return { library: { themeId: saved.themeId as string, customThemes }, damaged: customThemes.length !== saved.customThemes.length };
}

export function terminalThemes() {
  const catalog = signal<Awaited<ReturnType<typeof readCatalog>> | null>();
  const library = signal<Library>(empty);
  const busy = signal(true);
  const warning = signal("");
  const failure = signal("");
  let live = true;
  cleanup(() => { live = false; });
  const asset = readCatalog().catch(() => null);
  async function load() {
    if (!busy()) busy.set(true);
    const [data, raw] = await Promise.all([asset, Storage.getItem(key).catch(() => undefined)]);
    if (!live) return;
    catalog.set(data);
    if (raw === undefined) {
      warning.set("无法读取本机存储。");
    } else if (data) {
      try {
        const result = restore(raw, data.base);
        library.set(result.library);
        warning.set(result.damaged ? "部分自定义主题已损坏，原数据已保留。" : "");
      } catch {
        warning.set("自定义主题数据异常，原数据已保留。");
      }
    }
    busy.set(false);
  }
  void load();

  const custom = computed(() => library().customThemes.find(t => t.id === library().themeId));
  const selected = computed(() => custom() ?? catalog()?.byId.get(library().themeId) ?? catalog()?.fallback);
  const items = computed(() => {
    const extra = library().customThemes.map(t => ({ value: t.id, title: t.label, group: "自定义" }));
    return [...(catalog()?.items ?? []), ...(extra.length ? extra : [
      { value: "empty", title: "暂无自定义主题", disabled: true, group: "自定义" },
    ])];
  });
  const patch = computed(() => {
    const theme = selected();
    return theme && themePatch(theme);
  });

  async function commit(next: Library) {
    if (busy() || warning()) return;
    busy.set(true);
    failure.set("");
    try {
      await Storage.setItem(key, serialize(next));
      if (live) library.set(next);
    } catch {
      if (live) failure.set("未能保存主题，原配色未变。请检查本机存储后重试。");
    } finally {
      if (live) busy.set(false);
    }
  }

  function choose(id: string | null) {
    if (busy() || !id || id === selected()?.id) return;
    if (!catalog()?.byId.has(id) && !library().customThemes.some(t => t.id === id)) return;
    const next = { ...library(), themeId: id };
    if (warning()) library.set(next); // Read-only recovery: an explicitly temporary choice.
    else void commit(next);
  }

  function nameError(label: string, editing?: string) {
    const name = label.trim();
    if (!name) return "请输入主题名称。";
    if (!validName(name)) return "主题名称应在 80 个字符以内，不能包含控制字符。";
    if (library().customThemes.some(t => t.id !== editing && t.label === name)) return "已有同名自定义主题，请换个名称。";
    if (!editing && library().customThemes.length >= maxCustom) return "自定义主题已达上限，请先删除一个主题。";
  }

  function save(label: string, source: string, editing?: string) {
    const data = catalog();
    if (!data || (editing && editing !== custom()?.id) || nameError(label, editing)) return;
    const parsed = parseThemeSource(source, data.base);
    if (!parsed.colors) return;
    const id = editing ?? `custom-theme:${crypto.randomUUID()}`;
    const theme = { id, label: label.trim(), ghostty_source: parsed.source, ...parsed.colors };
    const current = library().customThemes;
    void commit({ themeId: id, customThemes: editing ? current.map(t => t.id === id ? theme : t) : [...current, theme] });
  }

  function remove(id: string) {
    const data = catalog();
    if (!data || custom()?.id !== id) return;
    void commit({ themeId: data.fallback.id, customThemes: library().customThemes.filter(t => t.id !== id) });
  }

  return { catalog, selected, patch, items, custom, busy, warning, failure, load, choose, nameError, save, remove };
}
