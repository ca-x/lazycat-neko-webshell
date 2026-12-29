import { cleanup, computed, effect, setColorScheme, signal, Storage } from "nsh";
import { desktopPlugins } from "../plugins/entries.generated";
import { terminalThemes } from "./themes";

export type Appearance = "system" | "light" | "dark";
export type CursorStyle = "block" | "bar" | "underline";
export type Preferences = ReturnType<typeof preferences>;
export const defaultFont = 14;
export const minFont = 8;
export const maxFont = 40;
export const lineHeightRange = { min: 1.05, max: 1.60, initial: 1.4 };
export const scrollbackRange = { min: 1000, max: 100000, initial: 10000 };
const clamp = (size: number) => Math.min(maxFont, Math.max(minFont, size));

function numberIn(range: { min: number; max: number }, integer = false) {
  return (saved: string) => {
    if (!/^\d+(\.\d+)?$/.test(saved)) return undefined;
    const n = Number(saved);
    return n >= range.min && n <= range.max && (!integer || Number.isInteger(n)) ? n : undefined;
  };
}

function flag(key: string, initial: boolean) {
  return preference<boolean>(key, initial, saved => saved === "true" ? true : saved === "false" ? false : undefined);
}

/** A late disk read must not undo a shortcut pressed just after launch. */
function preference<T extends string | number | boolean>(key: string, initial: T, parse: (stored: string) => T | undefined) {
  const value = signal<T>(initial);
  let restore = true;
  cleanup(() => { restore = false; });
  const ready = Storage.getItem(key).then(saved => {
    if (!restore || saved == null) return;
    const next = parse(saved);
    if (next !== undefined) value.set(next);
  }).catch(() => { /* Unavailable storage must never prevent opening a shell. */ });

  function change(next: T) {
    const saved = String(next);
    if (parse(saved) !== next) return;
    restore = false;
    value.set(next);
    void Storage.setItem(key, saved).catch(() => { /* Apply in memory for this run. */ });
  }
  return { value, change, ready };
}

export function preferences() {
  const themes = terminalThemes();
  const face = preference<"hack" | "maple">("desktop.terminal.font", "hack", saved =>
    saved === "hack" || saved === "maple" ? saved : undefined);
  const appearance = preference<Appearance>("desktop.appearance", "system", saved =>
    saved === "system" || saved === "light" || saved === "dark" ? saved : undefined);
  const font = preference<number>("desktop.terminal.fontSize", defaultFont, numberIn({ min: minFont, max: maxFont }, true));
  const lineHeight = preference<number>("desktop.terminal.lineHeight", lineHeightRange.initial, numberIn(lineHeightRange));
  const cursorStyle = preference<CursorStyle>("desktop.terminal.cursorStyle", "block", saved =>
    saved === "block" || saved === "bar" || saved === "underline" ? saved : undefined);
  const cursorBlink = flag("desktop.terminal.cursorBlink", false);
  const scrollback = preference<number>("desktop.terminal.scrollback", scrollbackRange.initial, numberIn(scrollbackRange, true));
  // Only start tools after restoring all their switches. Never make the first
  // PTY wait on storage or start a previously disabled tool in the meantime.
  const plugins = Object.fromEntries(desktopPlugins.map(({ id, enabled }) =>
    [id, flag(`desktop.tools.${id}.enabled`, enabled)] as const));
  const restored = signal(false);
  let live = true;
  cleanup(() => { live = false; });
  void Promise.all(Object.values(plugins).map(p => p.ready)).then(() => { if (live) restored.set(true); });
  const enabledPlugins = computed(() => restored()
    ? desktopPlugins.filter(p => plugins[p.id].value()).map(p => p.id) : undefined);
  const increase = () => font.change(clamp(font.value() + 1));
  const decrease = () => font.change(clamp(font.value() - 1));
  const reset = () => font.change(defaultFont);
  const zoomKeys = { "mod+=": increase, "mod+shift+=": increase, "mod+-": decrease, "mod+0": reset };
  effect(() => setColorScheme(appearance.value()));
  return { font: font.value, increase, decrease, reset, zoomKeys, appearance, face, themes,
    lineHeight, cursorStyle, cursorBlink, scrollback, plugins, enabledPlugins,
    chooseTheme: themes.choose };
}
