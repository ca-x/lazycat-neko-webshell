import { type App, expect, open, test } from "nsh/test";

const tools = "./src/desktop/tools/Files.fixture.tsx";
const remote = "./src/desktop/Remote.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 660, reducedMotion: true, clock: { time: 1700000000000 } } as const;
async function finish(app: App, outcome: string) {
  await app.host.send("finish", outcome);
  await app.clock!.fastForward(160);
}
async function controlled() {
  const app = await open(remote, desktop);
  await app.press("测试操作");
  await app.paste("id:pair-code", { text: "a".repeat(43) });
  await app.press("发起配对");
  await app.press("确认双方指纹");
  await app.press("连接终端");
  await app.press("允许操作");
  await app.press("申请控制");
  expect(app.shows("label:上传文件")).toBe(false);
  await app.press("授予控制");
  expect(app.shows("label:上传文件")).toBe(false);
  await app.press("label:查看上传条件");
  expect(app.shows("选择文件")).toBe(false);
  expect(app.texts().some(text => text.includes("控制权不包含文件上传"))).toBe(true);
  await app.host.send("uploadOffered", true);
  expect(app.texts().some(text => text.includes("控制权不包含文件上传"))).toBe(false);
  await app.type("id:remote-input", "cat");
  await app.press("label:上传文件");
  expect(app.shows("浏览远端")).toBe(false);
  await app.press("选择文件");
  expect(app.shows("浏览目录")).toBe(false);
  await app.press("上传");
  return app;
}

test("local references do not upload, and consume just this ticket on explicit insert", async () => {
  const app = await open(tools, { ...desktop, platform: "windows", host: { params: { local: true } } });
  await app.waitFor("选择文件");
  expect(app.shows("浏览远端")).toBe(false);
  await app.press("选择文件");
  expect(app.shows("本机路径")).toBe(true);
  expect(app.shows("上传")).toBe(false);
  expect(app.texts()).toContain("C:\\docs\\蓝 图.txt");
  await app.press("插入路径");
  await app.waitFor("操作 insert 1");
});

test("SSH: cancel and reselect, then wait for commit before using the absolute target path", async () => {
  const app = await open(tools, { ...desktop, platform: "macos" });
  await app.waitFor("选择文件");
  await app.press("选择文件");
  await app.press("上传");
  await app.press("取消上传");
  await app.press("选择文件");
  await app.type("label:远端目录", "/srv/work");
  await app.press("上传");
  expect(app.shows("远端已接收 512 B · 50%")).toBe(true);
  await finish(app, "received");
  expect(app.shows("正在等待远端确认保存…")).toBe(true);
  expect(app.shows("插入路径")).toBe(false);
  await finish(app, "done");
  expect(app.texts()).toContain("/srv/work/蓝 图.txt");
  await app.press("插入路径");
  await app.waitFor("操作 insert 2");
});

test("on failure an SSH terminal never falls back to inserting a local path", async () => {
  const app = await open(tools, desktop);
  await app.waitFor("选择文件");
  await app.press("选择文件");
  await app.press("上传");
  await finish(app, "fail");
  expect(app.shows("远端已存在同名文件")).toBe(true);
  expect(app.shows("插入路径")).toBe(false);
  expect(app.shows("复制路径")).toBe(false);
});

test("direct control: only an explicit click adds a committed remote path, without sending the draft", async () => {
  const app = await controlled();
  expect(app.shows("加入输入框")).toBe(false);
  await finish(app, "done");
  await app.waitFor("加入输入框");
  await app.press("加入输入框");
  await app.waitFor("id:remote-input");
  expect(app.value("id:remote-input")).toBe("cat '/home/a/MingUploads/蓝 图.txt'");
  expect(app.texts()).toContain("收到 ");
  expect(app.shows("选择文件")).toBe(false);
});

test("direct control: revocation retires the file panel together with its draft and its upload", async () => {
  const app = await controlled();
  await app.host.send("revoke", "now");
  await finish(app, "done");
  expect(app.shows("加入输入框")).toBe(false);
  expect(app.shows("id:remote-input")).toBe(false);
  expect(app.shows("label:上传文件")).toBe(false);
  await app.waitFor("cancel 1");
});

test("SSH: choosing an upload directory keeps the original selection, and submit uses the chosen path", async () => {
  const app = await open(tools, desktop);
  await app.press("选择文件");
  await app.press("浏览目录");
  expect(app.shows("label:选择 蓝 图.txt")).toBe(false);
  await app.press("label:打开 项目");
  await app.waitFor("没有可打开的子目录");
  await app.press("使用此目录");
  expect(app.value("label:远端目录")).toBe("/home/b/项目");
  expect(app.texts()).toContain("蓝 图.txt · 1.0 KiB");
  await app.press("上传");
  await finish(app, "done");
  expect(app.texts()).toContain("/home/b/项目/蓝 图.txt");
});

