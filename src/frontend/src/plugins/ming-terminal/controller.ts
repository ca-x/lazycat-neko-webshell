import type { MessageKey } from "../../i18n";
import { RemoteApiError } from "../../remote-control/api.ts";
import { hubUrl, type ShareRequest, type ShareStatus } from "./api.ts";
import { matchesTarget, type ShareTarget } from "./target.ts";

export type ToolState = {
  target?: ShareTarget;
  status?: ShareStatus;
  hub: string;
  busy: boolean;
  error?: MessageKey;
};

type Approval = { verified?: boolean; operate?: boolean; files?: boolean };

// Replacing the tool DOM also clears the user's fingerprint confirmation.
// Keep it only when a poll confirms the exact same request and identities.
function sameStatus(a: ShareStatus, b: ShareStatus): boolean {
  return a.state === b.state && a.selector === b.selector && a.pane === b.pane && a.message === b.message
    && a.code === b.code && a.verificationUri === b.verificationUri && a.invitation === b.invitation
    && a.hostFingerprint === b.hostFingerprint && a.pending?.request === b.pending?.request
    && a.pending?.fingerprint === b.pending?.fingerprint && a.paired?.fingerprint === b.paired?.fingerprint
    && a.paired?.operate === b.paired?.operate && a.paired?.files === b.paired?.files && a.connected === b.connected;
}

export function createShareController(options: {
  target: () => ShareTarget | undefined;
  send: (request: ShareRequest) => Promise<ShareStatus>;
  refresh: () => void;
}) {
  let state: ToolState = { hub: "", busy: false };
  let revision = 0;
  let polling = false;
  let expires = 0;

  function syncTarget() {
    const target = options.target();
    if (target?.selector === state.target?.selector && target?.pane === state.target?.pane) return false;
    state.target = target;
    if (state.status) delete state.status.invitation;
    return true;
  }

  async function send(request: ShareRequest) {
    const read = request.action === "status";
    if (state.busy || (read && polling)) return;
    // A click may supersede an in-flight poll, never another mutation.
    const current = ++revision;
    const previous = state.status;
    const started = Date.now();
    polling = read;
    state.busy = !read || !previous || !!state.error;
    state.error = undefined;
    if (state.busy) options.refresh();
    try {
      const status = await options.send(request);
      if (current !== revision) return;
      const changed = syncTarget();
      if (status.state === "ready" && !status.pending && !status.paired && matchesTarget(state.target, status)
        && previous && matchesTarget(state.target, previous) && previous.hostFingerprint === status.hostFingerprint) {
        if (request.action === "invite") expires = started + 300_000;
        else if (read && previous.invitation && Date.now() < expires) {
          status.invitation = previous.invitation;
        }
      } else {
        delete status.invitation;
      }
      state.status = status;
      if (!state.busy && !changed && previous && sameStatus(previous, status)) return;
      if (request.action === "forget") state.hub = "";
    } catch (error) {
      if (current !== revision) return;
      state.status = undefined;
      state.error = error instanceof RemoteApiError && error.authorizationLost
        ? "plugin.mingTerminal.ownerOnly" : "plugin.mingTerminal.failed";
    } finally {
      if (current === revision) { state.busy = false; polling = false; }
    }
    options.refresh();
  }

  function act(action: string, approval: Approval = {}) {
    if (state.busy) return;
    if (action === "status") return send({ action });
    const { status, target } = state;
    if (!status) return;
    // Stop and revoke are still available if the original terminal goes away.
    if (action === "stop" && status.state !== "off") return send({ action });
    if (action === "forget" && status.state === "off") return send({ action });
    if (action === "revoke" && status.state === "ready") return send({ action });
    if (action === "reject" && status.pending) return send({ action, request: status.pending.request });
    if (syncTarget()) return options.refresh(); // never retarget the click
    if (action === "start" && target && status.state === "off") {
      const hub = state.hub.trim();
      if (hub && !hubUrl(hub)) {
        state.error = "plugin.mingTerminal.invalidHub";
        return options.refresh();
      }
      return send({ action, ...target, ...(hub ? { hub } : {}) });
    }
    if (status.state !== "ready" || !matchesTarget(target, status) || status.paired) return;
    if (action === "invite" && !status.pending) return send({ action });
    if (action === "approve" && status.pending && status.hostFingerprint && approval.verified === true) {
      const operate = approval.operate === true;
      return send({ action, request: status.pending.request, operate,
        ...(operate && approval.files === true ? { files: true } : {}) });
    }
  }

  return {
    state: () => state,
    syncTarget,
    act,
    poll() {
      if (syncTarget()) options.refresh();
      if (state.status && ["enrolling", "starting", "ready"].includes(state.status.state)) return send({ action: "status" });
    },
    reset() {
      revision++;
      state = { hub: "", busy: false };
      polling = false;
      expires = 0;
    },
  };
}
