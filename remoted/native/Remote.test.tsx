import { expect, open, test } from "nsh/test";

const entry = "./src/desktop/Remote.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 640, reducedMotion: true } as const;

test("only an explicit press mounts the native panel; Escape keeps local state", async () => {
  const app = await open(entry, desktop);
  expect(app.shows("尚未收到设备提示")).toBe(false);
  await app.press("本机 0");
  await app.press("远程终端");
  await app.waitFor("尚未收到设备提示");
  expect(app.shows("连接终端")).toBe(false);
  expect(app.shows("发起配对")).toBe(false);
  await app.keyboard.press("ctrl+shift+t");
  await app.keyboard.press("escape");
  await app.waitFor("本机 1");
  await app.setViewport(320, 220);
  expect(app.layout("远程终端")?.clipped).toBe(false);
  await app.press("远程终端");
  await app.waitFor("尚未收到设备提示");
});

test("fingerprint review, connection and control each require a separate decision", async () => {
  const app = await open(entry, { ...desktop, width: 320, colorScheme: "dark" });
  await app.press("测试操作");
  expect(app.enabled("发起配对")).toBe(false);
  await app.paste("id:pair-code", { text: "a".repeat(43) });
  await app.press("发起配对");
  expect(app.shows("连接终端")).toBe(false);
  expect(app.layout("id:viewer-key")?.clipped).toBe(false);
  expect(app.layout("id:host-key")?.clipped).toBe(false);
  await app.press("不匹配");
  expect(app.value("id:pair-code")).toBe("");
  await app.paste("id:pair-code", { text: "a".repeat(43) });
  await app.submit("id:pair-code");
  await app.press("确认双方指纹");
  expect(app.shows("断开")).toBe(false);
  await app.press("连接终端");
  expect(app.texts()).toContain("直连 · 只读");
  expect(app.layout("id:fixture-screen")?.height ?? 0).toBeGreaterThanOrEqual(400);
  expect(app.shows("申请控制")).toBe(false);
  expect(app.shows("id:remote-input")).toBe(false);
  await app.press("允许操作");
  await app.press("申请控制");
  expect(app.shows("id:remote-input")).toBe(false);
  await app.press("授予控制");
  expect(app.layout("id:remote-input")?.clipped).toBe(false);
  expect(app.layout("释放控制")?.clipped).toBe(false);
  for (const action of ["id:remote-live", "向左", "退格", "Ctrl+C", "Tab", "Esc", "Enter", "发送文本", "发整行"]) {
    expect(app.layout(action)?.clipped).toBe(false);
  }
  await app.type("id:remote-input", "echo 你好");
  await app.submit("id:remote-input");
  await app.waitFor("收到 整行 echo 你好");
  expect(app.value("id:remote-input")).toBe("");
  await app.type("id:remote-input", "未发送");
  await app.press("释放控制");
  expect(app.shows("id:remote-input")).toBe(false);
  await app.press("申请控制");
  await app.press("授予控制");
  expect(app.value("id:remote-input")).toBe("");
  await app.setViewport(320, 220);
  expect(app.layout("id:fixture-screen")?.height ?? 0).toBeGreaterThanOrEqual(16);
  expect(app.layout("id:remote-live")?.clipped).toBe(false);
  expect(app.layout("发整行")?.clipped).toBe(false);
  await app.setViewport(980, 640);
  expect(app.layout("id:fixture-screen")?.width ?? 0).toBeGreaterThanOrEqual(900);
  await app.press("断开");
  expect(app.shows("id:fixture-screen")).toBe(false);
  expect(app.shows("id:remote-input")).toBe(false);
  await app.press("忘记配对");
  expect(app.shows("id:host-key")).toBe(false);
});

async function controlled() {
  const app = await open(entry, desktop);
  await app.press("测试操作");
  await app.paste("id:pair-code", { text: "a".repeat(43) });
  await app.press("发起配对");
  await app.press("确认双方指纹");
  await app.press("连接终端");
  await app.press("允许操作");
  await app.press("申请控制");
  await app.press("授予控制");
  return app;
}

test("the native editor, send text, send line and terminal keys stay distinct", async () => {
  const app = await controlled();
  expect(app.enabled("发送文本")).toBe(false);
  await app.type("id:remote-input", "中文命令");
  await app.keyboard.press("backspace");
  expect(app.value("id:remote-input")).toBe("中文命");
  expect(app.shows("收到 按键 Backspace")).toBe(false);
  await app.press("发送文本");
  expect(app.shows("收到 文本 中文命")).toBe(true);
  expect(app.value("id:remote-input")).toBe("");
  await app.type("id:remote-input", "pwd");
  await app.press("发整行");
  expect(app.shows("收到 整行 pwd")).toBe(true);
  await app.type("id:remote-input", "保留的草稿");
  for (const [button, key] of [
    ["向上", "ArrowUp"], ["向下", "ArrowDown"], ["向左", "ArrowLeft"], ["向右", "ArrowRight"],
    ["退格", "Backspace"], ["Ctrl+C", "Ctrl+C"], ["Tab", "Tab"], ["Esc", "Escape"], ["Enter", "Enter"],
  ]) {
    await app.press(button);
    expect(app.shows(`收到 按键 ${key}`)).toBe(true);
  }
  expect(app.value("id:remote-input")).toBe("保留的草稿");
});

test("only an explicitly focused live keyboard captures hardware keys; Shift+Tab returns to editing", async () => {
  const app = await controlled();
  await app.press("id:remote-live");
  for (const [stroke, result] of [
    ["a", "文本 a"], ["shift+b", "文本 B"], ["shift+1", "文本 !"],
    ["left", "按键 ArrowLeft"], ["up", "按键 ArrowUp"], ["down", "按键 ArrowDown"], ["right", "按键 ArrowRight"],
    ["backspace", "按键 Backspace"], ["ctrl+c", "按键 Ctrl+C"], ["tab", "按键 Tab"],
    ["escape", "按键 Escape"], ["enter", "按键 Enter"], ["home", "按键 Home"], ["ctrl+d", "按键 Ctrl+D"],
  ]) {
    await app.keyboard.press(stroke);
    expect(app.texts()).toContain(`收到 ${result}`);
  }
  await app.keyboard.press("ctrl+shift+t");
  await app.keyboard.press("shift+tab");
  await app.keyboard.press("x");
  expect(app.value("id:remote-input")).toBe("x");
  expect(app.shows("收到 按键 Ctrl+D")).toBe(true);
  await app.keyboard.press("enter");
  expect(app.shows("收到 整行 x")).toBe(true);
});

test("loss of operate permission or connection destroys live capture and unsent drafts", async () => {
  const app = await controlled();
  for (const action of ["撤回操作", "模拟掉线"]) {
    await app.type("id:remote-input", "未发送");
    await app.press("id:remote-live");
    await app.keyboard.press("ctrl+c");
    expect(app.shows("收到 按键 Ctrl+C")).toBe(true);
    await app.press(action);
    expect(app.shows("id:remote-live")).toBe(false);
    expect(app.shows("id:remote-input")).toBe(false);
    expect(app.shows("Ctrl+C")).toBe(false);
    await app.keyboard.press("a");
    if (action === "模拟掉线") await app.press("连接终端");
    await app.press("允许操作");
    await app.press("申请控制");
    expect(app.shows("id:remote-live")).toBe(false);
    await app.press("授予控制");
    await app.keyboard.press("b");
    expect(app.shows("收到 按键 Ctrl+C")).toBe(true);
    expect(app.shows("实时输入")).toBe(true);
    expect(app.value("id:remote-input")).toBe("");
  }
});
