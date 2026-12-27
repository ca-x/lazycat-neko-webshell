import { expect, open, test, type App } from "nsh/test";

// Never open the desktop application (and hence a real shell) from these tests.
const replay = "./Replay.fixture.tsx";
const home = "./src/mobile/MobileHome.fixture.tsx";
const enter = "role:button[进入全屏程序]";
const leave = "role:button[返回命令行]";
const zoom = "role:button[放大]";
const restore = "role:button[还原]";
const viewport = "id:terminal-viewport";
const surface = "id:terminal-surface";
const status = "id:terminal-status-bar";

function frame(app: App, selector: string) {
  const bounds = app.layout(selector);
  if (!bounds) throw new Error(`Missing ${selector}`);
  expect(bounds.hidden).toBe(false);
  return bounds;
}

function touchTarget(app: App, selector: string) {
  const button = frame(app, selector);
  expect(button.clipped).toBe(false);
  expect(button.height).toBeGreaterThanOrEqual(48);
  expect(button.width).toBeGreaterThanOrEqual(48);
}

function readOnlyGrid(app: App) {
  expect(app.count(viewport)).toBe(1);
  expect(app.count(surface)).toBe(1);
  expect(app.texts()).toContain("本地回放 · 只读");
  expect(app.texts()).toContain("100 列 · 30 行");
  expect(app.count("role:textbox")).toBe(0);
  expect(app.requests()).toHaveLength(0);
  expect(app.openedUrls()).toHaveLength(0);
}

test("Android home is offline, with no terminal, connection or control affordance", async () => {
  const app = await open(home, {
    platform: "android", width: 320, height: 640, fontScale: 1.3,
    safeArea: { top: 32, bottom: 24 },
  });
  expect(app.texts()).toContain("未连接");
  expect(app.texts()).toContain("移动端暂不支持直连终端。");
  expect(frame(app, "小橘终端").y).toBeGreaterThanOrEqual(32);
  expect(frame(app, "移动端暂不支持直连终端。").clipped).toBe(false);
  await app.setViewport(640, 320);
  await app.setColorScheme("dark");
  expect(frame(app, "未连接").clipped).toBe(false);
  expect(app.count(viewport)).toBe(0);
  expect(app.count("role:button")).toBe(0);
  expect(app.count("role:textbox")).toBe(0);
  expect(app.requests()).toHaveLength(0);
  expect(app.openedUrls()).toHaveLength(0);
});

test("Android replay respects cutouts, rotation, touch targets and the larger bottom inset", async () => {
  const app = await open(replay, {
    platform: "android", width: 780, height: 360, fontScale: 1.25,
    safeArea: { left: 44, top: 20, right: 16, bottom: 24 },
  });
  await app.waitFor(enter);
  touchTarget(app, enter);
  touchTarget(app, zoom);
  expect(frame(app, enter).y).toBeGreaterThanOrEqual(20);
  expect(frame(app, viewport)).toMatchObject({ x: 44, width: 720 });
  expect(frame(app, status).y + frame(app, status).height).toBe(336);
  await app.press(enter);
  await app.setViewport(360, 780);
  await app.setKeyboardHeight(240);
  touchTarget(app, leave);
  touchTarget(app, zoom);
  expect(frame(app, viewport).width).toBe(300);
  expect(frame(app, status).y + frame(app, status).height).toBe(540);
  expect(frame(app, surface).width).toBe(frame(app, viewport).width);
  await app.setKeyboardHeight(0);
  expect(frame(app, status).y + frame(app, status).height).toBe(756);
  await app.press(leave);
  await app.waitFor(enter);
  readOnlyGrid(app);
});

test("Android drag is local and bounded; Back restores the grid before leaving the alternate screen", async () => {
  const app = await open(replay, {
    platform: "android", width: 360, height: 480, colorScheme: "dark", reducedMotion: true,
  });
  await app.waitFor(enter);
  await app.press(enter);
  await app.press(zoom);
  touchTarget(app, restore);
  expect(frame(app, surface)).toMatchObject({ width: 816, height: 556, clipped: true });
  const position = () => app.accessibility(viewport)?.value;
  const start = position();
  await app.drag(viewport, { x: -120, y: -90 });
  expect(position()).not.toBe(start);
  await app.drag(viewport, { x: -600, y: -400 });
  const end = position();
  await app.drag(viewport, { x: -80, y: -60 });
  expect(position()).toBe(end);
  await app.drag(viewport, { x: 600, y: 400 });
  expect(position()).toBe(start);
  await app.setViewport(840, 360);
  expect(frame(app, surface).height).toBe(556);
  await app.back();
  await app.waitFor(zoom);
  expect(frame(app, surface).clipped).toBe(false);
  expect(app.shows(leave)).toBe(true);
  await app.back();
  await app.waitFor(enter);
  await app.press(zoom);
  await app.press(restore);
  expect(app.shows(zoom)).toBe(true);
  readOnlyGrid(app);
});

test("Windows desktop uses a single resizable window and keyboard-only replay actions", async () => {
  const app = await open(replay, { platform: "windows", width: 1100, height: 760 });
  await app.waitFor(enter);
  expect(app.windowIds()).toEqual(["main"]);
  expect(app.window("main").state()?.contentBounds.size).toEqual({ width: 1100, height: 760 });
  expect(frame(app, status).height).toBeLessThanOrEqual(32);
  expect(app.shows(zoom)).toBe(false);
  await app.keyboard.press("Tab");
  await app.keyboard.press("Enter");
  await app.waitFor(leave);
  await app.setViewport(320, 220);
  touchTarget(app, leave);
  touchTarget(app, zoom);
  await app.keyboard.press("Tab");
  await app.keyboard.press("Space");
  await app.waitFor(restore);
  // At 1:1 the first step also crosses Ghostty's outer padding.
  await app.keyboard.press("ArrowRight");
  await app.keyboard.press("ArrowRight");
  await app.keyboard.press("ArrowDown");
  await app.keyboard.press("ArrowDown");
  expect(app.accessibility(viewport)?.value).toBe("从第 2 行、第 2 列开始");
  await app.keyboard.press("Escape");
  await app.waitFor(zoom);
  expect(app.shows(leave)).toBe(true);
  await app.keyboard.press("Shift+Tab");
  await app.keyboard.press("Space");
  await app.waitFor(enter);
  await app.press(enter);
  await app.keyboard.press("Escape");
  await app.waitFor(enter);
  await app.keyboard.press("Escape");
  expect(app.windowIds()).toEqual(["main"]);
  readOnlyGrid(app);
  await app.window("main").pressClose();
  expect(app.windowIds()).toHaveLength(0);
});

test("Linux resizing and theme changes keep the shared replay and alternate screen", async () => {
  const app = await open(replay, { platform: "linux", width: 1100, height: 760 });
  await app.waitFor(enter);
  await app.setViewport(340, 580);
  await app.setColorScheme("dark");
  await app.keyboard.press("Tab");
  await app.keyboard.press("Enter");
  await app.waitFor(leave);
  await app.press(zoom);
  await app.setViewport(1100, 760);
  await app.setColorScheme("light");
  expect(app.shows(restore)).toBe(false);
  await app.press(leave);
  await app.waitFor(enter);
  readOnlyGrid(app);
});
