import { getDefaultResttyRuntimeSession } from "restty/internal/runtime";
import type { Terminal } from "restty/xterm";

import { resttyFontSourcesFor } from "../font-registry";
import type { FontPreset } from "../types";

const requested = new WeakMap<Terminal, FontPreset>();

export async function applyPaneFontPreset(term: Terminal, font: FontPreset) {
  if (requested.get(term) === font) return;
  requested.set(term, font);
  const sources = resttyFontSourcesFor(font);
  try {
    // setFonts clears the active faces immediately. Keep rendering with the
    // startup fonts until the complete chain has been downloaded and parsed.
    const store = getDefaultResttyRuntimeSession().getFontResourceStore?.();
    const lease = await store?.acquire(sources.map(source => ({
      ...source,
      kind: "url",
      url: String(source.url),
      label: source.name ?? String(source.url),
    })));
    try {
      if (requested.get(term) !== font || !term.restty) return;
      await term.restty.setFonts(sources);
      // A partial load can be retried on the next appearance update.
      if (lease && lease.faces.length < sources.length && requested.get(term) === font) {
        requested.delete(term);
      }
    } finally {
      lease?.release();
    }
  } catch (error) {
    if (requested.get(term) === font) requested.delete(term);
    throw error;
  }
}
