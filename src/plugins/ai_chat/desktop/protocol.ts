export const providers = [
  { value: "openai", title: "OpenAI 兼容" },
  { value: "openai-responses", title: "OpenAI Responses" },
  { value: "anthropic", title: "Anthropic" },
] satisfies { value: "openai" | "openai-responses" | "anthropic"; title: string }[];

export type Profile = { provider: typeof providers[number]["value"]; baseUrl: string; model: string };
export type Action = "models" | "test" | "chat";
export interface Turn {
  id: number;
  user: string;
  assistant: string;
  status: "running" | "complete" | "failed" | "stopped";
}

const encoder = new TextEncoder();
export const bytes = (value: string) => encoder.encode(value).length;
export const oversized = (message: string) => bytes(message) > 16 * 1024;
export const validKey = (key: string) => /^[\x21-\x7e]{0,4096}$/.test(key.trim());
export const validModel = (name: string) => !!name.trim() && bytes(name.trim()) <= 256 && !/[\u0000-\u001f\u007f-\u009f]/.test(name.trim());

/** The native adapter validates again. Match literal loopback names, not URL's
 * normalization of abbreviated/decimal IPv4 addresses. */
export function endpoint(value: string) {
  const url = value.trim();
  const authority = /^https?:\/\/([^/]+)/i.exec(url)?.[1];
  if (!authority || bytes(url) > 2048 || /[@?#\\\s\u0000-\u001f]/.test(url)) return;
  const parsed = URL.parse(url);
  if (!parsed || !parsed.hostname || parsed.username || parsed.password) return;
  const local = /^(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?$/i.test(authority);
  if (!local && parsed.protocol !== "https:") return;
  return { local, origin: parsed.origin };
}

// Only this explicit projection can enter or leave profile storage.
export function profile(value: Profile): Profile | undefined {
  const provider = providers.find(p => p.value === value?.provider)?.value;
  if (!provider || typeof value.baseUrl !== "string" || !endpoint(value.baseUrl) ||
      typeof value.model !== "string" || !validModel(value.model)) return;
  return { provider, baseUrl: value.baseUrl.trim(), model: value.model.trim() };
}

const budget = 96 * 1024;
type Exchange = Pick<Turn, "user" | "assistant">;
type Payload = Profile & { apiKey: string; input?: string; history?: Exchange[] };

/** Account for JSON escaping and separators, preserving a contiguous suffix of
 * complete exchanges. A partial/failed response never becomes model context. */
export function request(action: Action, settings: Profile, apiKey: string, input: string, turns: Turn[]): Payload | undefined {
  const auth = { provider: settings.provider, baseUrl: settings.baseUrl.trim(), apiKey: apiKey.trim(), model: settings.model.trim() };
  if (action !== "chat") return bytes(JSON.stringify(auth)) <= budget ? auth : undefined;
  const history: Exchange[] = [];
  const payload = { ...auth, input, history };
  let size = bytes(JSON.stringify(payload));
  if (size > budget || oversized(input)) return;
  for (let i = turns.length - 1; i >= 0 && history.length < 6; i--) {
    const { user, assistant, status } = turns[i];
    if (status !== "complete") continue;
    const pair = { user, assistant };
    size += bytes(JSON.stringify(pair)) + (history.length ? 1 : 0);
    if (size > budget) break;
    history.unshift(pair);
  }
  return payload;
}
