import { expect, open, test } from "nsh/test";

const entry = "./src/workspace/Workspace.fixture.tsx";
const desktop = { platform: "linux", width: 760, height: 540, reducedMotion: true } as const;

test("760pt docks a 224pt local sidebar; switching and resizing keep the same child", async () => {
  const app = await open(entry, desktop);
  expect(app.layout("id:workspace-sidebar")?.width).toBe(224);
  expect(app.texts()).toContain("本机");
  expect(app.shows("label:设备侧栏")).toBe(false);
  await app.press("保留 0");
  await app.press("id:session-row-b");
  expect(app.accessibility("id:session-tab-b")?.selected).toBe(true);
  await app.press("id:session-tab-a");
  expect(app.texts()).toContain("当前 a 返回 0");
  await app.setViewport(759, 540);
  expect(app.shows("id:workspace-sidebar")).toBe(false);
  await app.press("label:设备侧栏");
  await app.press("id:session-row-b");
  expect(app.shows("label:关闭侧栏")).toBe(false);
  await app.press("label:设备侧栏");
  await app.keyboard.press("escape");
  expect(app.shows("label:关闭侧栏")).toBe(false);
  await app.setViewport(760, 540);
  expect(app.texts()).toContain("当前 b 返回 0");
  expect(app.texts()).toContain("保留 1");
});

test("Android keeps a drawer at tablet width and consumes back before the parent", async () => {
  const app = await open(entry, { ...desktop, platform: "android", width: 960 });
  expect(app.shows("label:新建终端")).toBe(false);
  expect(app.shows("label:关闭 甲")).toBe(false);
  expect(app.layout("label:设备侧栏")?.width).toBe(48);
  expect(app.layout("id:session-tab-a")?.height).toBe(48);
  await app.press("label:设备侧栏");
  expect(app.texts()).toContain("测试设备");
  expect(app.layout("id:session-row-a")?.height).toBe(48);
  await app.back();
  expect(app.shows("label:关闭侧栏")).toBe(false);
  expect(app.texts()).toContain("当前 a 返回 0");
  await app.back();
  expect(app.texts()).toContain("当前 a 返回 1");
});

test("Ctrl+PageUp/Down wrap and the focused tab follows arrows, Home and End", async () => {
  const app = await open(entry, { ...desktop, width: 480 });
  await app.keyboard.press("ctrl+pageup");
  expect(app.texts()).toContain("当前 b 返回 0");
  await app.keyboard.press("ctrl+pagedown");
  expect(app.texts()).toContain("当前 a 返回 0");
  await app.keyboard.press("tab");
  await app.keyboard.press("tab");
  await app.keyboard.press("left");
  expect(app.texts()).toContain("当前 b 返回 0");
  await app.keyboard.press("right");
  expect(app.texts()).toContain("当前 a 返回 0");
  await app.keyboard.press("end");
  expect(app.texts()).toContain("当前 b 返回 0");
  await app.keyboard.press("home");
  expect(app.texts()).toContain("当前 a 返回 0");
});

test("create and close are explicit; overflow reveals the active tab without wrapping", async () => {
  const app = await open(entry, { ...desktop, width: 340 });
  expect(app.layout("label:新建终端")?.width).toBe(48);
  expect(app.layout("label:关闭 甲")?.width).toBe(48);
  const row = app.layout("id:session-tab-a")?.y;
  expect(app.layout("id:session-tab-a")?.clipped).toBe(false);
  await app.press("label:新建终端");
  await app.press("label:新建终端");
  expect(app.texts()).toContain("当前 new-2 返回 0");
  expect(app.layout("id:session-tab-new-2")?.y).toBe(row);
  expect(app.layout("id:session-tab-new-2")?.clipped).toBe(false);
  await app.press("label:关闭 终端 2");
  expect(app.texts()).toContain("当前 a 返回 0");
  await app.press("label:关闭 甲");
  await app.press("label:关闭 乙");
  await app.press("label:关闭 终端 1");
  expect(app.texts()).toContain("暂无终端会话");
  await app.press("label:新建终端");
  expect(app.texts()).toContain("当前 new-3 返回 0");
});

test("only reported agent data is rendered; no selection is not a fallback session", async () => {
  const app = await open(entry, desktop);
  const activity = "测试助手 · 等待输入";
  expect(app.texts()).not.toContain(activity);
  await app.press("切换报告");
  expect(app.accessibility("id:session-tab-a")?.name).toBe(`甲 · ${activity}`);
  expect(app.accessibility("id:session-row-a")?.name).toBe(`甲 · ${activity}`);
  expect(app.accessibility("id:session-tab-b")?.name).toBe("乙");
  await app.press("切换报告");
  expect(app.texts()).not.toContain(activity);
  await app.press("保留 0");
  await app.press("取消选择");
  expect(app.texts()).toContain("请选择会话");
  await app.press("id:session-tab-a");
  expect(app.texts()).toContain("保留 1");
});
