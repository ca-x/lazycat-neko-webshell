import type { ResttyFontUrlInput } from "restty";

import { CJK_FONT_SOURCE, FONT_PRESETS, PREINSTALLED_FONT_BASE } from "./config";
import type { FontPreset, StoredFont } from "./types";

export function startupFontSourcesFor(font: FontPreset): ResttyFontUrlInput[] {
  const sources = font.resttySources ?? FONT_PRESETS[0]?.resttySources ?? [];
  return sources.map(resolveResttyFontSource);
}

export function resttyFontSourcesFor(font: FontPreset): ResttyFontUrlInput[] {
  return [...startupFontSourcesFor(font), resolveResttyFontSource(CJK_FONT_SOURCE)];
}

export function storedFontToResttyPreset(font: StoredFont): FontPreset | undefined {
  if (!font.id || !font.family || !font.url) return undefined;
  const label = font.label || font.family;
  return {
    id: `custom:${font.id}`,
    label,
    family: quoteFontFamily(font.family),
    resttySources: [
      { url: new URL(font.url, window.location.href).toString(), name: label },
      {
        url: `${PREINSTALLED_FONT_BASE}SymbolsNerdFontMono-Regular.ttf`,
        name: "Symbols Nerd Font Mono",
      },
    ],
    custom: true,
  };
}

function resolveResttyFontSource(source: ResttyFontUrlInput): ResttyFontUrlInput {
  return { ...source, url: new URL(source.url, window.location.href).toString() };
}

function quoteFontFamily(family: string): string {
  return `"${family.replace(/["\\]/g, "\\$&")}", ui-monospace, monospace`;
}
