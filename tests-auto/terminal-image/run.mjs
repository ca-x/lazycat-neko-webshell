import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { createServer } from "vite";
import { createBrowserDriver, uniqueBrowserSession } from "../browser-driver.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
export async function runTerminalImageScenario() {
  const fixture = await readFile(new URL("./fixture.html", import.meta.url), "utf8");
  const server = await createServer({
    configFile: path.join(root, "vite.config.ts"),
    server: { host: "127.0.0.1", port: 0 },
    plugins: [
      {
        name: "terminal-image-fixture",
        configureServer(server) {
          server.middlewares.use(async (req, res, next) => {
            if (req.url?.split("?")[0] !== "/__terminal-image-fixture.html") return next();
            try {
              res.setHeader("Content-Type", "text/html");
              res.end(await server.transformIndexHtml("/__terminal-image-fixture.html", fixture));
            } catch (error) {
              next(error);
            }
          });
        },
      },
    ],
  });
  const browser = createBrowserDriver({
    session: uniqueBrowserSession("neko-image"),
    headed: false,
    launchArgs: "--use-gl=angle,--use-angle=swiftshader,--enable-unsafe-swiftshader",
  });
  const evaluate = (source) => browser.evaluate(source);
  const doubleClick = ({ x, y }) =>
    browser.dispatchMouse(
      [1, 2].flatMap((clickCount) =>
        ["mousePressed", "mouseReleased"].map((type) => ({
          type,
          x,
          y,
          clickCount,
          button: "left",
          buttons: type === "mousePressed" ? 1 : 0,
        })),
      ),
    );
  try {
    await server.listen();
    await browser.open("data:text/html,ready");
    await browser.navigate(
      `http://127.0.0.1:${server.httpServer.address().port}/__terminal-image-fixture.html`,
    );
    await browser.waitFor('window.term?.restty.getActivePane().runtime.lifecycle.state()==="ready"');
    await evaluate("draw()");
    assert.equal(await evaluate('window.rendered.join("").includes(window.imageCommand)'), true);
    assert.equal(await evaluate("window.input"), "");
    await browser.waitFor("Boolean(point())", { timeoutMs: 3000 });
    await doubleClick(await evaluate("point()"));
    await browser.waitFor('Boolean(document.querySelector("dialog[open]"))');
    assert.deepEqual(
      await evaluate(`(() => {
    const c = document.querySelector('dialog canvas');
    return [c.width,c.height,...c.getContext('2d').getImageData(1,1,1,1).data,c.clientWidth>320];
  })()`),
      [320, 160, 18, 52, 86, 255, true],
    );
    await browser.command(["click", "dialog button:nth-of-type(3)"]);
    assert.equal(await evaluate('document.querySelector("dialog canvas").clientWidth'), 320);
    await browser.command(["click", "dialog button:nth-of-type(2)"]);
    assert.equal(await evaluate('document.querySelector("dialog canvas").clientWidth'), 400);
    await evaluate('window.input=""');
    await browser.press("Escape");
    await browser.waitFor('!document.querySelector("dialog")');
    assert.equal(await evaluate("window.input"), "");
    await doubleClick(
      await evaluate(
        `(() => { const r = document.querySelector(".pane-canvas").getBoundingClientRect(); return {x:r.x+18,y:r.y+8}; })()`,
      ),
    );
    await evaluate("term.restty.copySelectionToClipboard()");
    assert.equal(await evaluate("window.copied"), "hello");
    assert.equal(await evaluate('!!document.querySelector("dialog")'), false);
    await browser.press("a");
    await browser.waitFor('window.input.includes("a")');
    return { status: "passed", scenario: "terminal-image" };
  } catch (error) {
    console.log(
      await evaluate(
        "[document.body.innerText.slice(0,500),window.term?.restty.getActivePane().runtime.lifecycle.state(),window.point?.(),window.input,document.activeElement?.outerHTML.slice(0,200)]",
      ),
    );
    throw error;
  } finally {
    await browser.close();
    await server.close();
  }
}
