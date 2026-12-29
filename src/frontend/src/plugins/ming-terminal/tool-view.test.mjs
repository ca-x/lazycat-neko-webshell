import assert from "node:assert/strict";
import test from "node:test";
import { enMessages } from "../../i18n/messages-en.ts";
import { zhCNMessages } from "../../i18n/messages-zh-cn.ts";
import { BUILTIN_PLUGINS } from "../catalog.generated.ts";
import { enabledPluginTools } from "../tool-registry.ts";
import { renderShareTool } from "./tool-view.ts";

const target = { selector: "dev@owner", pane: "pane-2" };
const ready = { ...target, state: "ready", hostFingerprint: "host-fingerprint" };
const pending = { ...ready, pending: { request: "opaque-id", fingerprint: "viewer-fingerprint" } };
const invitation = "A".repeat(43);
const code = "SDK-ABCD-1234-5678";
const enroll = { ...target, state: "enrolling", code, verificationUri: `https://hub.example/app/?sdk=${code}` };
function view(status, options = {}) {
  return renderShareTool({ status, target, busy: false, hub: "https://hub.example/app", ...options }, key => {
    assert.ok(enMessages[key] && zhCNMessages[key], key);
    return enMessages[key];
  });
}

test("generated catalog registers a standalone localized tool; no start until an eligible pane is selected", () => {
  const { frontend } = BUILTIN_PLUGINS.find(p => p.id === "ming-terminal");
  assert.equal(frontend.entry, "ming-terminal/entry.ts");
  assert.equal(frontend.tool, true);
  assert.equal(frontend.nameKey, "plugin.mingTerminal.name");
  assert.equal(frontend.descriptionKey, "plugin.mingTerminal.description");
  const plugin = { id: "ming-terminal", enabled: true, metadata: { backends: "webshell" } };
  assert.deepEqual(enabledPluginTools([{ ...plugin, enabled: false }], "webshell"), []);
  assert.deepEqual(enabledPluginTools([plugin], "herdr"), []);
  assert.deepEqual(enabledPluginTools([plugin], "webshell"), [plugin]);
  assert.doesNotMatch(view(undefined), /data-share="start"/);
  assert.doesNotMatch(view({ state: "off" }, { target: undefined }), /data-share="start"/);
  const html = view({ state: "off" });
  assert.match(html, /dev@owner · pane-2/);
  assert.match(html, /data-share="start"/);
  assert.doesNotMatch(html, /data-share="invite"/);
});

test("enrollment opens the SDK approval screen with only its matching public comparison code", () => {
  const html = view(enroll);
  assert.match(html, new RegExp(`>${code}</code>`));
  assert.ok(html.includes(`href="${enroll.verificationUri}"`));
  assert.match(html, /rel="noopener noreferrer" referrerpolicy="no-referrer"/);
  assert.doesNotMatch(html, /data-share="invite"/);
  for (const base of ["javascript:alert(1)", "https://evil.example", "https://foo@hub.example/", `https://hub.example/app/${code}`, `https://hub.example/app/%53${code.slice(1)}`]) {
    assert.doesNotMatch(view({ ...enroll, verificationUri: `${base}?sdk=${code}` }), /href=/);
  }
  for (const query of ["", "?sdk=SDK-0000-0000-0000", `?sdk=${code}#x`, `?sdk=${code}&token=x`, `?sdk=${code}&sdk=${code}`]) {
    assert.doesNotMatch(view({ ...enroll, verificationUri: `https://hub.example/app/${query}` }), /href=/);
  }
  assert.doesNotMatch(view({ ...enroll, code: invitation, verificationUri: `https://hub.example/?sdk=${invitation}` }), /href=/);
  assert.doesNotMatch(view(enroll, { target: undefined }), /SDK-|href=/);
});

test("both fingerprints are shown, approval starts disabled and read-only, and missing identity blocks it", () => {
  const html = view(pending);
  assert.match(html, /host-fingerprint/);
  assert.match(html, /viewer-fingerprint/);
  assert.match(html, /name="verified"/);
  assert.match(html, /name="operate"/);
  assert.match(html, /name="files"[^>]+disabled/);
  assert.match(html, /~\/MingUploads\//);
  assert.match(html, /64 MiB/);
  assert.match(html, /data-share="approve" disabled>Approve read-only access/);
  assert.doesNotMatch(html, /checked|opaque-id|data-share="invite"/);
  for (const other of [view({ ...pending, hostFingerprint: undefined }), view(pending, { target: undefined })]) {
    assert.doesNotMatch(other, /data-share="approve"/);
    assert.match(other, /data-share="reject"/);
    assert.match(other, /data-share="stop"/);
  }
});

test("pairing codes stay in the selected pane's text only; pairing and revocation are distinct", () => {
  const status = { ...ready, invitation };
  const html = view(status);
  assert.match(html, new RegExp(`>${invitation}</code>`));
  assert.equal(html.split(invitation).length, 2);
  assert.doesNotMatch(html, /href=|data-share="approve"/);
  assert.doesNotMatch(view(status, { target: { ...target, pane: "pane-1" } }), /A{43}|data-share="invite"/);
  const paired = view({ ...status, paired: { fingerprint: "viewer", operate: true }, connected: true });
  assert.doesNotMatch(paired, /A{43}|data-share="invite"/);
  assert.match(paired, /data-share="revoke"/);
  assert.ok(paired.includes(enMessages["remote.operate"]));
  assert.ok(paired.includes(enMessages["status.connected"]));
  assert.ok(paired.includes(enMessages["remote.noFiles"]));
  assert.match(view({ ...ready, paired: { fingerprint: "viewer", operate: true, files: true } }), /~\/MingUploads\//);
});

test("server and owner-supplied strings are HTML escaped", () => {
  const input = '\"><img src=x onerror=alert(1)>';
  for (const html of [view({ state: "off" }, { hub: input }), view({ ...pending, hostFingerprint: input }), view({ ...target, state: "error", message: input })]) {
    assert.doesNotMatch(html, /<img/);
    assert.match(html, /&lt;img/);
  }
});
