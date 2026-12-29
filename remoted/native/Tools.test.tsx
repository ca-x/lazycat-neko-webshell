import { type App, expect, open, test } from "nsh/test";

const entry = "./src/desktop/tools/Tools.fixture.tsx";
const now = 1700000000000;
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true, clock: { time: now }, network: {} } as const;
const idle = { status: "idle", durationMinutes: 25, totalRounds: 4, currentRound: 0, startedAtMs: 0, deadlineMs: 0 };
const running = { ...idle, status: "running", currentRound: 1, startedAtMs: now, deadlineMs: now + 1_500_000 };
const completed = { ...running, status: "completed", completedAtMs: running.deadlineMs, notificationId: "test" };
const diagnostics = { version: 1, trace: { sampledAtMs: now }, performance: { availableParallelism: 6 } };
const counters = { tabs: 3, panes: 5, running: 4, cols: 112, rows: 38, fontSize: 16 };

async function enter(app: App, label: string, text: string) {
  await app.clear(`label:${label}`);
  await app.type(`label:${label}`, text);
  await app.submit(`label:${label}`);
}

test("the Rust deadline remains visible across tabs and dismissal; stop renders the returned state", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [
    { value: idle }, { value: running }, { value: diagnostics }, { value: idle },
  ] } } });
  expect(app.texts()).toContain("按钮 空闲");
  await app.press("打开工具");
  expect(app.texts()).toContain("25:00");
  await app.press("开始专注");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("按钮 25:00");
  await app.clock!.fastForward(20_000);
  expect(app.texts()).toContain("按钮 24:40");
  await app.press("打开工具");
  await app.press("会话诊断");
  await app.clock!.fastForward(10_000);
  await app.press("番茄钟");
  expect(app.texts()).toContain("24:30");
  await app.press("停止计时");
  expect(app.texts()).toContain("25:00");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("按钮 空闲");
  expect(app.texts()).toContain("pomodoro/stop {}");
  expect(app.requests()).toEqual([]);
});

test("configuration and start request use the manifest protocol", async () => {
  const app = await open(entry, { ...desktop, colorScheme: "dark", host: { params: { replies: [
    { value: idle }, { value: running },
  ] } } });
  await app.press("打开工具");
  await app.press("15 分钟");
  expect(app.texts()).toContain("15:00");
  await enter(app, "专注时长", "7");
  await enter(app, "专注轮数", "3");
  expect(app.texts()).toContain("07:00");
  await app.press("开始专注");
  expect(app.texts()).toContain("25:00");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("configure true true");
  expect(app.texts()).toContain('pomodoro/start {"minutes":7,"rounds":3,"currentRound":1}');
});

test("diagnostics uses the local plugin and copies only numeric fields", async () => {
  const app = await open(entry, { ...desktop, host: { params: { pomodoro: false, replies: [
    { value: { ...diagnostics, private: "not for export" } },
  ] } } });
  await app.press("打开工具");
  expect(app.texts()).toContain("112 列 × 38 行");
  expect(app.texts()).toContain("Catppuccin Mocha");
  await app.press("复制诊断信息");
  expect(JSON.parse(app.clipboard()!)).toEqual({ ...diagnostics, session: counters });
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("terminal-diagnostics/state {}");
  expect(app.requests()).toEqual([]);
});

test("only a completed plugin reply may clear the countdown and announce a round", async () => {
  const app = await open(entry, { ...desktop, host: { params: { diagnostics: false, replies: [
    { value: running }, { value: completed, delay: 2000 },
    { value: { ...running, currentRound: 2, startedAtMs: running.deadlineMs, deadlineMs: running.deadlineMs + 1_500_000 } },
    { value: { ...completed, currentRound: 2, notificationId: "second" } }, { value: idle },
  ] } } });
  expect(app.texts()).toContain("按钮 25:00");
  await app.clock!.fastForward(1_500_000);
  expect(app.texts()).toContain("按钮 00:00");
  expect(app.shows("专注结束")).toBe(false);
  await app.clock!.fastForward(2000);
  expect(app.texts()).toContain("专注结束");
  expect(app.texts()).toContain("按钮 空闲");
  await app.press("打开工具");
  expect(app.texts()).toContain("专注已结束 · 第 1 / 4 轮");
  await app.press("开始下一轮");
  expect(app.texts()).toContain("专注中 · 第 2 / 4 轮");
  await app.clock!.fastForward(1_500_000);
  await app.press("完成");
  expect(app.texts()).toContain("准备专注");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain('pomodoro/start {"minutes":25,"rounds":4,"currentRound":2}');
  expect(app.texts()).toContain("pomodoro/dismiss {}");
  expect(app.texts().filter(text => text === "pomodoro/state {}")).toHaveLength(3);
});

