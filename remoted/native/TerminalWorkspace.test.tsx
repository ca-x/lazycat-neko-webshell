import { expect, open, test } from "nsh/test";
import { capture, readLayouts } from "./src/desktop/backends/layouts";
import { arrange, leaves, parentSplit, remove, resize, split } from "./src/desktop/pane-layout";

const entry = "./src/desktop/TerminalWorkspace.fixture.tsx";
const desktop = { platform: "linux", width: 1080, height: 650, reducedMotion: true } as const;

test("all four split directions retain visual order and bounded geometry", () => {
  const tree = split(split(split(split("a", "a", "b", "left"), "a", "c", "right"), "c", "d", "up"), "d", "e", "down");
  expect(leaves(tree).join(" ")).toBe("b a d e c");
  expect(parentSplit(tree, "d")?.id).toBe("e");
  expect(leaves(remove(tree, "a")!).join(" ")).toBe("b d e c");
  const tab = { root: resize(tree, "b", 0.99), current: "a", maximized: false };
  const wide = arrange(tab, { width: 960, height: 600 });
  expect(wide.frames.size).toBe(5);
  expect(wide.frames.get("a")?.width).toBe(228);
  expect(wide.frames.get("c")?.width).toBe(228);
  const small = arrange(tab, { width: 500, height: 600 });
  expect(small.folded).toBe(true);
  expect(small.frames.size).toBe(1);
  expect(small.frames.has("a")).toBe(true);
});

test("a pane moves between splits, maximization and tabs without remounting", async () => {
  const app = await open(entry, desktop);
  await app.press("id:keep-pty-1");
  await app.keyboard.press("ctrl+shift+d");
  expect(app.texts()).toContain("pty-2 输入");
  expect(app.texts()).toContain("pty-1 保留 1");
  const width = app.layout("id:pane-pty-1")!.width;
  await app.drag("id:split-pty-2", { x: 60, y: 0 });
  expect(app.layout("id:pane-pty-1")!.width > width).toBe(true);
  await app.keyboard.press("ctrl+shift+e");
  expect(app.texts()).toContain("1 标签 3 进程");
  await app.press("id:keep-pty-3");
  await app.keyboard.press("ctrl+shift+m");
  expect(app.texts()).toContain("pty-3 已最大化 3/3");
  expect(app.shows("id:keep-pty-1")).toBe(false);
  await app.keyboard.press("ctrl+shift+j");
  expect(app.texts()).toContain("pty-1 保留 1");
  await app.keyboard.press("ctrl+shift+m");
  await app.setViewport(360, 640);
  expect(app.texts()).toContain("pty-1 窄窗 1/3");
  await app.keyboard.press("ctrl+shift+j");
  await app.keyboard.press("ctrl+shift+j");
  await app.setViewport(1080, 650);
  expect(app.layout("id:pane-pty-1")!.width > width).toBe(true);
  await app.keyboard.press("ctrl+shift+p");
  expect(app.texts()).toContain("pty-3 保留 1");
  expect(app.texts()).toContain("2 标签 3 进程");
  await app.keyboard.press("ctrl+pageup");
  expect(app.texts()).toContain("pty-1 保留 1");
  await app.keyboard.press("ctrl+shift+w");
  expect(app.texts()).toContain("2 标签 2 进程");
});

test("terminal actions and rename keep shortcuts out of modal input", async () => {
  const app = await open(entry, desktop);
  await app.press("label:终端操作");
  await app.press("向左分屏");
  expect(app.texts()).toContain("pty-2 1/2");
  await app.press("label:终端操作");
  await app.press("向上分屏");
  expect(app.texts()).toContain("pty-3 1/3");
  await app.keyboard.press("ctrl+shift+r");
  await app.keyboard.press("ctrl+shift+w");
  await app.clear("id:tab-title");
  await app.type("id:tab-title", "  构建日志  ");
  await app.press("保存");
  expect(app.texts()).toContain("构建日志");
  await app.press("label:关闭 构建日志");
  expect(app.texts()).toContain("将关闭 3 个终端，正在运行的任务可能会中断。");
  await app.keyboard.press("ctrl+shift+t");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("1 标签 3 进程");
  await app.press("label:关闭 构建日志");
  await app.press("全部关闭");
  expect(app.texts()).toContain("暂无终端会话");
  expect(app.texts()).toContain("0 标签 0 进程");
  await app.press("label:新建终端");
  expect(app.texts()).toContain("pty-4 输入");
});

test("quoting reads only the current pane and rejects a result after focus moves", async () => {
  const app = await open(entry, desktop);
  await app.keyboard.press("ctrl+shift+d");
  await app.press("id:quote");
  expect(app.texts()).toContain("选区 pty-2");
  await app.press("id:quote-switch");
  expect(app.texts()).toContain("选区 空");
  await app.press("id:quote");
  expect(app.texts()).toContain("选区 pty-1");
});

