import { type App, expect, open, test } from "nsh/test";
import { parseThemeSource, themePatch } from "./src/desktop/theme-source";

const entry = "./src/desktop/Settings.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true } as const;

test("searching the shared theme catalog changes the VT palette independently of window appearance", async () => {
  const app = await open(entry, { ...desktop, width: 1100, height: 760 });
  await app.waitFor("catppuccin-mocha #1e1e2e 256");
  await app.press("设置");
  expect(app.texts()).toContain("界面外观");
  expect(app.layout("id:settings-panel-appearance")?.width).toBe(750);
  expect(app.layout("id:appearance-preview")?.clipped).toBe(false);
  await app.press("浅色");
  const light = app.viewStyle("id:appearance-preview")?.backgroundColor;
  await app.press("深色");
  expect(app.viewStyle("id:appearance-preview")?.backgroundColor === light).toBe(false);
  expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#1e1e2eff");
  await app.press("id:settings-tab-fonts");
  await app.press("Maple Mono");
  await app.press("label:增大字号");
  expect(app.texts()).toContain("15 pt");
  expect(app.spanStyle("id:terminal-preview >> text:小橘终端").fontSize).toBe(15);
  expect(app.spanStyle("id:terminal-preview >> text:小橘终端").fontFamily).toContain("Maple Mono NF CN");
  expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#1e1e2eff");
  await app.press("id:settings-tab-themes");
  // linux/smoke.py presses (489, 210) on a 1100 x 760 desktop.
  expect(app.layout("id:theme-picker")).toMatchObject({ x: 457, y: 193, width: 538, height: 32 });
  await app.press("id:theme-picker");
  await app.type("id:theme-query", "xuanmo");
  expect(app.shows("Inkstone Xuanmo")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#14131aff");
  await app.keyboard.press("escape");
  await app.waitFor("inkstone-xuanmo #14131a 256");
  expect(app.texts()).toContain("dark maple 15 pt");
  const saved = app.storage();
  expect(saved["desktop.terminal.theme"]).toBe("inkstone-xuanmo");
  const restored = await open(entry, { ...desktop, storage: saved });
  await restored.waitFor("dark maple 15 pt");
  await restored.waitFor("inkstone-xuanmo #14131a 256");
});

test("missing theme and invalid preferences keep a usable default; zoom is bounded and resettable", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 460, storage: {
    "desktop.terminal.theme": "not-in-catalog", "desktop.appearance": "broken", "desktop.terminal.fontSize": "-3",
  } });
  await app.waitFor("catppuccin-mocha #1e1e2e 256");
  expect(app.texts()).toContain("system hack 14 pt");
  for (let i = 0; i < 7; i++) await app.keyboard.press("ctrl+-");
  expect(app.texts()).toContain("system hack 8 pt");
  await app.press("设置");
  expect(app.layout("id:settings-category")?.clipped).toBe(false);
  await app.press("浅色");
  await app.press("id:settings-category");
  await app.press("主题");
  expect(app.layout("id:theme-picker")?.clipped).toBe(false);
  await app.press("id:settings-category");
  await app.press("字体");
  await app.press("还原");
  await app.keyboard.press("ctrl+=");
  expect(app.texts()).toContain("14 pt");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("light hack 14 pt");
  await app.keyboard.press("ctrl+=");
  expect(app.texts()).toContain("light hack 15 pt");
  await app.keyboard.press("ctrl+0");
  expect(app.texts()).toContain("light hack 14 pt");
});

test("cursor, blink, history and line height persist independently of font zoom", async () => {
  const app = await open(entry, desktop);
  await app.waitFor("1.4 block false 10000");
  await app.press("设置");
  await app.press("id:settings-tab-terminal");
  expect(app.texts()).toContain("仅对新建终端生效。");
  await app.press("id:cursor-style");
  await app.press("下划线");
  expect(app.storage()["desktop.terminal.cursorStyle"]).toBe("underline");
  await app.press("id:cursor-style");
  await app.press("竖线");
  await app.press("id:switch-cursorBlink");
  await app.clear("label:回滚行数");
  await app.type("label:回滚行数", "11000");
  await app.submit("label:回滚行数");
  await app.press("id:settings-tab-fonts");
  await app.drag("label:行高", { x: -600 });
  expect(app.texts()).toContain("1.05");
  await app.press("label:还原行高");
  expect(app.texts()).toContain("1.40");
  await app.drag("label:行高", { x: 600 });
  expect(app.texts()).toContain("1.60");
  await app.press("label:关闭设置");
  expect(app.texts()).toContain("1.6 bar true 11000");
  const restored = await open(entry, { ...desktop, storage: app.storage() });
  await restored.waitFor("1.6 bar true 11000");
});

