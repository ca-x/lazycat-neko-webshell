import { expect, open, test } from "nsh/test";

const entry = "./src/desktop/Protocol.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true } as const;
const title = "允许鸣台唤起小橘终端？";

test("declining a first launch is remembered without registering a handler", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 460, colorScheme: "dark" });
  await app.waitFor(title);
  expect(app.layout("暂不注册")?.clipped).toBe(false);
  await app.keyboard.press("escape");
  expect(app.shows(title)).toBe(false);
  expect(app.texts()).toContain("neoko-terminal:// · 未注册");
  const saved = app.storage();
  expect(saved["desktop.neoko-terminal.asked"]).toBe("1");
  const next = await open(entry, { ...desktop, storage: saved });
  await next.waitFor("注册为默认应用");
  expect(next.shows(title)).toBe(false);
});

test("association and explicit peer approval are independent and reversible", async () => {
  const app = await open(entry, desktop);
  await app.waitFor(title);
  await app.press("设为默认");
  await app.waitFor("修复关联");
  expect(app.shows("信任此版本")).toBe(false);
  await app.press("修复关联");
  await app.press("检查鸣台身份");
  await app.waitFor("信任此版本");
  expect(app.texts()).toContain("/home/鸣台 绿色版/ming");
  await app.press("信任此版本");
  await app.waitFor("鸣台身份已确认");
  await app.press("取消注册");
  await app.waitFor("注册为默认应用");
  await app.press("撤销信任");
  await app.waitFor("信任此版本");
  await app.setViewport(320, 640);
  expect(app.layout("id:ming-sha")?.clipped).toBe(false);
});

test("a received link does not prompt for registration or approve a sender", async () => {
  const app = await open(entry, { ...desktop, storage: { "fixture.launch": "received" } });
  await app.waitFor("注册为默认应用");
  expect(app.shows(title)).toBe(false);
  expect(app.shows("信任此版本")).toBe(false);
  expect(app.texts()).toContain("已收到鸣台设备提示。尚未连接，仍需独立配对。");
});