test("switching plugins retires stale replies and reconfigures even when the dialog is closed", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [
    { value: idle }, { value: running, delay: 5000 }, { value: diagnostics }, { value: idle },
  ] } } });
  await app.press("打开工具");
  await app.press("开始专注");
  await app.keyboard.press("escape");
  await app.host.send("pomodoro", false);
  await app.clock!.fastForward(5000);
  expect(app.texts()).toContain("configure false true");
  expect(app.texts()).toContain("按钮 空闲");
  await app.press("打开工具");
  expect(app.shows("番茄钟")).toBe(false);
  expect(app.shows("复制诊断信息")).toBe(true);
  await app.host.send("diagnostics", false);
  expect(app.shows("尚未启用工具。请选择要使用的插件。")).toBe(true);
  await app.host.send("pomodoro", true);
  expect(app.texts()).toContain("开始专注");
  expect(app.shows("会话诊断")).toBe(false);
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("configure false false");
  expect(app.texts()).toContain("configure true false");
});

test("empty tools lead to plugin management without dispatching an action", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 220,
    host: { params: { pomodoro: false, diagnostics: false, replies: [] } } });
  await app.press("打开工具");
  expect(app.layout("管理插件")?.clipped).toBe(false);
  await app.press("管理插件");
  expect(app.shows("id:tools-content")).toBe(false);
  expect(app.texts()).toContain("manage plugins");
  expect(app.texts()).toContain("configure false false");
  expect(app.texts().filter(text => text.includes("/"))).toHaveLength(0);
});

test("a failed setup is retryable and an uncertain mutation is only followed by a read", async () => {
  const app = await open(entry, { ...desktop, host: { params: { failConfigure: true, replies: [
    { value: idle }, {}, { value: running },
  ] } } });
  await app.press("打开工具");
  await app.press("重试配置");
  await app.press("开始专注");
  expect(app.texts()).toContain("无法确认番茄钟状态，请重新读取。");
  await app.press("重新读取");
  expect(app.texts()).toContain("专注中 · 第 1 / 4 轮");
  await app.keyboard.press("escape");
  expect(app.texts().filter(text => text.startsWith("pomodoro/start "))).toHaveLength(1);
  expect(app.texts().filter(text => text === "pomodoro/state {}")).toHaveLength(2);
});

test("disabling a running timer clears the badge and retires its deadline", async () => {
  const app = await open(entry, { ...desktop, host: { params: { diagnostics: false, replies: [{ value: running }] } } });
  expect(app.texts()).toContain("按钮 25:00");
  await app.host.send("pomodoro", false);
  expect(app.texts()).toContain("按钮 空闲");
  await app.clock!.fastForward(1_500_000);
  expect(app.texts().filter(text => text === "pomodoro/state {}")).toHaveLength(1);
  expect(app.texts()).toContain("configure false false");
});

test("wake reconciles the last round with the plugin before starting a new set", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [
    { value: { ...running, currentRound: 4 } }, { value: { ...completed, currentRound: 4 } },
    { value: { ...running, startedAtMs: running.deadlineMs, deadlineMs: running.deadlineMs + 1_500_000 } },
  ] } } });
  app.clock!.setSystemTime(running.deadlineMs);
  await app.wake();
  expect(app.texts()).toContain("专注结束");
  await app.press("打开工具");
  await app.press("再来一组");
  expect(app.texts()).toContain("专注中 · 第 1 / 4 轮");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain('pomodoro/start {"minutes":25,"rounds":4,"currentRound":1}');
});

test("diagnostics discards failed samples and never invents a grid for an empty workspace", async () => {
  const app = await open(entry, { ...desktop, host: { params: { pomodoro: false, replies: [
    { value: diagnostics }, {}, { value: { ...diagnostics, performance: { availableParallelism: 0 } } },
  ] } } });
  await app.press("打开工具");
  await app.host.send("empty", true);
  expect(app.texts()).toContain("暂无");
  await app.press("刷新");
  expect(app.texts()).toContain("无法读取诊断采样，请刷新重试。");
  expect(app.enabled("复制诊断信息")).toBe(false);
  await app.press("刷新");
  await app.press("复制诊断信息");
  expect(JSON.parse(app.clipboard()!).session).toEqual({ tabs: 0, panes: 0, running: 0, cols: null, rows: null, fontSize: null });
});
