/** Local display metadata only. Zero leaves port resolution to OpenSSH. */
export interface SshProfile {
  name: string;
  target: string;
  port: number;
}

export const storageKey = "desktop.ssh.profiles";

export function validName(name: string) {
  return name.trim().length > 0 && name.trim().length <= 120 &&
    !/[\x00-\x1f\x7f-\x9f\u200b-\u200f\u2028-\u202e\u2066-\u2069]/.test(name);
}

function identifier(value: string) {
  return value.split(".").every(part => /^[a-zA-Z0-9_][a-zA-Z0-9_-]{0,62}$/.test(part) && !part.endsWith("-"));
}

function ipv4(host: string) {
  const parts = host.split(".");
  return parts.length === 4 && parts.every(part => /^(0|[1-9][0-9]{0,2})$/.test(part) && Number(part) <= 255);
}

function ipv6(host: string) {
  // An embedded IPv4 tail takes two of the eight 16-bit groups.
  const tail = host.slice(host.lastIndexOf(":") + 1);
  if (tail.includes(".")) {
    if (!ipv4(tail)) return false;
    host = host.slice(0, -tail.length) + "0:0";
  }
  const sides = host.split("::");
  if (sides.length > 2) return false;
  const groups = sides.flatMap(side => side ? side.split(":") : []);
  return (sides.length === 2 ? groups.length < 8 : groups.length === 8) &&
    groups.every(group => /^[a-fA-F0-9]{1,4}$/.test(group));
}

/** Match local/ssh.rs. Never trim or split a command into a destination. */
export function validTarget(target: string) {
  if (target.length > 64 + 1 + 253) return false;
  const at = target.indexOf("@");
  if (at >= 0 && (at > 64 || !identifier(target.slice(0, at)))) return false;
  const host = target.slice(at + 1);
  if (host.includes(":")) return ipv6(host);
  if (host.includes(".") && /^[0-9.]+$/.test(host)) return ipv4(host);
  return host.length <= 253 && identifier(host);
}

/** Only an empty field means unspecified. Reject signs, fractions and exponents. */
export function parsePort(value: string): number | undefined {
  if (value === "") return 0;
  const port = Number(value);
  if (/^[0-9]{1,5}$/.test(value) && port > 0 && port <= 65535) return port;
}

function readProfile(item: unknown): SshProfile | undefined {
  if (!item || typeof item !== "object" || !("name" in item && "target" in item && "port" in item)) return;
  const { name, target, port } = item;
  if (typeof name !== "string" || !validName(name) || typeof target !== "string" || !validTarget(target) ||
      typeof port !== "number" || !Number.isInteger(port) || port < 0 || port > 65535) return;
  // Never forward or re-save arbitrary properties from Storage.
  return { name: name.trim(), target, port };
}

/** Names are unique within this picker; no extra ID or last selection is persisted. */
export function readProfiles(raw: string | null) {
  const profiles: SshProfile[] = [];
  const names = new Set<string>();
  let items: unknown;
  try {
    items = raw === null ? [] : JSON.parse(raw);
  } catch {
    return { profiles, skipped: true };
  }
  if (!Array.isArray(items)) return { profiles, skipped: true };
  for (const item of items) {
    const profile = readProfile(item);
    if (!profile || names.has(profile.name)) continue;
    names.add(profile.name);
    profiles.push(profile);
  }
  return { profiles, skipped: profiles.length !== items.length };
}
