import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { createServer } from 'vite';
import { resttyViewportPlugin } from '../../scripts/restty-viewport.mjs';
import { startAgentBridge } from '../workspace-sync/agent-bridge.mjs';
import { createBrowserDriver, uniqueBrowserSession } from '../browser-driver.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const exec = promisify(execFile);
const state = driver => driver.evaluate('fixture.state');
const send = (driver, text) => driver.evaluate(`fixture.send(${JSON.stringify(text)})`);
async function choose(driver, selector) {
  await driver.command(['click', '.viewport-size']);
  await driver.command(['click', `.viewport-panel > ${selector}`]);
}
async function take(driver, confirm = true) {
  await driver.evaluate(`window.confirm = () => ${confirm}; true`);
  await choose(driver, '.viewport-take');
}
async function sizeCheck(driver, cols, rows) {
  const tag = randomUUID().slice(0, 8);
  await send(driver, `sh -c 'echo ${tag}:"$(stty size)"'\r`);
  await driver.waitFor(`fixture.output.includes('${tag}:${rows} ${cols}')`, { timeoutMs: 5000 });
}

export async function runTerminalViewportScenario() {
  const artifacts = join(root, 'tests-auto/artifacts', `viewport-${Date.now()}`);
  await mkdir(artifacts, { recursive: true });
  const dir = await mkdtemp(join(tmpdir(), 'neko-viewport-'));
  const binary = process.env.NEKO_BROWSER_AGENT_BINARY || join(root, 'target/debug/lazycat-neko-webshell-agent');
  const selector = `viewport-${randomUUID()}@local`;
  const drivers = ['pc', 'phone'].map(name => createBrowserDriver({
    session: uniqueBrowserSession(name), launchArgs: '--use-gl=angle,--use-angle=swiftshader,--enable-unsafe-swiftshader',
  }));
  const [pc, phone] = drivers;
  let bridge, server, provider, failed;
  try {
    await exec('npm', ['run', 'proto:ts'], { cwd: root });
    if (!process.env.NEKO_BROWSER_AGENT_BINARY) await exec('cargo', ['build', '--locked', '--bin', 'lazycat-neko-webshell-agent'], { cwd: root, timeout: 300000 });
    bridge = await startAgentBridge({ root, directory: artifacts, runtimeDirectory: dir, selector, binary, home: dir });
    provider = exec('cargo', ['test', '--locked', '--bin', 'lazycat-neko-webshell', 'terminal::viewport_browser::provider', '--', '--ignored', '--exact', '--nocapture'], {
      cwd: root, timeout: 420000, env: { ...process.env, NEKO_VIEWPORT_TEST_DIR: dir,
        NEKO_VIEWPORT_TEST_AGENT: binary, NEKO_VIEWPORT_TEST_SELECTOR: selector },
    }).then(async ({ stdout, stderr }) => {
      await writeFile(join(artifacts, 'provider.log'), stderr + stdout);
      assert.match(stdout, /1 passed/, 'viewport test provider did not run');
    }).catch(e => { failed = e; });
    let url;
    for (let i = 0; i < 3000 && !url; i++) {
      if (failed) throw failed;
      url = await readFile(join(dir, 'url'), 'utf8').catch(() => '');
      if (!url) await sleep(100);
    }
    assert.ok(url, 'test provider startup');
    server = await createServer({ configFile: false, root: here, publicDir: join(root, 'src/frontend/public'), resolve: { alias: { '/project': root } },
      plugins: [resttyViewportPlugin()], optimizeDeps: { exclude: ['restty'] }, logLevel: 'error',
      server: { host: '127.0.0.1', port: 0, fs: { allow: [root] } } });
    await server.listen();
    const origin = `http://127.0.0.1:${server.httpServer.address().port}`;
    const desktop = `${origin}/?cols=160&rows=45#${url}`;
    const mobile = `${origin}/?cols=46&rows=32#${url}`;
    await pc.open(desktop);
    await pc.waitFor('window.fixture?.ready');
    await sizeCheck(pc, 160, 45);
    await phone.open(mobile);
    await phone.waitFor('window.fixture?.ready');
    assert.deepEqual(await phone.evaluate('fixture.inputs'), [], 'replay must not answer probes');
    assert.equal((await state(phone)).pinned, true);
    assert.deepEqual((await state(phone)).backing, (await state(pc)).backing);
    await phone.evaluate(`fixture.size(46, 16); fixture.raw('resize:46,16'); true`);
    await phone.waitFor('fixture.state.local[1] === 16');
    await sizeCheck(phone, 160, 45);
    await phone.evaluate('fixture.size(90, 18); fixture.font(16); true');
    await phone.waitFor('fixture.state.local[0] > 46');
    await sizeCheck(pc, 160, 45);
    assert.ok((await state(phone)).grids.every(([cols, rows]) => cols === 160 && rows === 45));
    await pc.evaluate('fixture.size(135, 42); true');
    await phone.waitFor('fixture.state.grid[0] === 135 && fixture.state.grid[1] === 42');
    await sizeCheck(phone, 135, 42);
    await pc.evaluate('fixture.size(160, 45); true');
    await phone.waitFor('fixture.state.grid[0] === 160');
    await phone.navigate(mobile.replace('?cols=', '?reconnect&cols='));
    await phone.waitFor('window.fixture?.ready');
    await send(pc, `sh -c 'printf "\\033[?1049h\\033[36;145HNEKO"; read answer; printf "\\033[?1049l"'\r`);
    await phone.waitFor('fixture.state.canvas[0] < -500 && fixture.state.canvas[1] < 0', { timeoutMs: 5000 });
    const follow = await state(phone);
    assert.ok(follow.ime[0] < follow.box[0] && follow.ime[1] < follow.box[1]);
    assert.ok(follow.ime[0] > 0 && follow.ime[1] > 0);
    await phone.screenshot(join(artifacts, 'follow.png'));
    await phone.command(['click', '.viewport-size']);
    await phone.screenshot(join(artifacts, 'panel.png'));
    await phone.command(['click', '.viewport-panel > button:nth-of-type(1)']); // Fit
    await phone.waitFor('fixture.state.canvas[2] <= fixture.state.box[0] + 1');
    await phone.screenshot(join(artifacts, 'fit.png'));
    await choose(phone, 'button:nth-of-type(3)'); // Pan from fit, using real touch events
    await phone.dispatchTouch([
      { type: 'touchStart', touchPoints: [{ x: 225, y: 215 }] },
      { type: 'touchMove', touchPoints: [{ x: 105, y: 115 }] },
      { type: 'touchEnd', touchPoints: [] },
    ]);
    await phone.waitFor('fixture.state.canvas[0] < -90 && fixture.state.canvas[1] < -70');
    await choose(phone, 'button:nth-of-type(2)'); // Resume following
    await phone.waitFor('fixture.state.canvas[0] < -500 && document.querySelector(".viewport-pan").hidden');
    await send(phone, '\r');
    await take(phone, false);
    await sizeCheck(phone, 160, 45);
    await send(pc, `sh -c 'seq 1 110'\r`);
    await phone.waitFor('fixture.scroll.spacer > 0');
    for (const mode of ['fit', 'follow']) {
      await choose(phone, mode === 'fit' ? 'button:nth-of-type(1)' : 'button:nth-of-type(2)');
      const scroll = await phone.evaluate('fixture.scroll');
      assert.equal(scroll.range, scroll.spacer, `zoom must not change scrollback range in ${mode} mode`);
    }
    assert.ok((await state(phone)).grids.every(([cols, rows]) => cols === 160 && rows === 45));
    await take(phone);
    await pc.waitFor('fixture.state.pinned && fixture.state.grid[0] === 46');
    await pc.evaluate('fixture.size(120, 40); true');
    await sizeCheck(pc, 46, 32);
    await take(pc);
    await phone.waitFor('fixture.state.pinned && fixture.state.grid[0] === 120');
    await sizeCheck(phone, 120, 40);
    for (const driver of drivers) assert.deepEqual((await state(driver)).errors, []);

    // Reconnect in single-controller mode. A viewer cannot take the layout,
    // and gaining input authority alone must not cause a SIGWINCH.
    await pc.navigate(desktop.replace('?cols=160&rows=45', '?single&cols=120&rows=40'));
    await pc.waitFor('window.fixture?.ready && fixture.writable');
    await phone.navigate(mobile.replace('?cols=', '?single&cols='));
    await phone.waitFor('window.fixture?.ready && !fixture.writable && document.querySelector(".viewport-take").disabled');
    assert.deepEqual(await phone.evaluate('fixture.inputs'), [], 'observers must not answer probes');
    await phone.evaluate(`fixture.raw(JSON.stringify({type: 'resize', cols: 46, rows: 32, take_size: true})); true`);
    await phone.waitFor('fixture.errors.length > 0');
    assert.deepEqual((await state(phone)).errors, ['terminal control is held by another client']);
    await phone.evaluate(`fixture.raw(JSON.stringify({type: 'take-control'})); true`);
    await phone.waitFor('fixture.writable && !document.querySelector(".viewport-take").disabled');
    await pc.waitFor('!fixture.writable');
    await sizeCheck(phone, 120, 40);
    await take(phone);
    await pc.waitFor('fixture.state.grid[0] === 46 && fixture.state.grid[1] === 32');
    await sizeCheck(phone, 46, 32);
    assert.deepEqual((await state(pc)).errors, []);
    assert.equal((await state(phone)).errors.length, 1);
    return { status: 'passed', scenario: 'terminal-viewport', artifacts };
  } catch (error) {
    for (const driver of drivers) {
      const details = await driver.evaluate('window.fixture?.state').catch(() => null);
      console.error(driver.session, details);
      await driver.screenshot(join(artifacts, `${driver.session}.png`)).catch(() => {});
      console.error(await driver.command(['errors']).catch(() => ''));
    }
    throw error;
  } finally {
    for (const driver of drivers) await driver.close().catch(() => {});
    await writeFile(join(dir, 'stop'), '');
    await server?.close();
    await bridge?.close();
    await provider;
    await rm(dir, { recursive: true, force: true });
    if (failed) throw failed;
  }
}
