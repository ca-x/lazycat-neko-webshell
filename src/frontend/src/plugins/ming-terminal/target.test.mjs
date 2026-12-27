import assert from "node:assert/strict";
import test from "node:test";
import { selectedShareTarget } from "./target.ts";

const selector = "dev@owner_42";
const pane = {
  selector, id: "workspace:1:pane-7", workspacePaneId: "pane-7", sessionId: "9aadb908-6fc7-43fd-a7c5-13095c4aa901",
  connectionState: "connected", sessionStatus: "running", sessionBackend: "webshell", terminalReplyAuthority: "server",
};
const selection = {
  runtime: { mode: "lightos", lightosFeaturesEnabled: true },
  instance: { kind: 1, selector, status: "running", terminalAvailable: true },
  tab: { selector, activePaneId: pane.id, panes: [{ ...pane, id: "first", workspacePaneId: "pane-1" }, pane] },
};

test("only the exact active pane supplies its full selector and raw Agent pane ID", () => {
  assert.deepEqual(selectedShareTarget(selection), { selector, pane: "pane-7" });
  assert.deepEqual(selectedShareTarget({ ...selection, instance: { ...selection.instance, kind: "INSTANCE_KIND_LIGHTOS" } }), { selector, pane: "pane-7" });
  for (const tab of [undefined, { ...selection.tab, closing: true }, { ...selection.tab, activePaneId: "gone" }, { ...selection.tab, selector: "dev@other" }]) {
    assert.equal(selectedShareTarget({ ...selection, tab }), undefined);
  }
});

test("no generic, unavailable, remote, SSH, MicroVM or ambiguous LightOS target", () => {
  for (const runtime of [{ mode: "generic", lightosFeaturesEnabled: true }, { mode: "lightos", lightosFeaturesEnabled: false }]) {
    assert.equal(selectedShareTarget({ ...selection, runtime }), undefined);
  }
  for (const change of [{ status: "stopped" }, { terminalAvailable: false }, { selector: "dev@other" }, ...[0, 2, 3, 4, "INSTANCE_KIND_SMOLVM"].map(kind => ({ kind }))]) {
    assert.equal(selectedShareTarget({ ...selection, instance: { ...selection.instance, ...change } }), undefined);
  }
  for (const selector of ["dev", "dev@", "dev@ssh", "client:dev@owner", "-dev@owner", "dev@owner@extra"]) {
    assert.equal(selectedShareTarget({ ...selection, instance: { ...selection.instance, selector },
      tab: { ...selection.tab, selector, panes: [{ ...pane, selector }] } }), undefined);
  }
});

test("only a live ordinary server-authority WebShell pane can be shared", () => {
  for (const change of [
    { selector: "dev@other" }, { terminalReplyAuthority: "client" }, { programKind: "herdr" }, { sessionId: "" },
    { sessionStatus: "exited" }, { connectionState: "connecting" }, { closing: true }, { exited: true },
    { processExitObserved: true }, { workspaceRefreshPending: true },
    ...["herdr", "zellij", "rex", "hc", "ssh"].map(sessionBackend => ({ sessionBackend })),
    ...[pane.id, pane.sessionId, "pane-0", "pane-01", "pane-1x"].map(workspacePaneId => ({ workspacePaneId })),
  ]) {
    const tab = { ...selection.tab, panes: [{ ...pane, ...change }] };
    assert.equal(selectedShareTarget({ ...selection, tab }), undefined, JSON.stringify(change));
  }
});
