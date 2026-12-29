import { type App, expect, open, test } from "nsh/test";

const entry = "../../src/plugins/white_noise/desktop/WhiteNoise.fixture.tsx";
const desktop = { platform: "linux", width: 396, height: 700, reducedMotion: true,
  clock: { time: 1700000000000 }, network: {} } as const;
const settings = { kind: "white", volume: 25, minutes: 25 };
const idle = { ...settings, status: "idle", remainingMs: null, error: null };
const playing = { ...idle, status: "playing", remainingMs: 1_500_000 };
const toggle = "id:switch-white-noise";
const host = (steps: { value?: object; delay?: number }[], enabled = true) => ({
  params: { steps, enabled },
});
function log(app: App): { name: string; data: unknown }[] {
  return JSON.parse(app.texts().find(text => text.startsWith("调用 "))!.slice(3));
}
const calls = (app: App) => log(app).filter(item => item.name === "invoke").map(item => item.data);
const call = (action: string, payload = {}) => ({ plugin: "white-noise", action, payload });

test("WhiteNoise Linux: enabling and changing settings never starts playback", async () => {
  const pink = { ...settings, kind: "pink" };
  const muted = { ...pink, volume: 0 };
  const untimed = { ...muted, minutes: 0 };
  const app = await open(entry, { ...desktop, host: host([
    { value: idle }, { value: { ...idle, ...pink } }, { value: { ...idle, ...muted } },
    { value: { ...idle, ...untimed } }, { value: { ...idle, ...untimed, status: "playing" } },
    { value: { ...idle, ...untimed } },
  ], false) });
  expect(calls(app)).toEqual([]);
  await app.press(toggle);
  await app.waitFor("未播放");
  await app.press("粉红噪声");
  await app.drag("label:音量", { x: -500 });
  expect(app.texts()).toContain("0%");
  await app.press("id:noise-timer");
  await app.press("不定时");
  expect(calls(app)).toEqual([call("state"), call("update", pink), call("update", muted), call("update", untimed)]);
  await app.press("播放");
  expect(app.texts()).toContain("播放中 · 不定时");
  await app.press("停止播放");
  expect(app.texts()).toContain("未播放");
  expect(calls(app).slice(-2)).toEqual([call("start", untimed), call("stop")]);
  expect(app.requests()).toEqual([]);
});

test("WhiteNoise macOS: only native state confirms playback and timed stop across panel dismissal", async () => {
  const app = await open(entry, { ...desktop, platform: "macos", colorScheme: "dark", width: 320, host: host([
    { value: idle }, { value: { ...idle, status: "starting" } }, { value: playing },
    { value: { ...playing, remainingMs: 500 } }, { value: { ...idle, status: "elapsed" } },
  ]) });
  await app.press("播放");
  expect(app.texts()).toContain("正在打开音频输出…");
  await app.clock!.fastForward(210);
  expect(app.texts()).toContain("播放中 · 25:00 后停止");
  expect(app.layout("id:noise-volume")?.clipped).toBe(false);
  await app.host.send("visible", false);
  await app.clock!.fastForward(1_499_500);
  expect(calls(app)).toEqual([call("state"), call("start", settings), call("state")]);
  await app.host.send("visible", true);
  expect(app.texts()).toContain("播放中 · 00:01 后停止");
  await app.clock!.fastForward(1010);
  expect(app.texts()).toContain("已按时停止");
  expect(app.enabled("播放")).toBe(true);
  expect(calls(app).slice(-2)).toEqual([call("state"), call("state")]);
});

test("WhiteNoise Windows: disable retires a pending play and cannot revive it on re-enable", async () => {
  const app = await open(entry, { ...desktop, platform: "windows", host: host([
    { value: idle }, { value: playing, delay: 300 }, { value: idle },
  ]) });
  await app.press("播放");
  await app.press(toggle);
  expect(app.shows("停止播放")).toBe(false);
  await app.press(toggle);
  await app.clock!.fastForward(2000);
  expect(app.texts()).toContain("未播放");
  expect(calls(app)).toEqual([call("state"), call("start", settings), call("state")]);
  expect(log(app).filter(item => item.name === "configure").map(item => item.data))
    .toEqual([["white-noise"], [], ["white-noise"]]);
});

test("WhiteNoise: recover from unavailable output, unsupported format and ambiguous replies without replay", async () => {
  const app = await open(entry, { ...desktop, host: host([
    { value: idle }, { value: { ...idle, status: "failed", error: "output" } },
    { value: { ...idle, status: "failed", error: "format" } }, {},
    { value: { ...playing, volume: 101 } }, { value: idle },
  ]) });
  await app.press("播放");
  expect(app.texts()).toContain("无法播放，请检查本机默认输出设备后重试。");
  await app.press("播放");
  expect(app.texts()).toContain("不支持当前音频格式，请更换默认输出设备。");
  await app.press("播放");
  await app.press("重新读取");
  expect(app.texts()).toContain("无法确认播放状态，请重新读取或停止播放。");
  await app.press("停止播放");
  expect(app.texts()).toContain("未播放");
  expect(calls(app).slice(-2)).toEqual([call("state"), call("stop")]);
});