test("plugin switches follow the manifests without overwriting timer configuration", async () => {
  const timer = '{"focus":35}';
  const app = await open(entry, { ...desktop, storage: { "desktop.tools.pomodoro": timer } });
  await app.waitFor("text:pomodoro:true diagnostics:false");
  await app.press("设置");
  await app.press("id:settings-tab-plugins");
  await app.press("id:switch-pomodoro");
  await app.press("id:switch-terminal-diagnostics");
  await app.type("id:settings-search", "tinyasr");
  await app.press("id:result-tinyasr");
  await app.press("id:switch-tinyasr");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("pomodoro:false diagnostics:true");
  expect(app.storage()["desktop.tools.pomodoro"]).toBe(timer);
  const restored = await open(entry, { ...desktop, storage: app.storage() });
  await restored.waitFor("text:pomodoro:false diagnostics:true");
});

test("search matches aliases and multiple terms, Escape cancels, Enter jumps to a control", async () => {
  const app = await open(entry, desktop);
  await app.press("设置");
  await app.type("id:settings-search", "unknown-setting");
  expect(app.texts()).toContain("没有找到匹配项，试试其他设置或插件名称。");
  await app.keyboard.press("escape");
  expect(app.shows("id:settings-panel-appearance")).toBe(true);
  await app.type("id:settings-search", "BLINK cursor");
  expect(app.shows("id:result-cursorBlink")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("id:switch-cursorBlink")).toBe(true);
  expect(app.value("id:settings-search")).toBe("");
  await app.type("id:settings-search", "番茄");
  await app.press("id:result-pomodoro");
  await app.press("id:switch-pomodoro");
  await app.type("id:settings-search", "诊断");
  await app.keyboard.press("enter");
  await app.press("id:switch-terminal-diagnostics");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("pomodoro:false diagnostics:true");
});

test("corrupt options fall back individually and both numeric limits are inclusive", async () => {
  for (const [height, lines, expected] of [
    ["1.05", "1000", "1.05 block false 1000"], ["1.60", "100000", "1.6 block false 100000"],
    ["1.04", "999", "1.4 block false 10000"], ["1.61", "100001", "1.4 block false 10000"],
    ["NaN", "1500.5", "1.4 block false 10000"],
  ]) {
    const app = await open(entry, { ...desktop, storage: {
      "desktop.terminal.lineHeight": height, "desktop.terminal.scrollback": lines,
      "desktop.terminal.cursorStyle": "beam", "desktop.terminal.cursorBlink": "1",
      "desktop.tools.pomodoro.enabled": "no", "desktop.tools.terminal-diagnostics.enabled": "yes",
      "desktop.terminal.fontSize": "18",
    } });
    await app.waitFor("system hack 18 pt");
    expect(app.texts()).toContain(expected);
    expect(app.texts()).toContain("pomodoro:true diagnostics:false");
  }
});

test("only available protocol settings are searchable; no association change is required", async () => {
  const app = await open(entry, desktop);
  await app.press("设置");
  expect(app.shows("注册为默认应用")).toBe(false);
  await app.type("id:settings-search", "鸣台");
  await app.keyboard.press("enter");
  expect(app.texts()).toContain("neoko-terminal:// · 未注册");
  await app.press("id:settings-tab-about");
  expect(app.texts()).toContain("客户端版本");
  expect(app.texts()).toContain("Ghostty");
  await app.keyboard.press("escape");
  await app.press("设置");
  expect(app.shows("id:settings-panel-appearance")).toBe(true);
  const windows = await open(entry, { ...desktop, platform: "windows" });
  await windows.press("设置");
  expect(windows.shows("id:settings-tab-ming")).toBe(false);
  await windows.type("id:settings-search", "鸣台");
  expect(windows.texts()).toContain("没有找到匹配项，试试其他设置或插件名称。");
});

