import assert from "node:assert/strict";
import test from "node:test";
import { RemoteApiError } from "../../remote-control/api.ts";
import { createShareController } from "./controller.ts";

const target = { selector: "dev@owner", pane: "pane-7" };
const ready = { state: "ready", ...target, hostFingerprint: "local" };
const pending = { ...ready, pending: { request: "request-1", fingerprint: "viewer" } };
const invitation = "A".repeat(43);

function fixture(status = { state: "off" }) {
  const app = { target, status, calls: [], renders: 0 };
  const controller = createShareController({
    target: () => app.target,
    refresh: () => { app.renders++; },
    send: async request => {
      app.calls.push(request);
      if (app.status instanceof Error) throw app.status;
      return structuredClone(await app.status);
    },
  });
  controller.syncTarget();
  return Object.assign(app, controller);
}

test("opening only checks status; start needs owner status, explicit target and a safe Hub or saved enrollment", async () => {
  const app = fixture();
  await app.act("start");
  await app.act("status");
  await app.poll();
  app.state().hub = "http://insecure.example";
  await app.act("start");
  assert.equal(app.state().error, "plugin.mingTerminal.invalidHub");
  assert.deepEqual(app.calls, [{ action: "status" }]);
  const renders = app.renders;
  await app.act("status");
  assert.ok(app.renders > renders);
  app.state().hub = " https://hub.example/site ";
  app.status = { state: "starting", ...target };
  await app.act("start");
  assert.deepEqual(app.calls.at(-1), { action: "start", ...target, hub: "https://hub.example/site" });
  app.status = { state: "off" };
  await app.act("stop");
  await app.act("forget");
  assert.equal(app.state().hub, "");
  await app.act("start");
  assert.deepEqual(app.calls.slice(-3), [{ action: "stop" }, { action: "forget" }, { action: "start", ...target }]);
});

test("a stale click never selects the replacement pane or grants access to a different target", async () => {
  const app = fixture();
  await app.act("status");
  app.target = { ...target, pane: "pane-8" };
  await app.act("start");
  app.status = ready;
  await app.act("status");
  await app.act("invite");
  app.status = pending;
  await app.poll();
  app.target = { ...target, selector: "dev@other" };
  await app.act("approve", { verified: true, operate: true });
  await app.act("approve", { verified: true });
  assert.deepEqual(app.calls.map(c => c.action), ["status", "status", "status"]);
  app.target = undefined;
  app.status = ready;
  await app.act("reject");
  await app.act("revoke");
  await app.act("stop");
  assert.deepEqual(app.calls.slice(-3), [{ action: "reject", request: "request-1" }, { action: "revoke" }, { action: "stop" }]);
});

test("approval requires both fingerprints, explicit verification, and a separate opt-in for control", async () => {
  for (const operate of [undefined, "true", false, true]) {
    const app = fixture({ ...pending, hostFingerprint: undefined });
    await app.act("status");
    await app.act("approve", { verified: true, operate });
    app.status = pending;
    await app.poll();
    await app.act("approve", { operate });
    await app.act("invite");
    const renders = app.renders;
    await app.poll();
    assert.equal(app.renders, renders, "unchanged polling must not reset the verification controls");
    assert.deepEqual(app.calls.map(c => c.action), ["status", "status", "status"]);
    app.status = { ...ready, paired: { fingerprint: "viewer", operate: operate === true } };
    await app.act("approve", { verified: true, operate });
    await app.act("approve", { verified: true, operate: true });
    await app.act("invite");
    assert.deepEqual(app.calls.slice(3), [{ action: "approve", request: "request-1", operate: operate === true }]);
  }
});

test("uploads require a separate explicit grant together with interactive access", async () => {
  for (const [operate, files] of [[true, true], [false, true], [true, false], [true, "true"]]) {
    const app = fixture(pending);
    await app.act("status");
    await app.act("approve", { verified: true, operate, files });
    assert.deepEqual(app.calls.at(-1), {
      action: "approve", request: "request-1", operate, ...(operate && files === true ? { files: true } : {}),
    });
  }
});

test("a different request or fingerprint forces the verification controls to be replaced", async () => {
  for (const change of [{ hostFingerprint: "other" }, { pending: { ...pending.pending, request: "new" } },
    { pending: { ...pending.pending, fingerprint: "new viewer" } }]) {
    const app = fixture(pending);
    await app.act("status");
    const renders = app.renders;
    app.status = { ...pending, ...change };
    await app.poll();
    assert.equal(app.renders, renders + 1);
  }
});

test("invitation survives ordinary status polls only for the same target, host and five-minute window", async t => {
  t.mock.timers.enable({ apis: ["Date"], now: 1000 });
  for (const change of ["host", "target", "pending", "paired", "expiry", "revoke", "close"]) {
    const app = fixture(ready);
    await app.act("status");
    app.status = { ...ready, invitation };
    await app.act("invite");
    app.status = ready;
    await app.poll();
    assert.equal(app.state().status.invitation, invitation);
    if (change === "host") app.status = { ...ready, hostFingerprint: "other" };
    if (change === "target") app.target = undefined;
    if (change === "pending") app.status = pending;
    if (change === "paired") app.status = { ...ready, paired: { fingerprint: "viewer", operate: false } };
    if (change === "expiry") t.mock.timers.tick(300_000);
    if (change === "revoke") await app.act("revoke");
    if (change === "close") app.reset();
    await app.poll();
    assert.equal(app.state().status?.invitation, undefined, change);
  }
});

test("ignore superseded polls, duplicate clicks and responses after the sidebar closes", async () => {
  const app = fixture(ready);
  await app.act("status");
  const poll = Promise.withResolvers();
  app.status = poll.promise;
  const polling = app.poll();
  const invite = Promise.withResolvers();
  app.status = invite.promise;
  const inviting = app.act("invite");
  await app.act("invite");
  await app.poll();
  invite.resolve({ ...ready, invitation });
  await inviting;
  poll.resolve(pending);
  await polling;
  assert.equal(app.state().status.invitation, invitation);
  assert.deepEqual(app.calls.map(c => c.action), ["status", "status", "invite"]);
  const late = app.poll();
  app.reset();
  await late;
  assert.deepEqual(app.state(), { hub: "", busy: false });
});

test("loss of owner authorization or an unconfirmed response clears sensitive state and all grants", async () => {
  for (const code of [401, 403, 500]) {
    const app = fixture(pending);
    await app.act("status");
    app.status = new RemoteApiError(code, undefined, "not displayed");
    await app.poll();
    assert.equal(app.state().status, undefined);
    assert.equal(app.state().error, code === 500 ? "plugin.mingTerminal.failed" : "plugin.mingTerminal.ownerOnly");
    await app.act("approve", { verified: true, operate: true });
    await app.act("start");
    assert.deepEqual(app.calls.map(c => c.action), ["status", "status"]);
  }
});
