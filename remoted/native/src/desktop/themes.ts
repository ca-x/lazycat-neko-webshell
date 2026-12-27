import { cleanup, computed, signal } from "nsh";

// scripts/export-native-terminal-themes.mjs generates this for both native
// clients. The app loads it locally, never from a user or a remote endpoint.
interface Theme {
  id: string;
  label: string;
  background: number;
  foreground: number;
  cursor: number;
  selection_background: number;
  selection_foreground: number;
  palette: number[];
}

interface Catalog {
  version: number;
  defaults: { theme_id: string };
  themes: Theme[];
}

function rgb(value: number) {
  return `#${value.toString(16).padStart(6, "0")}`;
}

function colors(theme: Theme) {
  return JSON.stringify({
    background: rgb(theme.background), foreground: rgb(theme.foreground), cursor: rgb(theme.cursor),
    selectionBackground: rgb(theme.selection_background), selectionForeground: rgb(theme.selection_foreground),
    palette: theme.palette.map(rgb),
  });
}

async function readCatalog() {
  const response = await fetch("asset:/@neko-terminal-native/themes/catalog.json");
  if (!response.ok) throw new Error("Missing bundled terminal themes");
  const catalog: Catalog = await response.json();
  const byId = new Map(catalog.themes.map(theme => [theme.id, theme]));
  const fallback = byId.get(catalog.defaults.theme_id);
  if (catalog.version !== 1 || !fallback || byId.size !== catalog.themes.length ||
      catalog.themes.some(theme => theme.palette.length !== 256)) throw new Error("Invalid terminal themes");
  const items = catalog.themes.map(theme => ({ value: theme.id, title: theme.label }));
  return { items, byId, fallback };
}

/** Resolve once per window. A missing asset never prevents a local shell from starting. */
export function terminalThemes(saved: () => string) {
  const catalog = signal<Awaited<ReturnType<typeof readCatalog>> | null>();
  let live = true;
  cleanup(() => { live = false; });
  void readCatalog().then(data => { if (live) catalog.set(data); }).catch(() => { if (live) catalog.set(null); });
  const selected = computed(() => catalog()?.byId.get(saved()) ?? catalog()?.fallback);
  const patch = computed(() => {
    const theme = selected();
    return theme && colors(theme);
  });
  return { catalog, selected, patch };
}
