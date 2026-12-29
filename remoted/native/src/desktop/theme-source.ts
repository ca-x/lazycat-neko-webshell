/** The only data that can cross from a Ghostty file to the terminal renderer. */
export interface ThemeColors {
  background: number;
  foreground: number;
  cursor: number;
  cursor_text: number;
  selection_background: number;
  selection_foreground: number;
  palette: number[];
}

export function rgb(value: number) {
  return `#${value.toString(16).padStart(6, "0")}`;
}

/** nsh-ghostty's JSON patch has no cursor-text slot. Keep it for editing and preview. */
export function themePatch(theme: ThemeColors) {
  return JSON.stringify({
    background: rgb(theme.background), foreground: rgb(theme.foreground), cursor: rgb(theme.cursor),
    selectionBackground: rgb(theme.selection_background), selectionForeground: rgb(theme.selection_foreground),
    palette: theme.palette.map(rgb),
  });
}

const maxBytes = 64 * 1024;
const keys = new Set(["background", "foreground", "cursor-color", "cursor-text", "selection-background", "selection-foreground", "palette"]);
type Selection = number | "cell-foreground" | "cell-background";
type Parsed = { colors: ThemeColors; source: string; error?: never } | { error: string; colors?: never; source?: never };

function hex(text: string) {
  const match = /^(?:#|0x)?([a-f\d]{3}|[a-f\d]{6})$/i.exec(text);
  if (!match) return undefined;
  const digits = match[1];
  return parseInt(digits.length === 3 ? digits.replace(/./g, "$&$&") : digits, 16);
}

/** Match the catalog exporter: sparse colors fall back to Ghostty Default, never
 * to the last draft or the active terminal. No config loading, includes or commands. */
export function parseThemeSource(source: string, base: ThemeColors): Parsed {
  if (source.length > maxBytes || new TextEncoder().encode(source).length > maxBytes) {
    return { error: "主题源码不能超过 64 KiB。" };
  }
  const lines = source.split(/\r\n?|\n/);
  const kept: string[] = [];
  const palette = base.palette.slice();
  let background: number | undefined, foreground: number | undefined;
  let cursor: number | undefined, cursorText: number | undefined;
  let selectionBg: Selection = base.selection_background;
  let selectionFg: Selection = base.selection_foreground;
  let hasPalette = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    if (!line || line.startsWith("#")) {
      kept.push(lines[i]);
      continue;
    }
    const key = /^[\w-]+/.exec(line)?.[0];
    if (!key || !keys.has(key)) continue;
    const assignment = line.slice(key.length).trimStart();
    if (!assignment.startsWith("=")) return { error: `第 ${i + 1} 行：${key} 后缺少 =。` };
    let value = assignment.slice(1).trim();
    let index = 0;
    if (key === "palette") {
      const entry = /^(\d{1,3})\s*=\s*(.*)$/.exec(value);
      if (!entry || Number(entry[1]) > 255) return { error: `第 ${i + 1} 行：调色板编号应为 0 到 255。` };
      index = Number(entry[1]);
      value = entry[2];
    }
    value = /^(\S+)\s+#/.exec(value)?.[1] ?? value;
    const color = hex(value);
    if ((key === "selection-background" || key === "selection-foreground") &&
        (value === "cell-foreground" || value === "cell-background")) {
      if (key === "selection-background") selectionBg = value;
      else selectionFg = value;
    } else {
      if (color === undefined) return { error: `第 ${i + 1} 行：${key} 需要 #RGB 或 #RRGGBB 颜色。` };
      switch (key) {
        case "background": background = color; break;
        case "foreground": foreground = color; break;
        case "cursor-color": cursor = color; break;
        case "cursor-text": cursorText = color; break;
        case "selection-background": selectionBg = color; break;
        case "selection-foreground": selectionFg = color; break;
        case "palette": palette[index] = color; hasPalette = true; break;
      }
    }
    kept.push(lines[i]);
  }
  if (background === undefined && foreground === undefined && !hasPalette) {
    return { error: "请粘贴包含 background、foreground 或 palette 的 Ghostty 主题。" };
  }
  const fg = foreground ?? base.foreground;
  const bg = background ?? base.background;
  const resolve = (value: Selection) => value === "cell-foreground" ? fg : value === "cell-background" ? bg : value;
  return {
    source: kept.join("\n").trim(),
    colors: {
      foreground: fg, background: bg, cursor: cursor ?? foreground ?? base.cursor,
      cursor_text: cursorText ?? background ?? base.cursor_text,
      selection_background: resolve(selectionBg), selection_foreground: resolve(selectionFg), palette,
    },
  };
}
