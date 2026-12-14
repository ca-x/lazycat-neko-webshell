import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";
import { createBrowserDriver, uniqueBrowserSession } from "../browser-driver.mjs";

export async function runRexScenario() {
  const server = await createServer({ configFile: false, root: fileURLToPath(new URL("../../", import.meta.url)),
    server: { host: "127.0.0.1", port: 0 }, logLevel: "error" });
  const browser = createBrowserDriver({ session: uniqueBrowserSession("rex"), headed: false });
  try {
    await server.listen();
    await browser.open(`http://127.0.0.1:${server.httpServer.address().port}/tests-auto/rex/fixture.html`);
    await browser.waitFor("window.qa?.sent.length === 1");
    await browser.command(["focus", "#toggle"]);
    await browser.command(["press", "ArrowDown"]);
    await browser.command(["press", "ArrowDown"]);
    assert.equal(await browser.evaluate("document.activeElement.dataset.newTabBackend"), "rex");
    await browser.command(["press", "Escape"]);
    assert.equal(await browser.evaluate("document.activeElement.id"), "toggle");
    await browser.command(["set", "viewport", "320", "640"]);
    assert.equal(await browser.evaluate("document.querySelector('.rex-bar').scrollWidth <= document.querySelector('.rex-bar').clientWidth"), true);
    await browser.command(["select", ".rex-bar select:last-of-type", "b2"]);
    assert.equal(await browser.evaluate("qa.write()"), false);
    assert.equal(await browser.evaluate("qa.switch(); qa.write()"), true);
    assert.equal(await browser.evaluate("qa.sent.at(-1).block"), "b2");
    assert.equal(await browser.evaluate("qa.missing(); qa.write()"), false);
    assert.equal(await browser.evaluate("qa.reconnect(); qa.sent.at(-1).block"), "b2");
    await browser.evaluate("qa.switch()");
    for (const [label, type] of [["splitRight", "rex-split-right"], ["splitDown", "rex-split-down"]]) {
      await browser.command(["click", `button[aria-label="rex.${label}"]`]);
      assert.deepEqual(await browser.evaluate("qa.sent.at(-1)"), { type, session: "s1", block: "b2" });
      assert.equal(await browser.evaluate("qa.write()"), false);
      await browser.evaluate("qa.switch()");
    }
    assert.equal(await browser.evaluate("qa.observe(); qa.write()"), false);
    assert.equal(await browser.evaluate(`document.querySelectorAll('.rex-bar button[aria-label^="rex.split"]:disabled').length`), 2);
    assert.equal(await browser.evaluate("qa.reconnect(); qa.sent.at(-1).block"), "b2");
    return { status: "passed", name: "rex" };
  } finally {
    await browser.close().catch(() => {});
    await server.close();
  }
}
