import assert from 'node:assert/strict';

// Measure before any click helper can scroll a clipped button into view.
const editingKeys = ['left', 'up', 'down', 'right', 'backspace', 'enter'];
export async function checkEditingKeys(browser, touch) {
  const measure = async () => browser.evaluate(`(() => {
    const bar = document.querySelector('.mobile-keyboard-toolbar');
    const keys = ${JSON.stringify(editingKeys)}.map(key => [key, '[data-mobile-shortcut="'+key+'"]']);
    keys.push(['attachment', '.terminal-input-action-button'], ['ime', '.mobile-system-keyboard-toggle'], ['expand', '.mobile-expand-keyboard-toggle']);
    return Object.fromEntries(keys.map(([name, selector]) => {
      const button = bar.querySelector(selector);
      if (!button) return [name, null];
      const {left, top, right, bottom, width, height} = button.getBoundingClientRect();
      const x = left + width / 2, y = top + height / 2;
      const visible = left >= 0 && right <= innerWidth && top >= 0 && bottom <= innerHeight &&
        [left + 4, x, right - 4].every(px => button.contains(document.elementFromPoint(px, y)));
      return [name, {x, y, width, height, visible}];
    }));
  })()`);
  for (const [width, height] of [[320, 568], [360, 640], [375, 812], [430, 932], [667, 375], [768, 1024], [390, 844]]) {
    await browser.command(['set', 'viewport', String(width), String(height)]);
    const keys = await measure();
    for (const [key, rect] of Object.entries(keys)) {
      assert(rect?.visible && rect.width >= 44 && rect.height >= 44, `${width}x${height} ${key} must fit without scrolling: ${JSON.stringify(rect)}`);
    }
    assert.equal(new Set(editingKeys.map(key => keys[key].y)).size, 1, `one editing row at ${width}px`);
  }
  const keys = await measure();
  const press = (name, delay = 35) => {
    const {x, y} = keys[name];
    return [touch('touchStart', {x, y}, 1, delay), touch('touchEnd', {x, y}, 1, 35)];
  };
  const start = await browser.evaluate('qa.bytes.length');
  await browser.dispatchTouch([...press('up'), ...press('down'), ...press('left'), ...press('right'), ...press('backspace'), ...press('enter', 620)]);
  assert.deepEqual(await browser.evaluate(`qa.bytes.slice(${start})`), ['\x1b[A', '\x1b[B', '\x1b[D', '\x1b[C', '\x7f', '\r']);
  assert.equal(await browser.evaluate('document.activeElement.id === "qa-terminal-input"'), false, 'editing does not open the IME');
  const {x, y} = keys.enter;
  await browser.dispatchTouch([touch('touchStart', {x, y}, 1, 20), touch('touchMove', {x: x-32, y}, 1, 40), touch('touchEnd', {x, y})]);
  assert.equal(await browser.evaluate('qa.bytes.length'), start + 6, 'sliding off Return cancels it');
  for (const [key, code] of [['left', '\x1b[D'], ['backspace', '\x7f']]) {
    const before = await browser.evaluate('qa.bytes.length');
    await browser.dispatchTouch(press(key, 620));
    const sent = await browser.evaluate(`qa.bytes.slice(${before})`);
    assert(sent.length >= 2 && sent.every(value => value === code), `${key} holds repeat`);
    await browser.command(['wait', '150']);
    assert.equal(await browser.evaluate('qa.bytes.length'), before + sent.length, `${key} stops on release`);
  }
  await browser.dispatchTouch([...press('ime'), ...press('up')]);
  assert.equal(await browser.evaluate('document.activeElement.id'), 'qa-terminal-input', 'editing retains an open IME');
  assert.equal(await browser.evaluate('qa.bytes.at(-1)'), '\x1b[A');
  await browser.dispatchTouch(press('ime'));
}
