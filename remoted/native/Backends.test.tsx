import { type App, expect, open, test } from "nsh/test";

const entry = "./src/desktop/backends/Backends.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true, clock: { time: 1700000000000 }, network: {} } as const;
const hc = { id: "shared", label: "构建任务" };
const herdr = { id: "shared", label: "工作区窗格" };
const refresh = "label:刷新列表";
const picker = "id:backend-session";

async function select(app: App, label: string) {
  await app.waitFor(picker);
  expect(app.enabled("接入")).toBe(false);
  await app.press(picker);
  await app.press(label);
  expect(app.enabled("接入")).toBe(true);
}

test("New passes only the chosen backend; the parent alone decides when to dismiss", async () => {
  const app = await open(entry, { ...desktop, host: { params: { keepOpen: true } } });
  await app.press("打开终端");
  expect(app.shows(refresh)).toBe(false);
  expect(app.shows("接入")).toBe(false);
  await app.press("label:新建终端");
  for (const backend of ["hc", "Herdr"]) {
    await app.press(backend);
    expect(app.texts().some(text => text.includes("断开连接不会关闭驻留终端"))).toBe(true);
    expect(app.enabled("接入")).toBe(false);
    await app.press("label:新建终端");
  }
  await app.press("取消");
  expect(app.texts()).toContain('调用 ["pty"] / ["hc"] / ["herdr"] / close');
  expect(app.requests()).toEqual([]);
});

test("macOS: hc and Herdr may share an ID but never a list, choice or attachment", async () => {
  const app = await open(entry, { ...desktop, platform: "macos", host: { params: { current: "hc", replies: [
    { rows: [hc] }, { rows: [herdr] }, { rows: [hc] },
  ] } } });
  await app.press("打开终端");
  await app.press(refresh);
  await select(app, hc.label);
  await app.press("Herdr");
  expect(app.shows(picker)).toBe(false);
  expect(app.enabled("接入")).toBe(false);
  await app.press(refresh);
  await select(app, herdr.label);
  await app.press("接入");
  expect(app.texts()).toContain('调用 list hc / list herdr / ["herdr","shared","工作区窗格"]');
  await app.press("打开终端");
  expect(app.shows(picker)).toBe(false);
  await app.press(refresh);
  await select(app, hc.label);
  await app.press("接入");
  expect(app.texts()).toContain('调用 list hc / list herdr / ["herdr","shared","工作区窗格"] / list hc / ["hc","shared","构建任务"]');
});

test("Windows: an unavailable backend is not an empty list, a retry or a fallback", async () => {
  const app = await open(entry, { ...desktop, platform: "windows", host: { params: { replies: [
    { error: "未安装 hc" }, { error: "Herdr 服务不可用" }, { rows: [] },
  ] } } });
  await app.press("打开终端");
  for (const [name, error] of [["hc", "未安装 hc"], ["Herdr", "Herdr 服务不可用"]]) {
    await app.press(name);
    await app.press(refresh);
    await app.clock!.fastForward(5000);
    expect(app.texts().some(text => text.includes(error) && text.includes(`请确认 ${name} 已安装且可用`))).toBe(true);
    expect(app.enabled("接入")).toBe(false);
    expect(app.enabled(refresh)).toBe(true);
  }
  await app.press(refresh);
  await app.waitFor("没有可接入的 Herdr 终端。");
  expect(app.shows(picker)).toBe(false);
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("调用 list hc / list herdr / list herdr / close");
});

test("New ignores an existing selection; a failed refresh cannot reuse it or create from an empty ID", async () => {
  const app = await open(entry, { ...desktop, host: { params: { current: "hc", keepOpen: true, replies: [
    { rows: [hc] }, { rows: [{ id: "", label: "无标识" }] },
  ] } } });
  await app.press("打开终端");
  await app.press(refresh);
  await select(app, hc.label);
  await app.press("label:新建终端");
  await app.press(refresh);
  await app.waitUntil(() => app.texts().some(text => text.includes("终端标识为空")));
  expect(app.shows(picker)).toBe(false);
  expect(app.enabled("接入")).toBe(false);
  await app.press("取消");
  expect(app.texts()).toContain('调用 list hc / ["hc"] / list hc / close');
});

test("refresh invalidates the selection and late replies cannot cross a switch or dismissal", async () => {
  const app = await open(entry, { ...desktop, host: { params: { current: "hc", replies: [
    { rows: [hc] }, { delay: 1000, rows: [] }, { rows: [herdr] }, { delay: 1000, error: "过期请求" },
  ] } } });
  await app.press("打开终端");
  await app.press(refresh);
  await select(app, hc.label);
  await app.press(refresh);
  expect(app.texts()).toContain("正在读取 hc 终端列表…");
  expect(app.enabled(refresh)).toBe(false);
  expect(app.enabled("接入")).toBe(false);
  await app.press("Herdr");
  await app.press(refresh);
  await select(app, herdr.label);
  await app.clock!.fastForward(1500);
  expect(app.texts()).toContain(herdr.label);
  expect(app.enabled("接入")).toBe(true);
  await app.press(refresh);
  await app.press("取消");
  await app.host.send("current", "herdr");
  await app.press("打开终端");
  await app.clock!.fastForward(1500);
  expect(app.texts().some(text => text.includes("已有工作区的窗格"))).toBe(true);
  expect(app.texts().some(text => text.includes("过期请求"))).toBe(false);
  expect(app.shows(picker)).toBe(false);
  expect(app.enabled("接入")).toBe(false);
  await app.press("系统 Shell");
  expect(app.shows(refresh)).toBe(false);
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("调用 list hc / list hc / list herdr / list herdr / close / close");
});

