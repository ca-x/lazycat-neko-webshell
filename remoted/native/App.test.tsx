import { expect, open, test } from "nsh/test";

test("the replay view labels the shared layout and never asks for input", async () => {
  const app = await open("./App.tsx");
  await app.waitFor("进入全屏程序");
  expect(app.texts()).toContain("本地回放 · 只读");
  expect(app.texts()).toContain("100 列 · 30 行");
  await app.press("进入全屏程序");
  expect(app.texts()).toContain("返回命令行");
  await app.press("返回命令行");
  expect(app.texts()).toContain("进入全屏程序");
});

test("the shared grid survives dark mode, local resizing and keyboard activation", async () => {
  const app = await open("./App.tsx", { platform: "linux", width: 960, height: 640 });
  await app.waitFor("进入全屏程序");
  await app.setViewport(340, 580);
  await app.setColorScheme("dark");
  await app.keyboard.press("Tab");
  await app.keyboard.press("Enter");
  await app.waitFor("返回命令行");
  expect(app.texts()).toContain("100 列 · 30 行");
  await app.setViewport(960, 640);
  await app.setColorScheme("light");
  await app.press("返回命令行");
  expect(app.texts()).toContain("100 列 · 30 行");
});
