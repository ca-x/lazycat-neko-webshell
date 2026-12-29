import { type App, expect, open, test } from "nsh/test";

const entry = "./src/desktop/tools/AiChat.fixture.tsx";
const desktop = { platform: "linux", width: 940, height: 760, reducedMotion: true, clock: { time: 1700000000000 }, network: {} } as const;
const storage = { "desktop.tools.ai-chat.profile": JSON.stringify({ provider: "openai", baseUrl: "http://127.0.0.1:11434/v1", model: "demo" }) };
const tick = (app: App) => app.clock!.fastForward(220);
const close = (app: App) => app.press("label:关闭工具");
const recording = { value: { id: 1, status: "recording" } };
const complete = { value: { id: 1, status: "complete", text: "请解释一下" } };
const catalog = (language?: string) => ({ value: {
  active: language ? { modelId: "zh", language } : null,
  models: [
    { id: "zh", languages: ["zh-Hans", "zh-Hant"], bytes: 31457280, compressedBytes: 20971520 },
    { id: "ko", languages: ["ko"], bytes: 30485760, compressedBytes: 16777216 },
  ],
} });

test("TinyASR is opt-in: normal AI conversations never touch speech or the model catalog", async () => {
  const app = await open(entry, { ...desktop, storage });
  await app.waitFor("id:ai-message");
  expect(app.shows("id:voice-start")).toBe(false);
  await close(app);
  expect(app.texts()).toContain("调用 无");
});

test("TinyASR Linux: explicit finish appends to the current editable draft without submitting it", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { voice: true, voiceSteps: [
    recording, { value: { id: 1, status: "decoding" } }, complete,
  ] } } });
  await app.waitFor("id:voice-start");
  await app.type("id:ai-message", "原文");
  await app.press("id:voice-start");
  await app.waitFor("id:voice-finish");
  for (const name of ["引用选区", "发送", "清空对话"]) expect(app.enabled(name)).toBe(false);
  await app.submit("id:ai-message");
  await app.press("id:voice-finish");
  await tick(app);
  expect(app.texts()).toContain("正在本机识别…");
  await tick(app);
  expect(app.value("id:ai-message")).toBe("原文\n请解释一下");
  expect(app.enabled("发送")).toBe(true);
  await close(app);
  expect(app.texts()).toContain("调用 record / finish 1 / state 1");
  expect(app.storage()).toEqual(storage);
  expect(app.requests()).toEqual([]);
});

test("TinyASR macOS: closing, switching tools and cancelling retire late handles and transcripts", async () => {
  const app = await open(entry, { ...desktop, platform: "macos", storage, host: { params: { voice: true, voiceSteps: [
    { ...recording, delay: 500 }, recording, { ...complete, delay: 500 }, catalog(), recording,
  ] } } });
  await app.waitFor("id:voice-start");
  await app.type("id:ai-message", "保留");
  await app.press("id:voice-start");
  await close(app);
  await app.clock!.fastForward(600);
  expect(app.texts()).toContain("调用 record / cancel 1");
  await app.press("打开 AI");
  await app.press("id:voice-start");
  await tick(app);
  await app.press("离线听写");
  await app.waitFor("id:voice-pack");
  await app.clock!.fastForward(600);
  await app.press("AI 对话");
  expect(app.value("id:ai-message")).toBe("保留");
  await app.press("id:voice-start");
  await app.press("id:voice-cancel");
  await tick(app);
  expect(app.enabled("发送")).toBe(true);
  await close(app);
  expect(app.texts()).toContain("调用 record / cancel 1 / record / state 1 / cancel 1 / status / record / cancel 1");
});

test("TinyASR Windows: recover from missing model and denied capture; disable discards a pending reply", async () => {
  const app = await open(entry, { ...desktop, platform: "windows", storage, host: { params: { voice: true, voiceSteps: [
    {}, recording, { value: { id: 1, status: "failed", error: "microphone" } }, recording, { ...complete, delay: 500 },
  ] } } });
  await app.waitFor("id:voice-start");
  await app.press("id:voice-start");
  expect(app.texts().some(t => t.includes("安装语言包"))).toBe(true);
  await app.press("id:voice-start");
  await tick(app);
  expect(app.texts()).toContain("无法录音，请检查默认麦克风和系统录音权限。");
  await app.press("id:voice-start");
  await tick(app);
  await app.host.send("disableVoice", true);
  await app.clock!.fastForward(600);
  await app.waitFor("id:ai-message");
  expect(app.shows("id:voice-start")).toBe(false);
  expect(app.value("id:ai-message")).toBe("");
});

test("TinyASR: search packs, cancel download, import, change language and confirm removal", async () => {
  const app = await open(entry, { ...desktop, host: { params: { voiceOnly: true, voiceSteps: [
    catalog(), { value: { id: 1, status: "downloading" } }, { value: { status: "idle" } },
    { value: { id: 2, status: "installing" } }, { value: { id: 2, status: "complete" } }, catalog("zh-Hans"),
    { value: { status: "complete" } }, catalog("zh-Hant"), { value: { id: 3, status: "removing" } },
    { value: { id: 3, status: "complete" } }, catalog(),
  ] } } });
  await app.waitFor("id:voice-pack");
  await app.press("id:voice-pack");
  await app.type("id:voice-search", "韩");
  await app.press("韩语 · ko");
  await app.press("下载 16.0 MiB");
  expect(app.enabled("从本机导入")).toBe(false);
  await app.press("取消下载");
  await app.press("从本机导入");
  await app.press("从本机导入");
  await tick(app);
  await app.waitFor("id:voice-language");
  await app.press("id:voice-language");
  await app.press("繁体中文");
  await app.waitFor("TinyASR · 当前使用繁体中文");
  await app.press("移除");
  await app.press("取消");
  await app.press("移除");
  await app.press("确认移除");
  await tick(app);
  expect(app.texts()).toContain("TinyASR · 尚未安装语言包");
  await close(app);
  expect(app.texts()).toContain("调用 status / download ko / cancel 1 / import / import / state 2 / status / language zh zh-Hant / status / remove / state 3 / status");
  expect(app.requests()).toEqual([]);
});

test("TinyASR: four enabled tools on a compact desktop keep model controls reachable", async () => {
  const app = await open(entry, { ...desktop, width: 320, height: 460, colorScheme: "dark", host: { params: {
    allTools: true, voiceSteps: [catalog("zh-Hans")],
  } } });
  await app.waitFor("label:工具切换");
  await app.press("label:工具切换");
  await app.press("离线听写");
  await app.waitFor("id:voice-language");
  expect(app.layout("id:voice-language")?.clipped).toBe(false);
  await app.scroll("id:tools-content", 600);
  for (const field of ["id:voice-pack", "重新下载 20.0 MiB", "从本机导入"]) expect(app.layout(field)?.clipped).toBe(false);
});
