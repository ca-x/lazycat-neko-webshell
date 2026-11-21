import assert from "node:assert/strict";
import test from "node:test";
import { bindTabWheelSwitch } from "./tab-wheel-switch.ts";

test("an overflowing strip lets trackpad and shift-wheel browse without selecting", (t) => {
  globalThis.window = { matchMedia: () => ({ matches: true }) };
  globalThis.Element = class {};
  globalThis.WheelEvent = { DOM_DELTA_LINE: 1, DOM_DELTA_PAGE: 2 };
  t.after(() => {
    delete globalThis.window;
    delete globalThis.Element;
    delete globalThis.WheelEvent;
  });
  const list = Object.assign(new EventTarget(), { clientWidth: 320, scrollWidth: 840 });
  const directions = [];
  bindTabWheelSwitch(list, { tabCount: () => 6, canSwitch: () => true, switchTab: (dir) => directions.push(dir) });
  function wheel(deltaX, deltaY, shiftKey = false) {
    const event = Object.assign(new Event("wheel", { cancelable: true }), { deltaX, deltaY, shiftKey, deltaMode: 0 });
    list.dispatchEvent(event);
    return event.defaultPrevented;
  }
  assert.equal(wheel(120, 2), false);
  assert.equal(wheel(0, 120, true), false);
  assert.deepEqual(directions, []);
  assert.equal(wheel(0, -60), true);
  assert.deepEqual(directions, [-1]);
});