test("the tools shortcut opens plugins once; compact settings keep a reachable close action", async () => {
  const app = await open(entry, { ...desktop, width: 640, height: 460 });
  await app.press("管理插件");
  expect(app.shows("id:switch-pomodoro")).toBe(true);
  const close = app.layout("label:关闭设置")!;
  expect(close.x + close.width).toBe(624);
  expect(close.height >= 48 && close.width >= 48).toBe(true);
  await app.press("id:switch-pomodoro");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("pomodoro:false diagnostics:false");
  await app.press("设置");
  expect(app.shows("id:settings-panel-appearance")).toBe(true);
  await app.press("label:关闭设置");
  expect(app.shows("id:settings-category")).toBe(false);
});

test("resize keeps the selected category, compact search brings the requested row into view", async () => {
  const app = await open(entry, { ...desktop, fontScale: 1.2 });
  await app.press("设置");
  await app.press("id:settings-tab-plugins");
  await app.setViewport(760, 490);
  expect(app.shows("id:settings-tab-plugins")).toBe(false);
  expect(app.shows("id:settings-category")).toBe(true);
  expect(app.shows("id:switch-terminal-diagnostics")).toBe(true);
  await app.setViewport(320, 350);
  expect(app.layout("id:settings-search")?.clipped).toBe(false);
  await app.type("id:settings-search", "行高");
  await app.keyboard.press("enter");
  expect(app.layout("id:line-height")?.clipped).toBe(false);
  await app.setViewport(761, 600);
  expect(app.accessibility("id:settings-tab-fonts")?.selected).toBe(true);
  expect(app.shows("id:settings-category")).toBe(false);
});

const themeKey = "desktop.terminal.theme";
const sample = [
  "# Test theme", "selection-foreground = cell-background", "background = #123", "foreground = FfFfff",
  "cursor-color = #ffeedd", "cursor-text = #012345", "selection-background = #123456",
  "palette = 0 = #abc", "palette = 255=00dDee", "palette = 2=#234 # green",
].join("\n");
const custom = { id: "custom-theme:test", label: "庭院", ghosttySource: sample };
const stored = JSON.stringify({ version: 1, themeId: custom.id, customThemes: [custom] });

async function openEditor(app: App) {
  await app.press("设置");
  await app.press("id:settings-tab-themes");
  expect(app.shows("id:theme-source")).toBe(false);
  await app.press("id:theme-editor");
  await app.waitFor("id:theme-source");
}

async function chooseTheme(app: App, query: string) {
  await app.press("id:theme-picker");
  await app.type("id:theme-query", query);
  await app.keyboard.press("enter");
}

test("theme parser limits input to Ghostty colors and never forwards arbitrary directives", () => {
  const base = { background: 1, foreground: 2, cursor: 3, cursor_text: 4,
    selection_background: 5, selection_foreground: 6, palette: Array(256).fill(0) };
  const parsed = parseThemeSource(`${sample.replace(/\n/g, "\r\n")}\ncommand = ignored\nconfig-file = ignored`, base);
  expect(parsed.source).toBe(sample);
  const patch = JSON.parse(themePatch(parsed.colors!));
  expect(patch).toMatchObject({ background: "#112233", foreground: "#ffffff", cursor: "#ffeedd",
    selectionBackground: "#123456", selectionForeground: "#112233" });
  expect(patch.palette).toHaveLength(256);
  expect([patch.palette[0], patch.palette[2], patch.palette[255]]).toEqual(["#aabbcc", "#223344", "#00ddee"]);
  expect(base.palette[0]).toBe(0);
  expect(patch.command).toBeUndefined();
  expect(parseThemeSource("palette=255=#000", base).colors?.background).toBe(1);
  for (const invalid of ["", "command = ignored", "cursor-color = #fff", "background = #xyz", "foreground = #00000000",
    "palette = -1=#aaa", "palette = 256=#aaa", "palette = 1.2=#aaa", "palette = 1=#aaa\nbackground = nope",
    "foreground = #abc\nselection-background = red", "background = #123\n#" + "墨".repeat(22000)]) {
    expect(parseThemeSource(invalid, base).error).toBeTruthy();
  }
});

