import { bytes, oversized, profile, type Profile, type Turn } from "./protocol";

export const storageKey = "desktop.tools.ai-chat.profile";
export const maxProfiles = 16;
export const maxSessions = 12;
export const maxTurns = 32;
export const archiveLimit = 512 * 1024;
export type NamedProfile = Profile & { name: string };
export type Snapshot = { name: string; turns: Pick<Turn, "user" | "assistant">[] };

export function validName(name: unknown): name is string {
  return typeof name === "string" && !!name.trim() && name.length <= 48 &&
    !/[\x00-\x1f\x7f-\x9f\u061c\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/.test(name);
}

// A last guard, not a promise to detect arbitrary private text. Snapshots
// require separate consent, even when the service itself is remembered.
export function sensitive(value: string, key = "") {
  return (!!key.trim() && value.includes(key.trim())) ||
    /-----BEGIN|PRIVATE KEY-----|\b(?:sk-|ghp_|github_pat_|eyJ)[\w-]+|\b(?:pass(?:wd|word)|token|api[_-]?key|secret)\s*[:=]|\bbearer\s+\S/i.test(value);
}

export function sameTarget(a: Profile, b: Profile) {
  return a.provider === b.provider && a.baseUrl.trim() === b.baseUrl.trim() && a.model.trim() === b.model.trim();
}

// Old installations stored a single unnamed profile. Never reserialize the
// raw object: only validated metadata has a path back to Storage or the wire.
export function readProfiles(raw: string | null): NamedProfile[] {
  if (raw === null) return [];
  if (raw.length > 128 * 1024) throw new Error();
  const parsed = JSON.parse(raw);
  const rows = Array.isArray(parsed) ? parsed : [{ ...parsed, name: "默认配置" }];
  if (!rows.length || rows.length > maxProfiles) throw new Error();
  const names = new Set<string>();
  return rows.map(row => {
    const target = profile(row);
    if (!target || !validName(row.name)) throw new Error();
    const name = row.name.trim();
    if (names.has(name) || [name, target.baseUrl, target.model].some(text => sensitive(text))) throw new Error();
    names.add(name);
    return { name, ...target };
  });
}

// A separate record allows deleting even a damaged archive without reading
// its contents. The actual protocol, address and model must also match.
export const archiveKey = (name: string) => `desktop.tools.ai-chat.history.${name}`;

export function readArchive(raw: string | null, target: NamedProfile, key = ""): Snapshot[] {
  if (raw === null) return [];
  if (raw.length > archiveLimit || bytes(raw) > archiveLimit) throw new Error();
  const data = JSON.parse(raw);
  const saved = profile(data?.target);
  if (data?.version !== 1 || !saved || !sameTarget(saved, target) || data.target.name !== target.name ||
    !Array.isArray(data.sessions) || data.sessions.length > maxSessions) throw new Error();
  const names = new Set<string>();
  return data.sessions.map((item: Snapshot) => {
    if (!validName(item?.name) || sensitive(item.name, key) || names.has(item.name.trim()) || !Array.isArray(item.turns) ||
      !item.turns.length || item.turns.length > maxTurns) throw new Error();
    const name = item.name.trim();
    names.add(name);
    const turns = item.turns.map(turn => {
      if (typeof turn?.user !== "string" || !turn.user.trim() || oversized(turn.user) ||
        typeof turn.assistant !== "string" || !turn.assistant.trim() || bytes(turn.assistant) > 64 * 1024 ||
        sensitive(turn.user, key) || sensitive(turn.assistant, key)) throw new Error();
      return { user: turn.user, assistant: turn.assistant };
    });
    return { name, turns };
  });
}
