import assert from "node:assert/strict";
import { createServer } from "vite";
import { mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { createBrowserDriver, uniqueBrowserSession } from "../browser-driver.mjs";
import { createSettingsUiPreview } from "../settings-ui/preview-server.mjs";

export async function runAsrProviderScenario() {
  let ready = false, attempts = 0;
  let recordingServer;
  const calls = [];
  let active, upload;
  const tinyStatus = () => ({
    ready: Boolean(active), active,
    source: `https://raw.githubusercontent.com/dkaraush/tinyasr/${"a".repeat(40)}/models/`,
    models: [
      { id: "zh", compressedBytes: 3, bytes: 4, languages: ["zh-Hans", "zh-Hant"] },
      { id: "ja", compressedBytes: 5, bytes: 6, languages: ["ja"] },
    ],
  });
  const server = await createSettingsUiPreview(0, { uploadTinyAsr(request, data) {
    upload = { type: request.headers["content-type"], data };
    active = { modelId: "ja", language: "ja" };
    return tinyStatus();
  }, invokePlugin: async body => {
    calls.push(body);
    if (body.pluginId === "tinyasr") {
      if (body.operation === "download") active = { modelId: body.metadata.modelId, language: "zh-Hans" };
      if (body.operation === "language") active = { modelId: body.metadata.modelId, language: body.metadata.language };
      if (body.operation === "remove") active = undefined;
      return { payload: Buffer.from(JSON.stringify(tinyStatus())).toString("base64"), contentType: "application/json" };
    }
    assert.equal(body.pluginId, "wechat-asr");
    assert.equal(body.sessionId ?? "", "");
    if (body.operation === "download") {
      attempts++;
      if (attempts === 1) throw Error("fixture download failure");
      await new Promise(resolve => setTimeout(resolve, 500));
      ready = true;
    }
    if (body.operation === "remove") ready = false;
    return { payload: Buffer.from(JSON.stringify({ ready })).toString("base64"), contentType: "application/json" };
  } });
  const browser = createBrowserDriver({ session: uniqueBrowserSession("asr-providers"), headed: false, launchArgs: "--use-fake-device-for-media-stream,--use-fake-ui-for-media-stream,--autoplay-policy=no-user-gesture-required" });
  const evaluate = source => browser.evaluate(source);
  const click = async selector => {
    if (selector.startsWith("[data-settings-tab=")) {
      if (await evaluate('matchMedia("(max-width: 760px)").matches && !document.querySelector(".settings-navigation").open')) await browser.command(["click", ".settings-navigation-trigger"]);
    }
    return browser.command(["click", selector]);
  };
  const wait = source => browser.waitFor(source);
  const artifacts = fileURLToPath(new URL("../artifacts/asr-providers/", import.meta.url));
  await mkdir(artifacts, { recursive: true });
  try {
    await browser.open(`http://127.0.0.1:${server.httpServer.address().port}`);
    await browser.command(["set", "viewport", "1280", "900"]);
    await wait('document.querySelector("#settingsButton")');
    // Provider availability must load without first visiting settings or the plugin sidebar.
    await wait('document.querySelector("[data-plugin-settings=wechat-asr]")');
    assert.equal(await evaluate('document.querySelector("#settingsPage").hidden'), true);
    await click("#settingsButton"); await click("#openSettingsItem");
    await wait('!document.querySelector("#settingsPage").hidden');
    await click("[data-settings-tab=plugins]");
    await wait('document.querySelector("[data-plugin-settings=wechat-asr]")');
    await click("[data-plugin-settings=wechat-asr] summary");
    assert.equal(await evaluate('document.querySelector("[data-wechat-asr-action=download]").disabled'), true);
    await click("[data-plugin-toggle=wechat-asr]");
    await wait('!document.querySelector("[data-wechat-asr-action=download]").disabled');
    assert.equal(await evaluate('document.querySelectorAll("[data-plugin-settings=wechat-asr] input:not([type=checkbox]),[data-plugin-settings=wechat-asr] textarea").length'), 0);
    await browser.screenshot(artifacts + "missing-desktop.png");
    await click("[data-wechat-asr-action=download]");
    await wait('document.querySelector("[data-plugin-settings=wechat-asr] [role=alert]")');
    assert.equal(await evaluate('document.querySelector("[data-wechat-asr-action=download]").textContent.includes("Retry")'), true);
    await click("[data-wechat-asr-action=download]");
    await wait('document.querySelector("[data-wechat-asr-action=confirm-remove]")');
    await browser.screenshot(artifacts + "ready-desktop.png");
    await click("[data-wechat-asr-action=confirm-remove]");
    assert.equal(calls.filter(call => call.operation === "remove").length, 0);
    await click("[data-wechat-asr-action=cancel-remove]");
    assert.equal(ready, true);
    await click("[data-plugin-toggle=ai-chat]");
    await wait('!document.querySelector("[data-plugin-toggle=ai-chat]").checked');
    await click("[data-settings-tab=voice]");
    assert.equal(await evaluate('document.querySelector("[data-ai-voice-new=true]").disabled'), false);
    assert.equal(await evaluate('document.querySelector("[data-ai-settings-tab=voice]")'), null);
    await click("[data-ai-voice-new=true]");
    await wait('document.querySelector("[data-ai-dialog-field=voiceProvider]")');
    await browser.command(["select", "[data-ai-dialog-field=voiceProvider]", "plugin:wechat-asr"]);
    assert.equal(await evaluate('[...document.querySelectorAll("[data-voice-api-field]")].every(field=>!field.checkVisibility())'), true);
    assert.equal(await evaluate('document.querySelector("[data-ai-dialog-field=voiceFormat]").value'), "wav");
    await browser.screenshot(artifacts + "provider-desktop.png");
    await click("[data-ai-config-save]");
    await wait('!document.querySelector("[data-ai-config-modal]")');
    await click("[data-ai-config-open=voice][data-ai-voice-profile-id]");
    await wait('document.querySelector("[data-ai-dialog-field=voiceProvider]")?.value==="plugin:wechat-asr"');
    await browser.press("Escape");
    await click("[data-ai-voice-enabled]");
    await wait('document.querySelector("[data-ai-voice-enabled]").checked');
    await browser.command(["set", "viewport", "390", "844"]);
    await browser.screenshot(artifacts + "settings-mobile.png");
    assert.equal(await evaluate('document.documentElement.scrollWidth <= innerWidth'), true);
    await click("[data-settings-tab=plugins]");
    await click("[data-wechat-asr-action=confirm-remove]");
    await click("[data-wechat-asr-action=remove]");
    await wait('document.querySelector("[data-wechat-asr-action=download]")');
    assert.equal(ready, false);
    assert.equal(calls.filter(call => call.operation === "download").length, 2);
    assert.equal(calls.filter(call => call.operation === "remove").length, 1);
    await click("[data-plugin-settings=tinyasr] summary");
    assert.equal(await evaluate('document.querySelector("[data-tinyasr-action=status]").disabled'), true);
    await click("[data-plugin-toggle=tinyasr]");
    await wait('document.querySelector("[data-tinyasr-pack]")?.disabled===false');
    assert.deepEqual(calls.filter(c => c.pluginId === "tinyasr").map(c => c.operation), ["status"]);
    await browser.command(["select", "[data-tinyasr-pack]", "ja"]);
    assert.equal(await evaluate('document.querySelector(".tinyasr-settings a").href.endsWith("/ja.tzf.gz")'), true);
    await browser.command(["select", "[data-tinyasr-pack]", "zh"]);
    await click("[data-tinyasr-action=download]");
    await wait('document.querySelector("[data-tinyasr-language]")?.value==="zh-Hans"');
    await browser.command(["select", "[data-tinyasr-language]", "zh-Hant"]);
    await wait('document.querySelector("[data-tinyasr-language]")?.disabled===false');
    assert.deepEqual(active, { modelId: "zh", language: "zh-Hant" });
    await evaluate('document.querySelector("[data-plugin-settings=tinyasr]").scrollIntoView({block:"start"})');
    await browser.screenshot(artifacts + "tinyasr-mobile.png");
    assert.equal(await evaluate('Array.from(document.querySelectorAll(".settings-panels, .tinyasr-settings")).every(el=>el.scrollWidth<=el.clientWidth)'), true);
    const sendFile = size => evaluate(`(() => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(${size})], "model.tzf.gz"));
      const input = document.querySelector("[data-tinyasr-file]");
      input.files = transfer.files;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
    await sendFile(2);
    await wait('document.querySelector(".tinyasr-settings [role=alert]")');
    assert.equal(upload, undefined);
    await sendFile(5);
    await wait('document.querySelector("[data-tinyasr-pack]")?.value==="ja"');
    assert.deepEqual(upload, { type: "application/octet-stream", data: Buffer.alloc(5) });
    await click("[data-tinyasr-action=confirm-remove]");
    assert.equal(active.modelId, "ja");
    await click("[data-tinyasr-action=remove]");
    await wait('!document.querySelector("[data-tinyasr-action=confirm-remove]") && !document.querySelector("[data-tinyasr-pack]").disabled');
    assert.equal(active, undefined);
    assert.deepEqual(calls.filter(c => c.pluginId === "tinyasr").map(c => c.operation), ["status", "download", "language", "remove"]);
    recordingServer = await createServer({ configFile: false, cacheDir: "node_modules/.vite-asr-fixture", root: fileURLToPath(new URL("../../", import.meta.url)), server: { host: "127.0.0.1", port: 0 }, logLevel: "error" });
    await recordingServer.listen();
    await browser.navigate(`http://127.0.0.1:${recordingServer.httpServer.address().port}/tests-auto/asr-providers/fixture.html`);
    await browser.command(["set", "viewport", "1280", "900"]);
    await wait('window.qa?.ready');
    const voice = "[data-terminal-input-action=voice]";
    const primary = ".terminal-input-action-button";
    assert.equal(await evaluate('document.querySelector("[data-terminal-desktop-voice]")'), null);
    assert.equal(await evaluate(`(() => {
      qa.primary = document.querySelector(".topbar-actions .terminal-input-action-button");
      const icons = Array.from(document.querySelectorAll("svg[data-lucide]"));
      const observer = new MutationObserver(() => {});
      observer.observe(qa.primary.parentElement, { attributes: true, childList: true, subtree: true });
      for (const key of "abcdefghijklmnopqrst") document.dispatchEvent(new KeyboardEvent("keydown", {key}));
      const changes = observer.takeRecords();
      observer.disconnect();
      return changes.length === 0 && icons.length > 0 && icons.every(icon => icon.isConnected);
    })()`), true, "ordinary keys must leave the input toolbar and existing icons untouched");
    await browser.command(["focus", primary]); await browser.press("Enter");
    assert.equal(await evaluate('document.activeElement.matches("[data-terminal-input-action=voice]")'), true);
    await browser.press("Escape");
    assert.equal(await evaluate('document.activeElement === qa.primary'), true);
    await browser.press("Enter"); await browser.press("Enter");
    await wait('document.querySelector(".terminal-input-actions-surface").dataset.state==="recording" && window.qa.streams.length===1');
    assert.equal(await evaluate('document.querySelector(".terminal-input-action-menu").hidden'), true);
    assert.equal(await evaluate('document.activeElement.classList.contains("terminal-input-action-button")'), true);
    assert.equal(await evaluate('!!qa.primary.querySelector("svg.lucide-square")'), true);
    await browser.screenshot(artifacts + "recording-desktop.png");
    await evaluate('window.qa.switchProfile()');
    await browser.command(["focus", primary]); await browser.press("Enter");
    await wait('window.qa.uploads.length===1 && window.qa.stopped()');
    assert.deepEqual(await evaluate('window.qa.uploads.map(({profileId,provider,pluginId,mime})=>({profileId,provider,pluginId,mime}))'), [{ profileId: "local", provider: "plugin", pluginId: "wechat-asr", mime: "audio/wav" }]);
    assert.deepEqual(await evaluate('window.qa.sent'), ["echo hello"]);
    await evaluate('window.qa.resetProfile()');
    await click(primary); await click(voice); await wait('window.qa.streams.length===2');
    await evaluate('window.qa.disable()');
    await wait('window.qa.stopped()');
    assert.equal(await evaluate('window.qa.uploads.length'), 1);
    await click(primary);
    assert.equal(await evaluate('document.querySelector("[data-terminal-input-action=voice]").disabled'), true);
    await evaluate('window.qa.enable()');
    await click(voice); await wait('window.qa.streams.length===3');
    await browser.press("Escape"); await wait('window.qa.stopped()');
    assert.equal(await evaluate('window.qa.uploads.length'), 1);
    await evaluate('window.qa.mobile(true)');
    await browser.command(["set", "viewport", "390", "844"]);
    assert.equal(await evaluate('document.querySelector("[data-terminal-desktop-voice]")'), null);
    assert.equal(await evaluate('document.querySelector(".mobile-keyboard-toolbar .terminal-input-action-button") === qa.primary'), true);
    assert.equal(await evaluate('!!qa.primary.querySelector("svg.lucide-paperclip")'), true);
    await click(".terminal-input-action-button");
    await wait('!document.querySelector(".terminal-input-action-menu").hidden');
    assert.equal(await evaluate('document.querySelector("[data-terminal-input-action=voice]").disabled'), false);
    await browser.screenshot(artifacts + "voice-mobile.png");
    const point = await evaluate('(()=>{const r=document.querySelector("[data-terminal-input-action=voice]").getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()');
    await evaluate(`document.querySelector("[data-terminal-input-action=voice]").addEventListener("pointerdown",()=>setTimeout(()=>{qa.whileHolding={uploads:qa.uploads.length,state:document.querySelector(".terminal-input-actions-surface").dataset.state}},400),{once:true})`);
    await browser.dispatchTouch([
      { type: "touchStart", delayMs: 900, touchPoints: [{ ...point, id: 1 }] },
      { type: "touchEnd", touchPoints: [] },
    ]);
    assert.deepEqual(await evaluate('qa.whileHolding'), { uploads: 1, state: "recording" }, "holding the voice menu must not submit before release");
    await wait('window.qa.uploads.length===2 && window.qa.stopped()');
    assert.ok(await evaluate('qa.uploads[1].audioSize>44'), "mobile recording must contain PCM samples");
    assert.deepEqual(await evaluate('window.qa.sent'), ["echo hello", "echo hello"]);
    const primaryPoint = await evaluate('(()=>{const r=document.querySelector(".terminal-input-action-button").getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()');
    await browser.dispatchTouch([
      { type: "touchStart", delayMs: 1200, touchPoints: [{ ...primaryPoint, id: 2 }] },
      { type: "touchEnd", touchPoints: [] },
    ]);
    await wait('qa.uploads.length===3 && qa.stopped()');
    assert.ok(await evaluate('qa.uploads[2].audioSize>44'), "holding the primary button must capture PCM samples");
    await browser.dispatchTouch([
      { type: "touchStart", delayMs: 1000, touchPoints: [{ ...primaryPoint, id: 3 }] },
      { type: "touchCancel", touchPoints: [] },
    ]);
    await wait('qa.stopped()');
    assert.equal(await evaluate('qa.uploads.length'), 3, "cancelled touch must not submit audio");
    await browser.command(["set", "viewport", "1280", "900"]);
    await evaluate('qa.mobile(false);qa.failUpload=true;document.querySelector("#emptyState").hidden=true');
    await click(primary); await click(voice);
    await wait('document.querySelector(".terminal-input-actions-surface").dataset.state==="recording"');
    await click(primary);
    await wait('qa.statuses.some(status=>status.text.includes("ASR provider is busy"))');
    assert.equal(await evaluate('document.querySelector(".terminal-input-recording-pill").checkVisibility()'), true, "ASR errors must remain visible with an active terminal");
    assert.equal(await evaluate('document.querySelector(".terminal-input-recording-label").textContent.includes("ASR provider is busy")'), true);
    await browser.screenshot(artifacts + "recognition-error-desktop.png");
    await click("[data-terminal-voice-dismiss]");
    assert.equal(await evaluate('document.querySelector(".terminal-input-recording-pill").hidden'), true);
    await evaluate('qa.failUpload=false;qa.emptyResult=true');
    await click(primary); await click(voice);
    await wait('document.querySelector(".terminal-input-actions-surface").dataset.state==="recording"');
    await click(primary);
    await wait('document.querySelector(".terminal-input-recording-label").textContent.includes("No speech text returned")');
    assert.equal(await evaluate('document.querySelector(".terminal-input-recording-pill").checkVisibility()'), true);
    await click("[data-terminal-voice-dismiss]");
    await evaluate('qa.denyMic=true');
    await click(primary); await click(voice);
    await wait('document.querySelector(".terminal-input-recording-label").textContent.includes("Microphone permission denied")');
    assert.equal(await evaluate('document.querySelector(".terminal-input-recording-pill").checkVisibility()'), true);
    assert.equal(await evaluate('qa.stopped()'), true);
    await evaluate('qa.mobile(true)');
    await browser.command(["set", "viewport", "390", "844"]);
    assert.equal(await evaluate('document.documentElement.scrollWidth<=innerWidth'), true);
    await browser.screenshot(artifacts + "recognition-error-mobile.png");
    return { status: "passed", scenario: "asr-providers", downloads: attempts, artifacts };
  } catch (error) {
    console.error(JSON.stringify({ calls, ready, attempts, ui: await evaluate('document.querySelector("[data-plugin-settings=wechat-asr]")?.textContent') }));
    await browser.screenshot(artifacts + "failure.png");
    throw error;
  } finally { await browser.close(); await server.close(); await recordingServer?.close(); }
}