test("SSH: navigation, filtering and paging never select a file on behalf of the user", async () => {
  const app = await open(tools, { ...desktop, width: 390, height: 680 });
  await app.press("浏览远端");
  await app.press("label:打开 项目");
  await app.waitFor("没有可显示的文件或目录");
  await app.press("label:上一级");
  await app.press("label:选择 large");
  await app.waitFor("超过 64 MiB，只能引用远端路径。");
  await app.press("label:下一页");
  expect(app.shows("引用路径")).toBe(false);
  await app.press("label:选择 log-5");
  await app.type("label:筛选文件", "蓝");
  expect(app.shows("下载到本机")).toBe(false);
  await app.press("label:选择 蓝 图.txt");
  await app.press("引用路径");
  await app.waitFor("将插入 '/home/b/蓝 图.txt'");
  await app.press("插入路径");
  await app.waitFor("操作 insert 1");
});

test("SSH: setting a directory does not replace an existing remote path or upload a file", async () => {
  const app = await open(tools, desktop);
  await app.press("浏览远端");
  await app.press("label:选择 蓝 图.txt");
  await app.press("引用路径");
  await app.press("浏览远端");
  await app.press("label:打开 项目");
  await app.press("设为上传目录");
  await app.waitFor("上传目录：/home/b/项目");
  expect(app.texts()).toContain("将插入 '/home/b/蓝 图.txt'");
  await app.press("重新选择");
  expect(app.value("label:远端目录")).toBe("/home/b/项目");
  expect(app.shows("上传")).toBe(true);
});

test("SSH: a download can be stopped and retried, and never becomes a terminal argument", async () => {
  const app = await open(tools, { ...desktop, platform: "windows" });
  for (const stop of [true, false]) {
    await app.press("浏览远端");
    await app.press("label:选择 蓝 图.txt");
    await app.press("下载到本机");
    await app.waitFor("已下载 512 B · 50%");
    expect(app.shows("插入路径")).toBe(false);
    if (stop) await app.press("取消下载");
  }
  await finish(app, "done");
  await app.waitFor("已保存到本机 · 蓝 图.txt");
  expect(app.shows("插入路径")).toBe(false);
  expect(app.shows("复制路径")).toBe(false);
});

test("SSH: editing the address removes stale file actions, errors allow recovery and closing cancels a listing", async () => {
  const app = await open(tools, { ...desktop, platform: "macos" });
  await app.press("浏览远端");
  await app.press("label:选择 蓝 图.txt");
  await app.clear("label:目录地址");
  await app.type("label:目录地址", "/home/b");
  expect(app.shows("下载到本机")).toBe(false);
  await app.clear("label:目录地址");
  await app.type("label:目录地址", "/missing");
  expect(app.shows("引用路径")).toBe(false);
  await app.press("前往");
  await app.waitFor("没有此目录");
  await app.press("label:登录目录");
  await app.clear("label:目录地址");
  await app.type("label:目录地址", "/slow");
  await app.press("前往");
  await app.waitFor("正在读取远端目录…");
  await app.press("返回");
  await app.waitFor("操作 cancel list-4");
  await app.waitFor("选择文件");
});

const multi = { ...desktop, host: { params: { multi: true } } } as const;

test("local multi-pick quotes each argument in picker order without any transfer", async () => {
  const app = await open(tools, { ...desktop, platform: "windows", host: { params: { multi: true, local: true } } });
  await app.press("选择文件");
  await app.waitFor("3 个路径 · 按选择顺序");
  expect(app.texts()).toContain("将插入 'C:\\docs\\蓝 图.txt' 'C:\\docs\\a.txt' 'C:\\docs\\z.log'");
  expect(app.shows("上传")).toBe(false);
  expect(app.shows("新建目录")).toBe(false);
  await app.press("插入路径");
  await app.waitFor("操作 insert 1");
});

test("SSH: ordered queue advances only after commit and a failure leaves later files stopped", async () => {
  const app = await open(tools, multi);
  await app.press("选择文件");
  await app.waitFor("已选 3 个文件 · 按顺序上传");
  await app.press("上传");
  await finish(app, "received");
  await app.waitFor("正在等待远端确认保存…");
  expect(app.shows("2 · 等待")).toBe(true);
  await finish(app, "done");
  await app.waitFor("第 2 / 3 个文件");
  expect(app.shows("插入路径")).toBe(false);
  expect(app.texts()).toContain("/home/b/蓝 图.txt");
  await finish(app, "fail");
  await app.waitFor("队列已停止 · 已保存 1 个文件");
  expect(app.shows("2 · 失败")).toBe(true);
  expect(app.shows("3 · 已停止")).toBe(true);
  expect(app.shows("插入路径")).toBe(false);
  expect(app.shows("复制路径")).toBe(false);
});

