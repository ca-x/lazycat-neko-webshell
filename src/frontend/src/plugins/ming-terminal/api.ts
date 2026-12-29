import { RemoteApiError, remoteRequestInit } from "../../remote-control/api.ts";
import type { ShareTarget } from "./target.ts";

export type ShareRequest =
  | { action: "status" | "stop" | "invite" | "revoke" | "forget" }
  | ({ action: "start"; hub?: string } & ShareTarget)
  | { action: "approve"; request: string; operate: boolean; files?: true }
  | { action: "reject"; request: string };

export type ShareStatus = Partial<ShareTarget> & {
  state: "off" | "enrolling" | "starting" | "ready" | "error";
  message?: string;
  verificationUri?: string;
  code?: string;
  hostFingerprint?: string;
  invitation?: string;
  pending?: { request: string; fingerprint: string };
  paired?: { fingerprint: string; operate: boolean; files?: boolean };
  connected?: boolean;
};

export function hubUrl(value: string): URL | undefined {
  if (value.length > 2048 || /\p{Cc}/u.test(value) || !/^https:\/\/[^/\s\\?#@]+(?:\/[^\s\\?#]*)?$/i.test(value)) return;
  try {
    const url = new URL(value);
    if (url.port === "0") return;
    if (!url.username && !url.password) return url;
  } catch { /* Invalid URL. */ }
}

function present(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

export async function requestShare(request: ShareRequest): Promise<ShareStatus> {
  const response = await fetch(new URL("./api/ming-terminal", window.location.href), {
    ...remoteRequestInit(request), redirect: "error", referrerPolicy: "no-referrer",
  });
  // Never put an enrollment code, invitation or response body into an exception.
  if (!response.ok) throw new RemoteApiError(response.status, undefined, `HTTP ${response.status}`);
  const value = await response.json().catch(() => undefined);
  if (!value || !["off", "enrolling", "starting", "ready", "error"].includes(value.state)
    || [value.selector, value.pane, value.message, value.code, value.verificationUri]
      .some(field => field != null && typeof field !== "string")
    || (value.hostFingerprint != null && !present(value.hostFingerprint))
    || (value.pending != null && (!present(value.pending.request) || !present(value.pending.fingerprint) || value.paired))
    || (value.paired != null && (!present(value.paired.fingerprint) || typeof value.paired.operate !== "boolean"
      || (value.paired.files !== undefined && typeof value.paired.files !== "boolean")
      || (value.paired.files && !value.paired.operate)))
    || (value.connected != null && typeof value.connected !== "boolean")) {
    throw new Error("Invalid sharing status");
  }
  if (value.state !== "enrolling") {
    delete value.code;
    delete value.verificationUri;
  }
  if (request.action !== "invite" || value.state !== "ready") delete value.invitation;
  else if (typeof value.invitation !== "string" || !/^[\w-]{43}$/.test(value.invitation)) {
    throw new Error("Invalid invitation");
  }
  return value;
}
