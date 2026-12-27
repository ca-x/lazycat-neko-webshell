import { expect, open, test } from "nsh/test";

const entry = "./src/desktop/Settings.fixture.tsx";
const desktop = { platform: "linux", width: 980, height: 650, reducedMotion: true } as const;

test("searching the shared theme catalog changes the VT palette independently of window appearance", async () => {
  const app = await open(entry, desktop);
  await app.waitFor("catppuccin-mocha #1e1e2e 256");
  await app.press("设置");
  await app.press("深色");
  await app.press("Maple Mono");
  await app.press("label:增大字号");
  expect(app.texts()).toContain("15 pt");
  await app.press("id:theme-picker");
  await app.type("id:theme-query", "Xuanmo");
  await app.press("Inkstone Xuanmo");
  await app.keyboard.press("escape");
  await app.waitFor("inkstone-xuanmo #14131a 256");
  expect(app.texts()).toContain("dark maple 15 pt");
  const saved = app.storage();
  expect(saved["desktop.terminal.theme"]).toBe("inkstone-xuanmo");
  const restored = await open(entry, { ...desktop, storage: saved });
  await restored.waitFor("dark maple 15 pt");
  await restored.waitFor("inkstone-xuanmo #14131a 256");
});

test("missing theme and invalid preferences keep a usable default; zoom is bounded and resettable", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 460, storage: {
    "desktop.terminal.theme": "not-in-catalog", "desktop.appearance": "broken", "desktop.terminal.fontSize": "-3",
  } });
  await app.waitFor("catppuccin-mocha #1e1e2e 256");
  expect(app.texts()).toContain("system hack 14 pt");
  for (let i = 0; i < 7; i++) await app.keyboard.press("ctrl+-");
  expect(app.texts()).toContain("system hack 8 pt");
  await app.press("设置");
  expect(app.layout("id:theme-picker")?.clipped).toBe(false);
  await app.press("还原");
  await app.keyboard.press("ctrl+=");
  expect(app.texts()).toContain("14 pt");
  await app.press("浅色");
  await app.keyboard.press("escape");
  expect(app.texts()).toContain("light hack 14 pt");
  await app.keyboard.press("ctrl+=");
  expect(app.texts()).toContain("light hack 15 pt");
  await app.keyboard.press("ctrl+0");
  expect(app.texts()).toContain("light hack 14 pt");
});
