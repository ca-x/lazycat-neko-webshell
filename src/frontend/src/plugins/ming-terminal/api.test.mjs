import assert from "node:assert/strict";
import test from "node:test";
import { hubUrl, requestShare } from "./api.ts";

const invitation = "_-" + "A".repeat(41);
const status = { state: "ready", selector: "dev@owner", pane: "pane-1", hostFingerprint: "host" };

function mockApi(t) {
  const previous = globalThis.window;
  globalThis.window = { location: { href: "https://webshell.example/app/?name=dev#term" } };
  t.after(() => { globalThis.window = previous; });
  const mock = { body: { ...status, invitation }, status: 200 };
  mock.fetch = t.mock.method(globalThis, "fetch", async () => Response.json(mock.body, { status: mock.status }));
  return mock;
}

test("sharing is same-origin JSON POST with the management header and no redirects, referrer or caching", async t => {
  const api = mockApi(t);
  const request = { action: "invite" };
  assert.equal((await requestShare(request)).invitation, invitation);
  const [url, init] = api.fetch.mock.calls[0].arguments;
  assert.equal(String(url), "https://webshell.example/app/api/ming-terminal");
  assert.equal(init.method, "POST");
  assert.equal(init.credentials, "same-origin");
  assert.equal(init.redirect, "error");
  assert.equal(init.referrerPolicy, "no-referrer");
  assert.equal(init.cache, "no-store");
  assert.equal(init.headers["x-neko-remoted-request"], "1");
  assert.equal(init.headers["content-type"], "application/json");
  assert.deepEqual(JSON.parse(init.body), request);
  assert.deepEqual(await requestShare({ action: "status" }), status);
});

test("invalid permissions, malformed pairing codes and failed requests never expose response bodies", async t => {
  const api = mockApi(t);
  for (const bad of [undefined, invitation.slice(1), invitation + "Z", "+".repeat(43)]) {
    api.body = { ...status, invitation: bad };
    await assert.rejects(requestShare({ action: "invite" }), { message: "Invalid invitation" });
  }
  for (const bad of [
    { state: "unknown" }, { pending: { request: "id", fingerprint: "" } }, { paired: { fingerprint: "id", operate: "false" } },
    { pending: { request: "id", fingerprint: "one" }, paired: { fingerprint: "two", operate: false } },
    { paired: { fingerprint: "id", operate: false, files: true } },
    { paired: { fingerprint: "id", operate: true, files: "false" } },
    { hostFingerprint: "  " }, { connected: "false" },
  ]) {
    api.body = { ...status, ...bad, invitation };
    await assert.rejects(requestShare({ action: "status" }), { message: "Invalid sharing status" });
  }
  api.status = 403;
  api.body = { state: "error", code: "comparison", message: invitation };
  await assert.rejects(requestShare({ action: "status" }), { message: "HTTP 403", authorizationLost: true });
});

test("only explicit HTTPS Hub addresses without credentials, query parameters or fragments are accepted", () => {
  assert.equal(hubUrl("https://hub.example:8443/app/")?.pathname, "/app/");
  for (const url of ["http://hub.example", "//hub.example", "https:///hub.example", "https://user@hub.example",
    "https://hub.example:0", "https://hub.example/?sdk=test", "https://hub.example/#fragment", "https://hub.example\\evil", "https://hub.example/\u0001"]) {
    assert.equal(hubUrl(url), undefined);
  }
});
