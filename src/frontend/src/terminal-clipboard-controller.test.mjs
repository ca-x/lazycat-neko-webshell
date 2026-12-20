import assert from "node:assert/strict";
import test from "node:test";

import {
  canUseActivePaneForShortcut,
  createTerminalClipboardController,
  terminalPasteUsesBrowserEvent,
  terminalClipboardShortcut,
} from "./terminal-clipboard-controller.ts";

function keyEvent(overrides = {}) {
  return {
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    key: "",
    code: "",
    ...overrides,
  };
}

test("keeps macOS Meta shortcuts native while supporting Ctrl+Shift terminal shortcuts", () => {
  assert.equal(
    terminalClipboardShortcut(keyEvent({ metaKey: true, key: "c", code: "KeyC" }), true),
    undefined,
  );
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, shiftKey: true, key: "c", code: "KeyC" }), true),
    "copy",
  );
});

test("supports non-Apple Super copy and paste shortcuts", () => {
  assert.equal(
    terminalClipboardShortcut(keyEvent({ metaKey: true, key: "c", code: "KeyC" }), false),
    "copy",
  );
  assert.equal(
    terminalClipboardShortcut(keyEvent({ metaKey: true, key: "v", code: "KeyV" }), false),
    "paste",
  );
});

test("supports Ctrl+Shift shortcuts on every platform", () => {
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, shiftKey: true, key: "C" }), false),
    "copy",
  );
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, shiftKey: true, code: "KeyV" }), true),
    "paste",
  );
});

test("lets Ctrl+Shift+V use the browser paste event instead of permission-gated reads", () => {
  assert.equal(
    terminalPasteUsesBrowserEvent(keyEvent({ ctrlKey: true, shiftKey: true, key: "v", code: "KeyV" })),
    true,
  );
  assert.equal(
    terminalPasteUsesBrowserEvent(keyEvent({ metaKey: true, key: "v", code: "KeyV" })),
    false,
  );
});

test("ignores repeated, Alt-modified, and plain Ctrl shortcuts", () => {
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, shiftKey: true, repeat: true, key: "c" }), false),
    undefined,
  );
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, shiftKey: true, altKey: true, key: "v" }), false),
    undefined,
  );
  assert.equal(
    terminalClipboardShortcut(keyEvent({ ctrlKey: true, key: "c" }), false),
    undefined,
  );
});

test("does not route global clipboard shortcuts from editable targets or overlays", () => {
  assert.equal(canUseActivePaneForShortcut({
    targetIsEditable: true,
    settingsOpen: false,
    hasActiveTab: true,
  }), false);
  assert.equal(canUseActivePaneForShortcut({
    targetIsEditable: false,
    settingsOpen: true,
    hasActiveTab: true,
  }), false);
  assert.equal(canUseActivePaneForShortcut({
    targetIsEditable: false,
    settingsOpen: false,
    hasActiveTab: false,
  }), false);
  assert.equal(canUseActivePaneForShortcut({
    targetIsEditable: false,
    settingsOpen: false,
    hasActiveTab: true,
  }), true);
});

test("reports a keyboard recovery path when menu paste cannot read the clipboard", async () => {
  const statuses = [];
  const pane = {
    sessionBackend: "webshell",
    term: { restty: { pasteFromClipboard: async () => false } },
  };
  const controller = createTerminalClipboardController({
    settings: () => ({ useResttyClipboard: true }),
    activePane: () => pane,
    paneForEventTarget: () => pane,
    settingsOpen: () => false,
    hasActiveTab: () => true,
    canWrite: () => true,
    pasteIntoHerdrPane: async () => false,
    pasteTextIntoHerdrPane: async () => false,
    pasteClipboardImageIntoHerdrPane: async () => false,
    connectPanePty: () => undefined,
    focusPaneCanvas: () => undefined,
    scheduleReconnect: () => undefined,
    setGlobalStatus: (message, tone) => statuses.push({ message, tone }),
    tr: (key) => key,
    errorMessage: (error) => String(error),
    fallbackCopyText: () => undefined,
    imageUploadProgress: {
      start: () => undefined,
      set: () => undefined,
      finish: () => undefined,
      fail: () => undefined,
    },
    clipboardImageFile: () => undefined,
    readClipboardImagePayload: async () => undefined,
    readClipboardText: async () => "",
    imageFilePayload: async () => { throw new Error("unused"); },
    clipboardImagePayloadIsValid: () => true,
    imageFilePayloadErrorCode: () => undefined,
    maxClipboardImageBytes: 1024,
  });

  assert.equal(await controller.pasteIntoPane(pane, true), false);
  assert.deepEqual(statuses, [{ message: "status.pastePermissionHint", tone: "error" }]);
});

function imageFixture(backend) {
  const sent = [];
  const payload = { extension: "png", data: new ArrayBuffer(128 * 1024) };
  const socket = { readyState: WebSocket.OPEN, send: data => sent.push(data) };
  const pane = { sessionBackend: backend, selector: "box@owner", sessionId: "s", socket, term: { restty: {} } };
  const upload = Promise.withResolvers();
  const path = "/tmp/lazycat-webshell-clipboard-images/paste-0123456789abcdef0123456789abcdef.png";
  let writable = true;
  const controller = createTerminalClipboardController({
    canWrite: () => writable,
    activePane: () => pane,
    imageFilePayload: async () => payload,
    readClipboardImagePayload: async () => payload,
    clipboardImagePayloadIsValid: () => true,
    stageClipboardImage: (selector, image) => {
      assert.equal(selector, pane.selector);
      assert.equal(image, payload);
      return upload.promise;
    },
    useImageStaging: () => true,
    imageTarget: () => pane.block,
    sendImagePath: (_, text) => { sent.push(text); return true; },
    imageUploadProgress: { start() {}, set() {}, finish() {}, fail() {} },
    setGlobalStatus() {}, tr: key => key, errorMessage: String, focusPaneCanvas() {},
  });
  return { pane, sent, upload, path, controller, revoke: () => { writable = false; } };
}

for (const backend of ["hc", "rex", "webshell", "zellij"]) {
  test(backend + " stages clipboard bytes outside terminal input and sends only the path", async () => {
    const { pane, sent, upload, path, controller } = imageFixture(backend);
    pane.block = "b1";
    const paste = controller.pasteImageFileIntoPane(pane, {}, false);
    await Promise.resolve();
    assert.deepEqual(sent, []);
    upload.resolve(path);
    assert.equal(await paste, true);
    assert.deepEqual(sent, [path]);
  });
}

test("image paste discards stale or unauthorized completions", async () => {
  for (const change of [f => f.revoke(), f => { f.pane.socket = {...f.pane.socket}; },
    f => { f.pane.block = "b2"; }, f => { f.pane.replaying = true; }, f => { f.pane.closing = true; }]) {
    const f = imageFixture("rex");
    f.pane.block = "b1";
    const paste = f.controller.pasteIntoPane(f.pane, false);
    await Promise.resolve();
    change(f);
    f.upload.resolve(f.path);
    assert.equal(await paste, false);
    assert.deepEqual(f.sent, []);
  }
});
