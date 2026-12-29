import { type App, expect, open, test } from "nsh/test";
import { parsePort, readProfiles, storageKey, validTarget } from "./src/desktop/ssh/profiles";

const entry = "./src/desktop/ssh/Ssh.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true, network: {} } as const;
const dev = { name: "开发机", target: "build_box-2", port: 0 };
const ops = { name: "运维", target: "ops@2001:db8::1", port: 2222 };

async function select(app: App, name: string) {
  await app.press("id:ssh-picker");
  await app.press(name);
}

test("create and edit local metadata; only an explicit connect calls the parent", async () => {
  const app = await open(entry, desktop);
  await app.press("打开 SSH");
  await app.waitFor("还没有 SSH 配置");
  expect(app.enabled("连接")).toBe(false);
  await app.press("label:新建配置");
  for (const label of ["显示名", "目标", "端口（可选）"]) expect(app.texts()).toContain(label);
  expect(app.enabled("保存")).toBe(false);
  await app.type("id:ssh-name", ` ${dev.name} `);
  await app.submit("id:ssh-name");
  await app.type("id:ssh-target", dev.target);
  await app.press("保存");
  await app.waitFor("端口跟随 OpenSSH 配置");
  expect(app.storage()).toEqual({ [storageKey]: JSON.stringify([dev]) });
  await app.press("label:编辑配置");
  expect(app.value("id:ssh-name")).toBe(dev.name);
  expect(app.value("id:ssh-target")).toBe(dev.target);
  expect(app.value("id:ssh-port")).toBe("");
  await app.clear("id:ssh-name");
  await app.type("id:ssh-name", ops.name);
  await app.clear("id:ssh-target");
  await app.paste("id:ssh-target", { text: ops.target });
  await app.submit("id:ssh-target");
  await app.type("id:ssh-port", "2222");
  await app.submit("id:ssh-port");
  await app.waitFor("端口 2222");
  expect(app.storage()).toEqual({ [storageKey]: JSON.stringify([ops]) });
  await app.keyboard.press("escape");
  await app.waitFor("连接 0 关闭 1");

  const restored = await open(entry, { ...desktop, storage: app.storage() });
  await restored.press("打开 SSH");
  await restored.waitFor("id:ssh-picker");
  expect(restored.enabled("连接")).toBe(false);
  await select(restored, ops.name);
  expect(restored.texts()).toContain(ops.target);
  await restored.press("连接");
  await restored.waitFor("连接 1 关闭 0");
  expect(restored.texts()).toContain(JSON.stringify(ops));
  expect(restored.requests()).toEqual([]);
  expect(restored.openedUrls()).toEqual([]);
});

test("invalid drafts, duplicate names and cancellation cannot overwrite a saved host", async () => {
  const storage = { [storageKey]: JSON.stringify([dev, ops]) };
  const app = await open(entry, { ...desktop, storage });
  await app.press("打开 SSH");
  await select(app, dev.name);
  await select(app, ops.name);
  expect(app.texts()).toContain(ops.target);
  await app.press("label:编辑配置");
  for (const target of ["ssh://host", "-V", "a b", " host", "host ", "host;id", "a:b@host"]) {
    await app.clear("id:ssh-target");
    await app.paste("id:ssh-target", { text: target });
    expect(app.enabled("保存")).toBe(false);
  }
  await app.clear("id:ssh-target");
  await app.type("id:ssh-target", "user@host");
  expect(app.enabled("保存")).toBe(true);
  await app.clear("id:ssh-port");
  await app.type("id:ssh-port", "65536");
  await app.submit("id:ssh-port");
  expect(app.enabled("保存")).toBe(false);
  await app.clear("id:ssh-port");
  await app.clear("id:ssh-name");
  await app.type("id:ssh-name", dev.name);
  expect(app.texts()).toContain("此显示名已使用。");
  expect(app.enabled("保存")).toBe(false);
  await app.press("取消");
  expect(app.texts()).toContain(ops.target);
  expect(app.storage()).toEqual(storage);
  await app.keyboard.press("escape");
  await app.waitFor("连接 0 关闭 1");
  await app.press("打开 SSH");
  expect(app.enabled("连接")).toBe(false);
});