test("search is scoped to a single viewport and clears on dismissal", async () => {
  const app = await open(entry, { ...desktop, platform: "macos" });
  await app.keyboard.press("cmd+d");
  await app.keyboard.press("cmd+f");
  await app.type("id:find-query", "text");
  expect(app.texts()).toContain("2 处");
  expect(app.texts()).toContain("pty-1 视口 空");
  await app.keyboard.press("cmd+w");
  await app.press("label:上一处");
  expect(app.texts()).toContain("pty-2 视口 older");
  await app.press("label:下一处");
  expect(app.texts()).toContain("pty-2 视口 newer");
  await app.keyboard.press("escape");
  expect(app.shows("id:find-query")).toBe(false);
  expect(app.texts()).toContain("pty-2 视口 空");
  expect(app.texts()).toContain("pty-2 输入");
});

test("choosing find in the menu does not return keyboard input to the shell", async () => {
  const app = await open(entry, desktop);
  await app.press("label:终端操作");
  await app.press("查找");
  expect(app.texts()).toContain("pty-1 等待");
  await app.type("id:find-query", "text");
  expect(app.texts()).toContain("2 处");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("pty-1 输入");
});

test("reports never resize a PTY or steal input; explicitly pressing a tab jumps to the highest priority report", async () => {
  const app = await open(entry, desktop);
  const label = () => app.accessibility("id:session-tab-local-1")?.name;
  await app.keyboard.press("ctrl+shift+d");
  const height = app.layout("id:pane-pty-2")!.height;
  await app.press("id:report");
  expect(app.layout("id:pane-pty-2")?.height).toBe(height);
  expect(app.texts()).toContain("pty-2 输入");
  expect(label()).toBe("终端 1 · 2 个窗格 · codex · 需要处理 · 等待授权");
  await app.press("id:session-tab-local-1");
  expect(app.texts()).toContain("pty-1 输入");
  await app.press("id:clear");
  expect(label()).toBe("终端 1 · 2 个窗格 · claude · 工作中");
  expect(app.texts()).toContain("pty-1 输入");
  await app.keyboard.press("ctrl+shift+t");
  await app.press("id:session-tab-local-1");
  expect(app.texts()).toContain("pty-2 输入");
  await app.press("id:clear");
  expect(label()).toBe("终端 1 · 2 个窗格");
});

test("minimum window keeps session rows reachable above a single row of sidebar actions", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 220 });
  await app.keyboard.press("ctrl+shift+t");
  await app.press("label:设备侧栏");
  const row = "id:session-row-local-1";
  for (const item of [row, "label:SSH 主机", "label:终端工具", "label:终端设置"]) {
    expect(app.layout(item)?.clipped).toBe(false);
    expect(app.layout(item)?.height).toBe(48);
  }
  expect(app.layout("label:SSH 主机")?.y).toBe(app.layout("label:终端设置")?.y);
  await app.press(row);
  expect(app.shows("label:关闭侧栏")).toBe(false);
  expect(app.texts()).toContain("pty-1 输入");
});

test("attach keys include backend; creating and splitting follow the current backend, never its session ID", async () => {
  const app = await open(entry, { ...desktop, host: { params: { identities: true } } });
  await app.host.send("attach", "hc");
  expect(app.texts()).toContain("pty-2 hc shared");
  await app.keyboard.press("ctrl+shift+d");
  expect(app.texts()).toContain("pty-3 hc 新建");
  await app.host.send("switch", 1);
  await app.waitFor("已拦截 / cancel pty-3");
  expect(app.texts()).toContain("pty-2 hc shared");
  await app.host.send("attach", "herdr");
  expect(app.texts()).toContain("pty-4 herdr shared");
  await app.keyboard.press("ctrl+shift+t");
  expect(app.texts()).toContain("pty-5 herdr 新建");
  await app.host.send("attach", "hc");
  expect(app.texts()).toContain("pty-2 hc shared");
  expect(app.texts()).toContain("4 标签 5 进程");
  await app.host.send("attach", "ssh");
  expect(app.texts()).toContain("pty-6 pty 新建");
});

test("a newly created managed pane can be selected by its confirmed opaque identity", async () => {
  const app = await open(entry, { ...desktop, host: { params: { identities: true } } });
  await app.host.send("attach", "hc");
  await app.keyboard.press("ctrl+shift+t");
  await app.host.send("created", "fresh-id");
  await app.keyboard.press("ctrl+pageup");
  expect(app.texts()).toContain("pty-2 hc shared");
  await app.host.send("attach", "hc-fresh");
  expect(app.texts()).toContain("pty-3 hc fresh-id");
  expect(app.texts()).toContain("3 标签 3 进程");
});


