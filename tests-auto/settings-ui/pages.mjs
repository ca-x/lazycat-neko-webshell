import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { createBrowserDriver, uniqueBrowserSession } from "../browser-driver.mjs";
import { createSettingsUiPreview } from "./preview-server.mjs";

const sections = ["appearance", "terminal", "remote-hosts", "remote-control", "fonts", "themes", "mobile", "voice", "plugins"];

export async function runSettingsPagesScenario() {
  const artifacts = fileURLToPath(new URL("../artifacts/settings-pages/", import.meta.url));
  await mkdir(artifacts, { recursive: true });
  const server = await createSettingsUiPreview(0, {
    lightosEnabled: true,
    configHosts: [{ alias: "build", host: "build.example.test", username: "builder", port: 22,
      source: "fixture", identityFiles: [], certificateFiles: [], proxyJump: "", proxyCommand: "" }],
  });
  const sshRequests = [];
  server.httpServer.on("request", request => {
    if (request.url.startsWith("/api/ssh-")) sshRequests.push(request.url.split("?")[0]);
  });
  const browser = createBrowserDriver({ session: uniqueBrowserSession("settings-pages"), headed: false });
  const click = selector => browser.command(["click", selector]);
  const fill = (selector, value) => browser.command(["fill", selector, value]);
  const evaluate = source => browser.evaluate(source);
  const wait = source => browser.waitFor(source);
  let viewport = "desktop";
  const capture = async name => {
    await evaluate('Promise.all(document.getAnimations().filter(a => a.effect?.getTiming().iterations !== Infinity).map(a => a.finished.catch(() => {})))');
    await browser.screenshot(path.join(artifacts, viewport + "-" + name + ".png"));
  };

  async function infoDialog(menuItem, dialog, close, opener) {
    if (menuItem) {
      await click("#settingsButton");
      await click(menuItem);
    } else {
      await click(opener);
    }
    await wait(`document.querySelector("${dialog}").matches(":modal") && document.activeElement.id === "${close}"`);
    for (const key of ["Tab", "Shift+Tab", "Control+Shift+Comma"]) {
      await browser.press(key);
      assert.equal(await evaluate("document.activeElement.id"), close);
      assert.equal(await evaluate('document.querySelector("#settingsPage").hidden'), true);
    }
    if (close === "aboutClose" && viewport === "phone") {
      assert.ok(await evaluate('document.querySelector(".about-dialog").offsetHeight < innerHeight * 0.8'),
        "the About card should fit its content on a tall phone");
    }
    await capture(close);
    await browser.press("Escape");
    await wait(`document.querySelector("${dialog}").hidden && document.activeElement === document.querySelector("${opener}")`);
  }

  async function checkSection(id) {
    switch (id) {
      case "appearance":
        await browser.command(["select", "#tabLayout", "vertical"]);
        await wait('document.querySelector("#webshell").dataset.tabLayout === "vertical"');
        await browser.command(["select", "#tabLayout", "horizontal"]);
        break;
      case "terminal":
        await click("#terminal-history > summary");
        await wait('document.querySelector("#scrollbackLimit").checkVisibility()');
        await browser.command(["focus", "#scrollbackLimit"]);
        await browser.press("ArrowUp");
        assert.ok(Number(await evaluate('document.querySelector("#scrollbackLimit").value')) > 0);
        break;
      case "remote-hosts":
        await wait('document.querySelector("[data-ssh-config-host-row=build]")');
        assert.deepEqual(sshRequests.sort(), ["/api/ssh-config", "/api/ssh-profiles"]);
        await fill("[data-ssh-search]", "absent-host");
        await wait('!document.querySelector("[data-ssh-config-host-row]")');
        await fill("[data-ssh-search]", "build");
        await wait('document.querySelector("[data-ssh-config-host-row=build]")');
        await click("[data-ssh-profile-action=new-managed]");
        await fill("[data-ssh-profile-field=name]", "Build shell");
        await click("#closeSettings");
        await click("#settingsButton");
        await click("#openSettingsItem");
        await wait('document.querySelector("[data-ssh-profile-field=name]").checkVisibility()');
        assert.deepEqual(sshRequests.sort(), ["/api/ssh-config", "/api/ssh-profiles"], "reopening the same target keeps drafts without refetching");
        assert.equal(await evaluate('document.querySelector("[data-ssh-profile-field=name]").value'), "Build shell");
        break;
      case "remote-control":
        await click("[data-remote-public-relay]");
        await wait('document.querySelector("[name=relay]").value.startsWith("https://")');
        assert.equal(await evaluate('document.querySelector("[data-remote-config] [name=enabled]").checked'), false);
        await click("[data-remote-connection-options] > summary");
        await wait('document.querySelector("[name=registrationKey]").checkVisibility()');
        break;
      case "fonts":
        await click("[data-font-tab=font-upload]");
        await wait('!document.querySelector("#fontUploadPanel").hidden');
        assert.equal(await evaluate('document.querySelector("#fontFamily").checkVisibility()'), true,
          "The font selected for removal must be visible with the remove action");
        assert.equal(await evaluate('document.querySelector("#fontUploadPanel").ariaLabelledByElements[0]?.dataset.fontTab'), "font-upload");
        assert.equal(await evaluate('document.querySelector("#fontStatus").getAttribute("role")'), "status");
        await capture("font-upload");
        await click("[data-font-tab=font-settings]");
        assert.equal(await evaluate('document.querySelector("#fontPreview").checkVisibility()'), true);
        await click("#font-rendering > summary");
        await browser.command(["focus", "#fontHinting"]);
        await browser.press("Space");
        assert.equal(await evaluate("document.activeElement.id"), "fontHinting");
        assert.equal(await evaluate('document.querySelector("#fontHintTarget").disabled === !document.querySelector("#fontHinting").checked'), true);
        break;
      case "themes":
        await click("#theme-editor > summary");
        await fill("#customThemeName", "Local preview");
        await fill("#customThemeSource", "background = #18202a\nforeground = #eeeeee");
        await wait('document.querySelector("#customThemeName").value === "Local preview"');
        break;
      case "mobile": {
        const label = viewport === "desktop" ? "List files" : "Phone listing";
        await click("#mobile-phrases > summary");
        await fill("#mobileQuickPhraseLabel", label);
        await fill("#mobileQuickPhraseText", "ls -la");
        await evaluate('document.querySelector("#mobileQuickPhraseSave").scrollIntoView({block:"center",behavior:"instant"})');
        await click("#mobileQuickPhraseSave");
        await wait(`document.querySelector("#mobileQuickPhraseList").textContent.includes("${label}") && document.querySelector("#mobileQuickPhraseText").value === ""`);
        break;
      }
      case "voice":
        for (const trigger of ["[data-ai-voice-new=true]", "[data-ai-voice-reply-new=true]"]) {
          await click(trigger);
          await wait('document.querySelector("[data-ai-config-modal]")?.contains(document.activeElement)');
          await browser.press("Escape");
          await wait('!document.querySelector("[data-ai-config-modal]")');
          assert.equal(await evaluate(`document.activeElement.matches("${trigger}")`), true);
        }
        break;
      case "plugins": {
        await wait('document.querySelectorAll("[data-plugin-toggle]").length === 11');
        const ids = await evaluate('Array.from(document.querySelectorAll("[data-plugin-settings]"), e => e.dataset.pluginSettings)');
        assert.deepEqual(ids, ["ai-chat", "public-tunnel", "terminal-mcp", "terminal-transfer", "tinyasr", "wechat-asr", "white-noise"]);
        for (const plugin of ids) {
          const selector = `[data-plugin-settings="${plugin}"]`;
          const summary = selector + " > summary";
          await evaluate(`document.querySelector('${summary}').scrollIntoView({block:"center",behavior:"instant"})`);
          if (!await evaluate(`document.querySelector('${selector}').open`)) await click(summary);
          await wait(`document.querySelector('${selector}').open`);
          if (plugin === "public-tunnel") {
            await click("[data-tunnel-profile-open=new]");
            await fill("[data-tunnel-profile-field=name]", "Preview tunnel");
            await click("[data-tunnel-token-toggle]");
            await wait('document.querySelector("[data-tunnel-profile-field=authtoken]").type === "text"');
            assert.equal(await evaluate('!!document.querySelector("[data-tunnel-token-toggle] svg.lucide-eye-off")'), true);
            await browser.press("Escape");
            await wait('!document.querySelector("[data-tunnel-profile-modal]")');
          } else if (plugin === "terminal-mcp") {
            await browser.command(["select", "[data-terminal-mcp-policy-mode]", "read_only"]);
            assert.equal(await evaluate('document.querySelector("[data-terminal-mcp-policy-mode]").value'), "read_only");
          }
          await evaluate(`document.querySelector('${summary}').scrollIntoView({block:"center",behavior:"instant"})`);
          await click(summary);
          await wait(`!document.querySelector('${selector}').open`);
        }
        await evaluate('document.querySelector(".settings-panels").scrollTo({top:0,behavior:"instant"})');
        break;
      }
    }
  }

  try {
    const url = `http://127.0.0.1:${server.httpServer.address().port}`;
    await browser.open(url);
    for (const [name, width, height] of [["desktop", 1280, 850], ["phone", 375, 812]]) {
      viewport = name;
      sshRequests.length = 0;
      await browser.command(["set", "viewport", String(width), String(height)]);
      if (name === "phone") await browser.navigate(url);
      await wait('document.querySelector("#settingsButton")');
      await infoDialog("#openAboutItem", "#aboutDialog", "aboutClose", "#settingsButton");
      await infoDialog("#openShortcutHelpItem", "#shortcutHelp", "shortcutHelpClose", "#settingsButton");
      if (width > 760) await infoDialog(null, "#shortcutHelp", "shortcutHelpClose", "#shortcutHelpButton");
      await click("#settingsButton");
      await click("#openSettingsItem");
      const available = await evaluate('Array.from(document.querySelectorAll("[data-settings-tab]"), e => e.dataset.settingsTab)');
      assert.deepEqual(available, sections);
      for (const id of sections) {
        if (id === "remote-hosts") assert.deepEqual(sshRequests, [], "closed SSH views should make no requests");
        if (width <= 760) await click(".settings-navigation-trigger");
        await click(`[data-settings-tab="${id}"]`);
        await wait(`document.querySelector('[data-settings-panel="${id}"]').checkVisibility()`);
        await checkSection(id);
        const bounds = await evaluate(`(() => {
          const panel = document.querySelector('[data-settings-panel="${id}"]');
          const { left, right } = panel.getBoundingClientRect();
          return { left, right, viewport: innerWidth, content: panel.scrollWidth, panel: panel.clientWidth };
        })()`);
        assert.ok(bounds.left >= -1 && bounds.right <= bounds.viewport + 1 && bounds.content <= bounds.panel + 1,
          `${name} ${id} panel overflows: ${JSON.stringify(bounds)}`);
        await capture(id);
      }
      await click("#closeSettings");
      await wait('document.querySelector("#settingsPage").hidden && document.activeElement.id === "settingsButton"');
    }
    return { status: "passed", name: "settings-pages", sections, artifacts };
  } catch (error) {
    await browser.screenshot(path.join(artifacts, "failure.png")).catch(() => {});
    throw error;
  } finally {
    await browser.close().catch(() => {});
    await server.close();
  }
}
