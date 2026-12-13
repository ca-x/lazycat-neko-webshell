import assert from "node:assert/strict";
import test from "node:test";
import { rexInput, selectionKey } from "./model.ts";
import { webshellTerminalSocketUrl } from "../../webshell-backend.ts";
import { restoredSessionBackend, resolveNewSessionBackend } from "../../session-backends.ts";

test("Rex selection is scoped to the full target, session and pane", () => {
  const pane = { selector: "box@alice", sessionId: "s", workspacePaneId: "p" };
  for (const change of [{ selector: "box@bob" }, { sessionId: "s2" }, { workspacePaneId: "p2" }]) {
    assert.notEqual(selectionKey(pane), selectionKey({ ...pane, ...change }));
  }
  assert.equal(restoredSessionBackend("rex"), "rex");
  assert.equal(resolveNewSessionBackend({ backends: [{ id: "rex", available: true }] }, "webshell", "rex"), "rex");
  globalThis.window = { location: new URL("https://example.test/") };
  const url = webshellTerminalSocketUrl({ ...pane, paneId: "p", sessionBackend: "rex", cols: 80, rows: 30,
    restart: true, after: 10, terminalReplyAuthority: "client", controlMode: "single" });
  assert.equal(url.searchParams.get("terminal_reply_authority"), "server");
  assert.equal(url.searchParams.get("after"), "0");
  assert.equal(url.searchParams.get("restart"), "false");
  assert.equal(url.searchParams.get("control_mode"), "single");
});

test("Rex only sends live input for an explicitly selected block", () => {
  const messages = [];
  const socket = { readyState: WebSocket.OPEN, send: text => messages.push(JSON.parse(text)) };
  for (const pane of [{}, { socket, replaying: true }, { socket, closing: true }]) {
    assert.equal(rexInput(pane, "block:1", "lost"), false);
  }
  assert.equal(rexInput({ socket }, "", "lost"), false);
  assert.equal(rexInput({ socket }, "block:2", "中文\r"), true);
  assert.deepEqual(messages, [{ type: "rex-input", block: "block:2", data: "中文\r" }]);
});
