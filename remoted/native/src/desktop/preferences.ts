import { cleanup, effect, setColorScheme, signal, Storage } from "nsh";
import { terminalThemes } from "./themes";

export type Appearance = "system" | "light" | "dark";
export const defaultFont = 14;
export const minFont = 8;
export const maxFont = 40;
const clamp = (size: number) => Math.min(maxFont, Math.max(minFont, size));

/** A late disk read must not undo a shortcut pressed just after launch. */
function preference<T extends string | number>(key: string, initial: T, parse: (stored: string) => T | undefined) {
  const value = signal<T>(initial);
  let restore = true;
  cleanup(() => { restore = false; });
  void Storage.getItem(key).then(saved => {
    if (!restore || saved == null) return;
    const next = parse(saved);
    if (next !== undefined) value.set(next);
  }).catch(() => { /* Unavailable storage must never prevent opening a shell. */ });

  function change(next: T) {
    restore = false;
    value.set(next);
    void Storage.setItem(key, String(next)).catch(() => { /* Apply in memory for this run. */ });
  }
  return { value, change };
}

export function preferences() {
  const theme = preference<string>("desktop.terminal.theme", "", saved => saved);
  const themes = terminalThemes(theme.value);
  const face = preference<"hack" | "maple">("desktop.terminal.font", "hack", saved =>
    saved === "hack" || saved === "maple" ? saved : undefined);
  const appearance = preference<Appearance>("desktop.appearance", "system", saved =>
    saved === "system" || saved === "light" || saved === "dark" ? saved : undefined);
  const font = preference<number>("desktop.terminal.fontSize", defaultFont, saved => {
    const points = Number(saved);
    return Number.isInteger(points) && points === clamp(points) ? points : undefined;
  });
  const increase = () => font.change(clamp(font.value() + 1));
  const decrease = () => font.change(clamp(font.value() - 1));
  const reset = () => font.change(defaultFont);
  const zoomKeys = { "mod+=": increase, "mod+shift+=": increase, "mod+-": decrease, "mod+0": reset };
  effect(() => setColorScheme(appearance.value()));
  return { font: font.value, increase, decrease, reset, zoomKeys, appearance, face, themes,
    chooseTheme: (id: string | null) => { if (id && themes.catalog()?.byId.has(id)) theme.change(id); } };
}