test("narrow dark window: Return selects a search result without attaching, actions stay reachable", async () => {
  const rows = Array.from({ length: 6 }, (_, i) => ({ id: `t${i}`, label: `终端 ${i}` }));
  const app = await open(entry, { ...desktop, width: 320, height: 480, colorScheme: "dark",
    host: { params: { current: "hc", replies: [{ rows: [...rows, hc] }] } } });
  await app.press("打开终端");
  await app.press(refresh);
  await app.waitFor(picker);
  await app.press(picker);
  await app.type("id:backend-search", "构建");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.enabled("接入"));
  await app.setViewport(320, 220);
  for (const action of ["取消", "label:新建终端", "接入"]) expect(app.layout(action)?.clipped).toBe(false);
  await app.scroll("id:backend-options", 500);
  expect(app.layout(picker)?.clipped).toBe(false);
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("调用 list hc / close");
});

const resident = { id: "one", workspace: "w1 · 构建", tab: "t1 · 开发", label: "窗格甲", revision: "first" };
const other = { ...resident, id: "two", tab: "t2 · 测试", label: "窗格乙" };

test("Herdr: choose a real tab and pane; server edits are scoped to their listed identity and reloaded", async () => {
  const rows = [resident, other, { ...other, workspace: "w2 · 生产", id: "three", label: "窗格丙", revision: "second" }];
  const app = await open(entry, { ...desktop, height: 850, host: { params: { current: "herdr", replies: [
    { rows }, { rows: [{ ...other, label: "更新后" }] },
  ] } } });
  await app.press("打开终端"); await app.press(refresh);
  await app.waitFor("id:herdr-tab");
  await app.press("id:herdr-tab"); await app.press(other.tab);
  await select(app, other.label);
  await app.press("id:herdr-action"); await app.press("重命名窗格");
  expect(app.enabled("应用修改")).toBe(false);
  await app.type("id:herdr-name", "更新后");
  await app.press("应用修改");
  await app.waitFor("更新后");
  expect(app.texts()).toContain("调用 list herdr / edit two first namePane:更新后 / list herdr");
  expect(app.enabled("接入")).toBe(true);
});

test("Herdr: server close is explicit; failure retires the entire snapshot instead of retrying", async () => {
  const app = await open(entry, { ...desktop, height: 860, colorScheme: "dark", host: { params: { current: "herdr", fail: true,
    replies: [{ rows: [resident, other] }] } } });
  await app.press("打开终端"); await app.press(refresh); await select(app, resident.label);
  await app.press("id:herdr-action"); await app.press("关闭工作区");
  expect(app.texts().some(text => text.includes("结束 2 个窗格的任务"))).toBe(true);
  expect(app.texts()).toContain("调用 list herdr");
  await app.press("放弃修改");
  await app.press("id:herdr-action"); await app.press("关闭窗格");
  await app.press("确认在服务端关闭");
  await app.clock!.fastForward(2000);
  expect(app.texts()).toContain("调用 list herdr / edit one first closePane:");
  expect(app.enabled("接入")).toBe(false);
  expect(app.shows(picker)).toBe(false);
});

test("hc: saved layouts are local and restoration requires a fresh complete list", async () => {
  const app = await open(entry, { ...desktop, height: 850, host: { params: { current: "hc", layouts: true, replies: [
    { rows: [] }, { rows: [{ id: "11111111-1111-4111-8111-111111111111", label: "a" }] },
  ] } } });
  await app.press("打开终端"); await app.press("保存或恢复布局");
  await app.waitFor("id:layout-name"); await app.type("id:layout-name", "工具链");
  await app.press("保存当前布局"); await app.waitFor("恢复布局");
  expect(app.texts()).toContain("调用 无");
  await app.press("恢复布局"); await app.waitFor("部分会话已失效，未恢复。请刷新列表并重新选择。");
  await app.press("恢复布局");
  await app.waitFor("调用 list hc / list hc / restore hc 工具链 / close");
});

test("a layout list reply cannot reopen a session after changing backends or cancelling", async () => {
  const delayed = { delay: 1000, rows: [{ id: "11111111-1111-4111-8111-111111111111", label: "a" }] };
  const app = await open(entry, { ...desktop, height: 850, host: { params: { current: "hc", layouts: true, replies: [delayed, delayed] } } });
  await app.press("打开终端");
  await app.press("保存或恢复布局");
  await app.waitFor("id:layout-name");
  await app.type("id:layout-name", "监控");
  await app.press("保存当前布局");
  await app.waitFor("恢复布局");
  await app.press("恢复布局");
  await app.press("Herdr");
  await app.clock!.fastForward(2000);
  expect(app.texts()).toContain("调用 list hc");
  await app.press("hc");
  await app.press("保存或恢复布局");
  await app.waitFor("恢复布局");
  await app.press("恢复布局");
  await app.press("取消");
  await app.clock!.fastForward(2000);
  expect(app.texts()).toContain("调用 list hc / list hc / close");
});