test("SSH: text preview is explicit, bounded, cancellable, and restores selection without inserting", async () => {
  const app = await open(tools, { ...desktop, width: 390, height: 680 });
  await app.press("浏览远端");
  await app.press("label:选择 large");
  expect(app.shows("预览文本")).toBe(false);
  await app.press("label:选择 large");
  await app.press("label:选择 蓝 图.txt");
  expect(app.shows("id:file-preview")).toBe(false);
  await app.press("预览文本");
  await app.waitFor("这是只读文本 $(echo hello)");
  expect(app.shows("引用路径")).toBe(false);
  await app.press("返回列表");
  await app.waitFor("引用路径");
  await app.press("label:选择 蓝 图.txt");
  await app.press("label:选择 log-0");
  await app.press("预览文本");
  await app.waitFor("仅支持预览不含控制字符的 UTF-8 文本");
  expect(app.shows("id:file-preview")).toBe(false);
  await app.press("返回列表");
  await app.press("label:选择 log-0");
  await app.press("label:选择 log-1");
  await app.press("预览文本");
  await app.waitFor("正在读取文本…");
  await app.press("返回列表");
  await app.waitFor("操作 cancel detail-1");
  await app.press("返回");
  expect(app.shows("插入路径")).toBe(false);
});

test("SSH: create one child only, then explicitly open it and upload the same queue", async () => {
  const app = await open(tools, multi);
  await app.press("选择文件");
  await app.press("浏览目录");
  await app.press("新建目录");
  await app.type("label:新目录名", "../other");
  await app.press("创建目录");
  await app.waitFor("请输入有效的单级目录名");
  await app.clear("label:新目录名");
  await app.type("label:新目录名", "项目");
  await app.press("创建目录");
  await app.waitFor("已存在同名文件或目录");
  await app.clear("label:新目录名");
  await app.type("label:新目录名", "new folder");
  await app.press("创建目录");
  await app.waitFor("已创建目录 · new folder");
  expect(app.value("label:目录地址")).toBe("/home/b");
  await app.press("label:打开 new folder");
  await app.press("使用此目录");
  await app.waitFor("已选 3 个文件 · 按顺序上传");
  await app.press("上传");
  for (let i = 0; i < 3; i++) await finish(app, "done");
  await app.waitFor("将插入 '/home/b/new folder/蓝 图.txt' '/home/b/new folder/a.txt' '/home/b/new folder/z.log'");
});

test("SSH: reference a canonical directory or several listed files in click order", async () => {
  const app = await open(tools, desktop);
  await app.press("浏览远端");
  await app.press("label:打开 项目");
  await app.press("引用目录");
  await app.waitFor("将插入 '/home/b/项目'");
  await app.press("浏览远端");
  await app.press("label:上一级");
  await app.press("label:选择 log-1");
  await app.press("label:选择 蓝 图.txt");
  expect(app.shows("预览文本")).toBe(false);
  await app.press("引用路径");
  await app.waitFor("将插入 '/home/b/log-1' '/home/b/蓝 图.txt'");
});

test("SSH: multi-download saves in selection order without exposing terminal arguments", async () => {
  const app = await open(tools, desktop);
  await app.press("浏览远端");
  await app.press("label:选择 log-1");
  await app.press("label:选择 蓝 图.txt");
  await app.press("下载到本机");
  await app.waitFor("第 1 / 2 个文件");
  await finish(app, "done");
  await app.waitFor("第 2 / 2 个文件");
  await finish(app, "done");
  await app.waitFor("已保存到本机 · log-1、蓝 图.txt");
  expect(app.shows("插入路径")).toBe(false);
  expect(app.shows("复制路径")).toBe(false);
});

test("SSH: keeping a selection across pages is opt-in and does not survive an address edit", async () => {
  const app = await open(tools, desktop);
  await app.press("浏览远端");
  await app.press("label:选择 蓝 图.txt");
  await app.press("跨页多选");
  await app.press("label:下一页");
  await app.press("label:选择 log-5");
  await app.waitFor("已选 2 个文件 · 按选择顺序");
  expect(app.shows("预览文本")).toBe(false);
  await app.press("label:上一页");
  await app.clear("label:目录地址");
  await app.type("label:目录地址", "/home/b");
  expect(app.shows("引用路径")).toBe(false);
  expect(app.shows("下载到本机")).toBe(false);
});