for (const platform of ["linux", "windows", "macos"] as const) {
  test(`theme editor on ${platform} previews locally, commits, edits and confirms removal`, async () => {
    const app = await open(entry, { ...desktop, platform, height: 800, colorScheme: "light" });
    await app.waitFor("catppuccin-mocha #1e1e2e 256");
    await openEditor(app);
    expect(app.value("id:theme-source")).toContain("palette = 0=");
    expect(app.shows("id:theme-remove")).toBe(false);
    expect(app.enabled("id:theme-save")).toBe(false);
    await app.type("id:theme-name", custom.label);
    await app.clear("id:theme-source");
    await app.paste("id:theme-source", { text: `${sample}\ncommand = ignored` });
    await app.setColorScheme("dark");
    expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#112233ff");
    expect(app.viewStyle("id:preview-selection")?.backgroundColor).toBe("#123456ff");
    expect(app.viewStyle("id:preview-cursor")?.backgroundColor).toBe("#ffeeddff");
    expect(app.storage()[themeKey]).toBeUndefined();
    expect(app.texts()).toContain("catppuccin-mocha #1e1e2e 256");
    await app.press("id:theme-editor");
    expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#1e1e2eff");
    await app.press("id:theme-editor");
    await app.press("id:theme-save");
    await app.waitFor("id:theme-remove");
    const id = JSON.parse(app.storage()[themeKey]).themeId;
    expect(id).toMatch(/^custom-theme:/);
    expect(JSON.parse(app.storage()[themeKey]).customThemes).toEqual([{ ...custom, id }]);
    await app.keyboard.press("escape");
    await app.waitFor(`text:${id} #112233 256`);
    const restored = await open(entry, { ...desktop, platform, height: 800, storage: app.storage(),
      clock: { time: 1700000000000 } });
    await restored.waitFor(`text:${id} #112233 256`);
    await openEditor(restored);
    expect(restored.value("id:theme-name")).toBe(custom.label);
    expect(restored.value("id:theme-source")).toBe(sample);
    await restored.clear("id:theme-source");
    await restored.paste("id:theme-source", { text: "background = #000000" });
    await restored.press("id:theme-save");
    const edited = restored.storage();
    expect(JSON.parse(edited[themeKey]).customThemes).toEqual([{ ...custom, id, ghosttySource: "background = #000000" }]);
    await restored.press("id:theme-remove");
    await restored.waitFor("删除自定义主题？");
    await restored.keyboard.press("escape");
    await restored.waitUntil(() => !restored.shows("删除自定义主题？"));
    expect(restored.storage()).toEqual(edited);
    // AlertDialog debounces a second trigger press within 50 ms.
    await restored.clock!.fastForward(100);
    await restored.press("id:theme-remove");
    await restored.waitFor("删除自定义主题？");
    await restored.press("确认删除");
    await restored.waitUntil(() => !restored.shows("id:theme-remove"));
    expect(restored.storage()[themeKey]).toBe("catppuccin-mocha");
    await restored.keyboard.press("escape");
    await restored.waitFor("catppuccin-mocha #1e1e2e 256");
  });
}

test("theme picker groups Web recommendations, bundled Ghostty sources and saved customs", async () => {
  const app = await open(entry, { ...desktop, height: 800, storage: { [themeKey]: stored } });
  await openEditor(app);
  await chooseTheme(app, "xuanmo");
  expect(app.value("id:theme-source")).toContain("# 墨观 Inkstone");
  expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#14131aff");
  expect(app.shows("id:theme-remove")).toBe(false);
  await app.press("id:theme-picker");
  await app.type("id:theme-query", "3024 Day");
  expect(app.texts()).toContain("内置");
  await app.keyboard.press("enter");
  expect(JSON.parse(app.storage()[themeKey]).themeId).toBe("ghostty:3024 Day");
  await app.press("id:theme-picker");
  await app.type("id:theme-query", custom.label);
  expect(app.texts()).toContain("自定义");
  await app.keyboard.press("enter");
  expect(app.value("id:theme-name")).toBe(custom.label);
  await app.press("id:theme-new");
  await app.type("id:theme-name", custom.label);
  await app.paste("id:theme-source", { text: "background = #123456" });
  expect(app.enabled("id:theme-save")).toBe(false);
  expect(app.texts()).toContain("已有同名自定义主题，请换个名称。");
  await app.clear("id:theme-name");
  await app.type("id:theme-name", "海岸");
  await app.press("id:theme-save");
  expect(JSON.parse(app.storage()[themeKey]).customThemes).toHaveLength(2);
  await app.press("id:theme-picker");
  await app.type("id:theme-query", "Inkstone Xuanmo");
  expect(app.texts()).toContain("推荐");
  await app.keyboard.press("enter");
  expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#14131aff");
});

