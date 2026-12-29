import type { JsonRecord } from "../../types";

export type Pack = { id: string; compressedBytes: number; bytes: number; languages: string[] };
export type ModelStatus = {
  models: Pack[];
  active?: { modelId: string; language: string };
  source: string;
};

function isPack(pack: unknown): pack is Pack {
  if (!pack || typeof pack !== "object") return false;
  const { id, compressedBytes, bytes, languages } = pack as JsonRecord;
  return typeof id === "string" && /^[a-z]+(-[a-z]+)*$/.test(id)
    && typeof compressedBytes === "number" && compressedBytes > 0 && typeof bytes === "number" && bytes > 0
    && Array.isArray(languages) && languages.length > 0 && languages.every(lang => typeof lang === "string" && lang.length > 0);
}

export function modelStatus(reply: JsonRecord): ModelStatus {
  const { models, source } = reply;
  const active = reply.active as JsonRecord | null;
  if (!Array.isArray(models) || !models.length || !models.every(isPack) || typeof source !== "string"
    || !/^https:\/\/raw\.githubusercontent\.com\/dkaraush\/tinyasr\/[\da-f]{40}\/models\/$/.test(source)) {
    throw Error("Invalid TinyASR model catalog");
  }
  if (active == null && reply.ready === false) return { models, source };
  if (reply.ready !== true || !active || typeof active.modelId !== "string" || typeof active.language !== "string"
    || !models.find(pack => pack.id === active.modelId)?.languages.includes(active.language)) {
    throw Error("Invalid TinyASR model selection");
  }
  return { models, source, active: { modelId: active.modelId, language: active.language } };
}

// Use CLDR for language names but retain TinyASR's exact codes on the wire.
const aliases: Record<string, string> = {
  sr_latn: "sr-Latn", uz_cyrillic: "uz-Cyrl", "no-Bokmål": "nb", "no-Nynorsk": "nn", "ku-Sorani": "ckb",
};
export function languageNames(locale: string) {
  if (typeof Intl.DisplayNames !== "function") return (code: string) => code;
  const names = new Intl.DisplayNames(locale, { type: "language" });
  return (code: string) => {
    try { return names.of(aliases[code] ?? code) || code; } catch { return code; }
  };
}
