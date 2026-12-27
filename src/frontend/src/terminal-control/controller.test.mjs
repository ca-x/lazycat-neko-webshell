import assert from "node:assert/strict";
import test from "node:test";
import { createTerminalControlController } from "./controller.ts";

test("HC remains writable in single-controller mode without unsupported control requests", async () => {
  const sent = [], statuses = [];
  const pane = { id: "hc-pane", sessionId: "hc-session", sessionBackend: "hc", cols: 80, rows: 24,
    socket: { readyState: 1, send: message => sent.push(message) },
    mount: { classList: { toggle() {} } } };
  const overlayRoot = { hidden: false, innerHTML: "", addEventListener() {} };
  const controller = createTerminalControlController({
    settings: () => ({ terminalSingleControllerMode: true, terminalBlurObservers: true }),
    overlayRoot, activePane: () => pane, panes: () => [pane], tr: key => key,
    onStatus: (...args) => statuses.push(args), onRenderIcons() {}, onTakeControlResize() {},
  });
  assert.deepEqual(await controller.prepareAttach(pane), { cols: 80, rows: 24 });
  assert.equal(controller.canWrite(pane), true);
  assert.equal(await controller.takeControl(pane), false);
  assert.equal(await controller.releaseControl(pane), false);
  controller.render();
  assert.equal(overlayRoot.hidden, true);
  assert.deepEqual(sent, []);
  assert.deepEqual(statuses, []);
  const native = { ...pane, sessionBackend: "webshell" };
  assert.deepEqual(await controller.prepareAttach(native), { cols: 80, rows: 24, controlMode: "single" });
  assert.equal(controller.canWrite(native, { report: false }), false);
});

test("refreshing an unchanged control overlay preserves its controls and never scans the whole page", () => {
  const pane = { id: "native", sessionId: "a", sessionBackend: "webshell", mount: { classList: { toggle() {} } } };
  const overlayRoot = { hidden: true, innerHTML: "", addEventListener() {} };
  const roots = [];
  const controller = createTerminalControlController({
    settings: () => ({ terminalSingleControllerMode: true }),
    overlayRoot, activePane: () => pane, panes: () => [pane], tr: key => key,
    onStatus() {}, onRenderIcons: root => roots.push(root), onTakeControlResize() {},
  });
  controller.render();
  assert.equal(roots.length, 0);
  controller.noteControlState(pane, { controller: false });
  assert.match(overlayRoot.innerHTML, /take-control/);
  overlayRoot.innerHTML = "rendered SVG";
  controller.render();
  assert.equal(overlayRoot.innerHTML, "rendered SVG");
  controller.noteControlState(pane, { controller: true });
  assert.match(overlayRoot.innerHTML, /release-control/);
  controller.forgetPane(pane);
  assert.equal(overlayRoot.hidden, true);
  assert.equal(overlayRoot.innerHTML, "");
  assert.deepEqual(roots, [overlayRoot, overlayRoot]);
});

test("input takeover leaves the shared layout and viewport estimate untouched", () => {
  const pane = { id: "native", sessionId: "a", sessionBackend: "webshell", mount: { classList: { toggle() {} } },
    viewport: { pinned: true }, serverCols: 160, serverRows: 45, localCols: 46, localRows: 32 };
  const controller = createTerminalControlController({
    settings: () => ({ terminalSingleControllerMode: true }),
    overlayRoot: { hidden: true, innerHTML: "", addEventListener() {} },
    activePane: () => pane, panes: () => [pane], tr: key => key,
    onStatus() {}, onRenderIcons() {}, onTakeControlResize: () => assert.fail("implicit resize"),
  });
  controller.noteControlState(pane, { controller: false });
  controller.noteControlState(pane, { controller: true });
  assert.equal(controller.canWrite(pane), true);
  controller.noteServerSize(pane, 46, 32);
  assert.deepEqual([pane.serverCols, pane.serverRows], [160, 45]);
});