test("theme search opens the folded editor on a narrow dark window; only the explicit gallery link may open a URL", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 490, fontScale: 1.2, colorScheme: "dark" });
  await app.press("设置");
  await app.type("id:settings-search", "ghostty 自定义");
  await app.keyboard.press("enter");
  await app.waitFor("id:theme-name");
  await app.type("id:theme-name", "夜空");
  await app.submit("id:theme-name");
  await app.clear("id:theme-source");
  await app.paste("id:theme-source", { text: "command = ignored\npalette = 256=#fff" });
  expect(app.enabled("id:theme-save")).toBe(false);
  expect(app.texts()).toContain("第 2 行：调色板编号应为 0 到 255。");
  await app.clear("id:theme-source");
  await app.paste("id:theme-source", { text: "background = #010203" });
  await app.scroll("id:settings-panel-themes", 600);
  expect(app.layout("id:theme-save")?.clipped).toBe(false);
  const link = "label:在浏览器中打开 Ghostty 主题库";
  expect(app.layout(link)?.clipped).toBe(false);
  expect(app.openedUrls()).toEqual([]);
  const gallery = "https://ghostty-style.vercel.app";
  await app.failOpenUrls(gallery);
  await app.press(link);
  expect(app.openedUrls()).toEqual([gallery]);
  expect(app.texts()).toContain(`无法打开浏览器，请手动访问 ${gallery}`);
  await app.press("id:theme-save");
  expect(JSON.parse(app.storage()[themeKey]).customThemes[0].label).toBe("夜空");
});

test("theme corruption is read-only, retaining valid sources and never overriding built-in IDs", async () => {
  const damaged = JSON.stringify({ version: 1, themeId: custom.id, customThemes: [custom,
    { ...custom, id: "inkstone-xuanmo", label: "坏数据" }, { ...custom, id: "custom-theme:bad", ghosttySource: "" }] });
  for (const raw of ["{", damaged]) {
    const app = await open(entry, { ...desktop, storage: { [themeKey]: raw } });
    await app.waitFor(raw === damaged ? `text:${custom.id} #112233 256` : "catppuccin-mocha #1e1e2e 256");
    await openEditor(app);
    expect(app.enabled("id:theme-save")).toBe(false);
    await chooseTheme(app, "xuanmo");
    expect(app.viewStyle("id:terminal-preview")?.backgroundColor).toBe("#14131aff");
    expect(app.shows("id:theme-remove")).toBe(false);
    expect(app.storage()[themeKey]).toBe(raw);
  }
});

test("theme storage failures keep drafts and never apply failed writes to the VT", async () => {
  let reads = 0;
  const app = await open(entry, { ...desktop, height: 800, modules: { nsh: {
    "Storage.getItem": (key: string) => {
      if (key !== themeKey) return null;
      if (++reads === 1) throw new Error("read failure");
      return stored;
    },
    "Storage.setItem": () => { throw new Error("quota"); },
  } } });
  await app.press("设置");
  await app.press("id:settings-tab-themes");
  await app.press("重新读取");
  await app.press("id:theme-editor");
  expect(app.value("id:theme-name")).toBe(custom.label);
  await app.clear("id:theme-source");
  await app.paste("id:theme-source", { text: "background=#abcdef" });
  await app.press("id:theme-save");
  await app.waitFor("未能保存主题，原配色未变。请检查本机存储后重试。");
  expect(app.value("id:theme-source")).toBe("background=#abcdef");
  expect(app.enabled("id:theme-save")).toBe(true);
  await app.press("id:theme-remove");
  await app.press("确认删除");
  expect(app.value("id:theme-name")).toBe(custom.label);
  await chooseTheme(app, "xuanmo");
  expect(app.value("id:theme-source")).toBe("background=#abcdef");
  await app.keyboard.press("escape");
  await app.waitFor(`text:${custom.id} #112233 256`);
});
