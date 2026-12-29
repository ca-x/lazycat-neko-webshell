import { expect, open, test } from "nsh/test";

const entry = "../../src/plugins/zellij/desktop/Zellij.fixture.tsx";
const desktop = { platform: "linux", width: 480, height: 650, reducedMotion: true, network: {}, clock: { time: 1700000000000 } } as const;
const dev = { name: "dev-1", running: true };
const exited = { name: "archive", running: false };
const ready = { status: "ready", sessions: [dev, exited], skipped: 1 };
const empty = { status: "ready", sessions: [], skipped: 0 };
const input = "label:新会话名称";
const refresh = "刷新列表";

test("mount does not run the CLI; only an explicit row opens that live session", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [{ value: ready }] } } });
  expect(app.texts()).toContain("调用 无");
  await app.press(refresh);
  expect(app.texts()).toContain("调用 list {}");
  expect(app.texts()).toContain("已隐藏 1 个名称格式不支持的会话。");
  expect(app.texts()).toContain("archive");
  expect(app.texts()).toContain("已退出");
  expect(app.shows("label:接入 archive")).toBe(false);
  await app.type(input, "other");
  await app.press("label:接入 dev-1");
  expect(app.texts()).toContain('调用 list {} / ["dev-1",false]');
  expect(app.requests()).toEqual([]);
  expect(app.openedUrls()).toEqual([]);
});

test("create is a separate click; neither invalid nor occupied names can be submitted", async () => {
  const app = await open(entry, { ...desktop, width: 340, colorScheme: "dark", platform: "macos",
    host: { params: { replies: [{ value: ready }] } } });
  await app.press(refresh);
  expect(app.enabled("新建")).toBe(false);
  for (const text of ["-c", "--create", "ops/test", "a b", "name;id", "a".repeat(65), "dev-1", "archive"]) {
    await app.clear(input);
    await app.paste(input, { text });
    expect(app.enabled("新建")).toBe(false);
  }
  expect(app.texts()).toContain("此名称已被占用，请换一个名称。");
  await app.clear(input);
  await app.type(input, "Dev_2-new");
  await app.submit(input);
  expect(app.texts()).toContain("调用 list {}");
  await app.press("新建");
  expect(app.texts()).toContain('调用 list {} / ["Dev_2-new",true]');
  expect(app.storage()).toEqual({});
});

test("refresh retires the previous snapshot immediately; a failure is not an empty list", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [
    { value: ready }, { delay: 1000 }, { value: { status: "missing" } }, { value: { status: "timeout" } }, { value: empty },
  ] } } });
  await app.press(refresh);
  await app.press(refresh);
  expect(app.enabled(refresh)).toBe(false);
  expect(app.shows("label:接入 dev-1")).toBe(false);
  await app.clock!.fastForward(1200);
  expect(app.texts()).toContain("无法读取本机 Zellij 会话，请检查安装后重试。");
  expect(app.shows(input)).toBe(false);
  await app.press(refresh);
  expect(app.texts()).toContain("未找到本机 Zellij，请安装后刷新列表。");
  await app.press(refresh);
  expect(app.texts()).toContain("读取 Zellij 会话超时，请重试。");
  await app.press(refresh);
  expect(app.texts()).toContain("本机暂无 Zellij 会话。");
  await app.type(input, "new");
  await app.press("新建");
  expect(app.texts()).toContain('调用 list {} / list {} / list {} / list {} / list {} / ["new",true]');
});

test("unavailable platform and missing PTY port never offer a launch or fall back to another backend", async () => {
  const win = await open(entry, { ...desktop, platform: "windows" });
  expect(win.texts()).toContain("当前平台不支持本机 Zellij 会话，仅支持 Linux 和 macOS。");
  expect(win.shows(refresh)).toBe(false);
  const noPort = await open(entry, { ...desktop, host: { params: { noPort: true } } });
  expect(noPort.texts()).toContain("当前窗口无法打开本机 Zellij 终端。");
  expect(noPort.texts()).toContain("调用 无");
});

test("malformed and stale responses never create actionable session rows", async () => {
  const app = await open(entry, { ...desktop, host: { params: { replies: [
    { value: { ...ready, sessions: [dev, dev] } }, { value: { ...ready, sessions: [{ ...dev, name: "--create" }] } },
    { value: ready, delay: 1000 },
  ] } } });
  for (let i = 0; i < 2; i++) {
    await app.press(refresh);
    expect(app.shows(input)).toBe(false);
    expect(app.shows("label:接入 dev-1")).toBe(false);
  }
  await app.press(refresh);
  await app.host.send("enabled", false);
  await app.clock!.fastForward(1200);
  await app.host.send("enabled", true);
  expect(app.shows("label:接入 dev-1")).toBe(false);
  expect(app.texts()).toContain("调用 list {} / list {} / list {}");
});