test("layout snapshots filter nonresident and incomplete tabs, bound depth, reject duplicate session IDs", () => {
  const a = "11111111-1111-4111-8111-111111111111", b = "22222222-2222-4222-8222-222222222222";
  const grid = { cols: 100, rows: 30 };
  const captured = capture({ active: "t", tabs: [
    { id: "t", title: "build", root: split("a", "a", "b", "right"), maximized: true, current: "b" },
    { id: "ssh", title: "private", root: "s", maximized: false, current: "s" },
    { id: "offline", title: "private", root: "c", maximized: false, current: "c" },
  ], panes: [{ id: "a", grid, sessionId: a, backend: "hc" }, { id: "b", grid, sessionId: b, backend: "hc" },
    { id: "s", ssh: { target: "private", port: 22, name: "secret" } }, { id: "c", backend: "hc" }]
  }, "hc", "test");
  expect(captured.tabs.length).toBe(1);
  expect(leaves(captured.tabs[0].root)).toEqual([a, b]);
  expect(captured.tabs[0].current).toBe(b);
  const data = JSON.stringify([captured]);
  expect(data.includes("private")).toBe(false);
  expect(readLayouts(data, "hc")).toEqual([captured]);
  for (const bad of [data.replaceAll(b, a), data.replace(a, ""), data.replace("0.5", "1.1"), data.replace('"hc"', '"herdr"')]) {
    let rejected = false;
    try { readLayouts(bad, "hc"); } catch { rejected = true; }
    expect(rejected).toBe(true);
  }
});

test("a restored split accepts canvas presses without OS focus-in and closes by detaching", async () => {
  const app = await open(entry, desktop);
  const a = "11111111-1111-4111-8111-111111111111", b = "22222222-2222-4222-8222-222222222222";
  await app.host.send("restore", { backend: "hc", name: "开发", active: 0, tabs: [
    { title: "服务", current: b, root: split(a, a, b, "right"), maximized: false },
  ] });
  expect(app.texts()).toContain("pty-3 输入");
  await app.press("id:canvas-pty-2");
  expect(app.texts()).toContain("pty-2 输入");
  expect(app.texts()).toContain("pty-3 等待");
  await app.press("id:canvas-pty-3");
  expect(app.texts()).toContain("pty-3 输入");
  expect(app.texts()).toContain("pty-2 等待");
  await app.press("label:关闭 服务");
  expect(app.texts()).toContain("仅断开 2 个窗格，不会结束托管会话。");
  await app.press("全部关闭");
  expect(app.texts()).toContain("pty-1 输入");
});

test("restoring resident tabs focuses the saved leaf, keeps unrelated PTYs and rejects any partial duplicate", async () => {
  const app = await open(entry, { ...desktop, host: { params: { identities: true } } });
  await app.press("id:keep-pty-1");
  const a = "a".repeat(64), b = "b".repeat(64), c = "c".repeat(64);
  const layout = { backend: "herdr", name: "开发环境", active: 1, tabs: [
    { title: "日志", current: c, root: c, maximized: false },
    { title: "开发", current: b, root: split(a, a, b, "right"), maximized: true },
  ] };
  await app.host.send("restore", layout);
  expect(app.texts()).toContain("3 标签 4 进程");
  expect(app.texts()).toContain(`pty-4 herdr ${b}`);
  expect(app.texts()).toContain("pty-4 已最大化 2/2");
  await app.keyboard.press("ctrl+shift+j");
  expect(app.texts()).toContain(`pty-3 herdr ${a}`);
  await app.keyboard.press("ctrl+pageup");
  expect(app.texts()).toContain(`pty-2 herdr ${c}`);
  await app.keyboard.press("ctrl+shift+w");
  await app.host.send("restore", layout);
  expect(app.texts()).toContain("布局中有已打开的窗格。请先断开对应标签，再恢复布局。");
  expect(app.texts()).toContain("2 标签 3 进程");
  await app.keyboard.press("ctrl+pageup");
  expect(app.texts()).toContain("pty-1 保留 1");
});

test("a Zellij reattach reuses the same PTY even from another tab and does not turn a split into a second attach", async () => {
  const app = await open(entry, { ...desktop, host: { params: { identities: true } } });
  await app.host.send("zellij", { name: "build", create: true });
  await app.press("id:keep-pty-2");
  await app.keyboard.press("ctrl+shift+d");
  await app.host.send("zellij", { name: "other", create: false });
  await app.host.send("zellij", { name: "build", create: false });
  expect(app.texts()).toContain("pty-2 保留 1");
  expect(app.texts()).toContain("pty-2 输入");
  expect(app.texts()).toContain("3 标签 4 进程");
  await app.keyboard.press("ctrl+shift+w");
  await app.host.send("zellij", { name: "build", create: false });
  expect(app.texts()).toContain("pty-5 输入");
});
