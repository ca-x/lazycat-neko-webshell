import assert from "node:assert/strict";
import test from "node:test";
import { createHeadlessTerminal } from "restty/headless";
import { createTerminalImageStream } from "./terminal-image-stream.ts";

const header = "\x1b_Ga=T,f=24,s=4,v=2,i=42,q=2;";
const image = header + "A".repeat(32) + "\x1b\\";

test("every split of a Kitty command preserves the command and adjacent text", () => {
  for (let split = 1; split < image.length; split++) {
    const frame = createTerminalImageStream();
    assert.equal(frame("before" + image.slice(0, split)), "before");
    assert.equal(frame(image.slice(split) + "after"), image + "after");
  }
});

test("Kitty continuations stream separately even when delivered one character at a time", () => {
  const frame = createTerminalImageStream();
  const first = "\x1b_Ga=T,f=24,s=1025,v=1,m=1;" + "A".repeat(4096) + "\x1b\\";
  const last = "\x1b_Gm=0;AAAA\x1b\\";
  assert.deepEqual([...(first + last)].map(frame).filter(Boolean), [first, last]);
  assert.equal(frame(first + last + image.slice(0, 8)), first + last);
  assert.equal(frame(image.slice(8)), image);
});

test("ordinary text, unrelated controls, cancelled and oversized APCs pass through", () => {
  const frame = createTerminalImageStream();
  for (const text of [
    "AAAA",
    "\x1b[31mred",
    "\x1b]52;c;",
    "\x1b_other",
    image,
    header + "\x18",
    header + "\x1a",
    header + "A".repeat(8192),
  ]) {
    assert.equal(frame(text), text);
  }
  assert.equal(frame("ok\x1b"), "ok");
  assert.equal(frame("[H"), "\x1b[H");
});

test("a synchronized output timeout cannot leak image data into the prompt", async () => {
  const term = await createHeadlessTerminal({ pixelWidth: 800, pixelHeight: 480 });
  const frame = createTerminalImageStream();
  try {
    term.write(frame("\x1b[?2026h" + header + "AAAA"));
    term.write("\x1b[?2026l");
    term.write(frame("A".repeat(28) + "\x1b\\\x1b[?2026l\r\nPrompt"));
    const screen = String.fromCodePoint(...term.snapshot().codepoints).replace(/[\0 ]/g, "");
    assert.equal(screen, "Prompt");
    assert.equal(term.getKittyPlacements().length, 1);
    assert.equal(term.drainOutput(), "");
  } finally {
    term.dispose();
  }
});