test("narrow dark window keeps actions reachable and requires confirmation to delete", async () => {
  const storage = { [storageKey]: JSON.stringify([dev, ops]) };
  const app = await open(entry, { ...desktop, width: 320, height: 460, colorScheme: "dark", storage,
    clock: { time: 1700000000000 } });
  await app.press("打开 SSH");
  await select(app, dev.name);
  for (const action of ["id:ssh-picker", "label:新建配置", "label:编辑配置", "label:删除配置", "连接"]) {
    expect(app.layout(action)?.clipped).toBe(false);
  }
  await app.press("label:编辑配置");
  await app.setViewport(320, 220);
  expect(app.layout("id:ssh-name")?.clipped).toBe(false);
  await app.scroll("id:ssh-form", 500);
  for (const action of ["id:ssh-port", "保存", "取消"]) expect(app.layout(action)?.clipped).toBe(false);
  await app.press("取消");
  await app.press("label:删除配置");
  await app.waitFor("删除本机配置？");
  expect(app.layout("删除")?.clipped).toBe(false);
  expect(app.layout("取消")?.clipped).toBe(false);
  await app.press("取消");
  expect(app.shows("删除本机配置？")).toBe(false);
  expect(app.storage()).toEqual(storage);
  // nsh-longbridge treats two trigger presses within 50ms as one.
  await app.clock!.fastForward(100);
  await app.press("label:删除配置");
  await app.waitFor("删除本机配置？");
  await app.press("删除");
  await app.waitUntil(() => app.storage()[storageKey] === JSON.stringify([ops]));
  expect(app.enabled("连接")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitFor("连接 0 关闭 1");
});

test("hover names the icon controls and Escape dismisses only the active dialog", async () => {
  const storage = { [storageKey]: JSON.stringify([dev, ops]) };
  const app = await open(entry, { ...desktop, platform: "windows", storage, reducedMotion: false,
    clock: { time: 1700000000000 } });
  await app.press("打开 SSH");
  await select(app, ops.name);
  await app.hover("label:编辑配置");
  await app.waitFor("text:编辑配置");
  await app.press("label:删除配置");
  await app.waitFor("删除本机配置？");
  expect(app.texts()).toContain(`将移除「${ops.name}」，不会更改系统 OpenSSH 配置。`);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("删除本机配置？"));
  expect(app.texts()).toContain(ops.target);
  expect(app.storage()).toEqual(storage);
  await app.keyboard.press("escape");
  await app.waitFor("连接 0 关闭 1");
  expect(app.requests()).toEqual([]);
});

test("untrusted Storage cannot introduce options or extra fields", async () => {
  expect(readProfiles("{")).toEqual({ profiles: [], skipped: true });
  const storage = { [storageKey]: JSON.stringify([
    { ...dev, extra: "ignored" }, { ...ops, name: dev.name }, { ...ops, target: "-p123" }, { ...ops, port: -1 }, null,
  ]) };
  const app = await open(entry, { ...desktop, storage });
  await app.press("打开 SSH");
  await app.waitFor("已跳过无效或重名的配置，下次保存时将移除。");
  await select(app, dev.name);
  await app.press("连接");
  expect(app.texts()).toContain(JSON.stringify(dev));
  expect(app.storage()).toEqual(storage);
});

test("storage failures allow a read retry and leave unsaved edits in the editor", async () => {
  let reads = 0;
  const app = await open(entry, { ...desktop, modules: { nsh: {
    "Storage.getItem": () => {
      if (++reads === 1) throw new Error("unavailable");
      return JSON.stringify([dev]);
    },
    "Storage.setItem": () => { throw new Error("quota"); },
  } } });
  await app.press("打开 SSH");
  await app.waitFor("重新读取");
  await app.press("重新读取");
  await app.waitFor("id:ssh-picker");
  await select(app, dev.name);
  await app.press("label:编辑配置");
  await app.type("id:ssh-port", "22");
  await app.press("保存");
  await app.waitFor("未能保存更改，请检查本机存储后重试。");
  expect(app.value("id:ssh-port")).toBe("22");
  expect(app.enabled("保存")).toBe(true);
  await app.press("取消");
  expect(app.texts()).toContain("端口跟随 OpenSSH 配置");
});

test("searching a long list on a narrow screen never connects on Return", async () => {
  const long = { name: "开发节点", target: `ops@${"a".repeat(63)}.example.com`, port: 22 };
  const list = Array.from({ length: 6 }, (_, i) => ({ ...dev, name: `dev-${i}` }));
  const app = await open(entry, { ...desktop, width: 320, height: 480, fontScale: 1.25,
    storage: { [storageKey]: JSON.stringify([...list, long]) } });
  await app.press("打开 SSH");
  await app.press("id:ssh-picker");
  await app.type("id:ssh-search", "节点");
  await app.keyboard.press("enter");
  await app.waitFor("id:ssh-destination");
  expect(app.texts()).toContain(long.target);
  expect(app.layout("id:ssh-destination")?.clipped).toBe(false);
  expect(app.layout("连接")?.clipped).toBe(false);
  await app.keyboard.press("escape");
  await app.waitFor("连接 0 关闭 1");
});

test("the editor accepts only one OpenSSH destination and a decimal port or blank", () => {
  for (const target of ["dev", "a.b@host-2.example", "192.0.2.1", "ops@192.0.2.1", "::1", "::", ops.target,
    "::ffff:192.0.2.1", "1:2:3:4:5:6:7:8"]) expect(validTarget(target)).toBe(true);
  for (const target of ["", "--", "-oProxyCommand=cmd", "-a@host", "a@-b", "host ", "host\n", "h\u00a0t", "a\0b",
    "ssh://host", "user:password@host", "user@@host", "@host", "user@", "a..b", "h/ome", "h|t", "h&b", "h*",
    "$(id)", "a%h", "host:22", "1.2.3", "256.1.2.3", "01.2.3.4", "[::1]", "fe80::1%lo", ":::", "1::2::3",
    "a:b", "1:2:3:4:5:6:7:8:9", "::ffff:999.1.2.3", "a".repeat(64)]) expect(validTarget(target)).toBe(false);
  expect(parsePort("")).toBe(0);
  expect(parsePort("1")).toBe(1);
  expect(parsePort("65535")).toBe(65535);
  for (const port of ["0", "65536", "-1", "+1", " 22", "22 ", "2.2", "2e2", "0xff"]) expect(parsePort(port)).toBe(undefined);
});
