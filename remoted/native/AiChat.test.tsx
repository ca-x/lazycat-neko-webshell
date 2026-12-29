import { type App, expect, open, test } from "nsh/test";
import { oversized, request, type Turn } from "../../src/plugins/ai_chat/desktop/protocol";
import { archiveKey, archiveLimit, maxSessions, maxTurns, readArchive, readProfiles } from "../../src/plugins/ai_chat/desktop/records";

const entry = "./src/desktop/tools/AiChat.fixture.tsx";
const desktop = { platform: "linux", width: 940, height: 760, reducedMotion: true, clock: { time: 1700000000000 }, network: {} } as const;
const storageKey = "desktop.tools.ai-chat.profile";
const local = { provider: "openai", baseUrl: "http://127.0.0.1:11434/v1", model: "demo" } as const;
const cloud = { ...local, baseUrl: "https://model.example/v1" };
const storage = { [storageKey]: JSON.stringify(local) };
const start = (id: number) => ({ value: { id, status: "running" } });
const frame = (id: number, text: string, status = "complete") => ({ value: { id, text, status, models: [], error: "" } });
const tick = (app: App) => app.clock!.fastForward(120);
const close = (app: App) => app.press("label:关闭工具");

async function submit(app: App, text: string) {
  await app.waitFor("id:ai-message");
  await app.type("id:ai-message", text);
  await app.submit("id:ai-message");
}

test("AI Chat Linux: remote credentials stay in this window; only confirmed metadata survives", async () => {
  const app = await open(entry, desktop);
  await app.waitFor("id:ai-url");
  expect(app.enabled("测试连接")).toBe(false);
  await app.type("id:ai-url", cloud.baseUrl);
  await app.type("id:ai-model", cloud.model);
  expect(app.enabled("获取模型")).toBe(false);
  await app.type("id:ai-key", "window-only");
  expect(app.enabled("获取模型")).toBe(true);
  expect(app.texts().some(text => text.includes("window-only"))).toBe(false);
  await app.press("记住配置");
  expect(app.storage()).toEqual({});
  await app.press("取消");
  await app.press("记住配置");
  await app.press("确认记住");
  await app.waitFor("已记住服务、地址和模型。");
  expect(app.storage()).toEqual({ [storageKey]: JSON.stringify([{ name: cloud.model, ...cloud }]) });
  await app.press("开始对话");
  await close(app);
  expect(app.texts()).toContain("调用 无");
  expect(app.requests()).toEqual([]);
  const restored = await open(entry, { ...desktop, storage: app.storage() });
  await restored.waitFor("id:ai-url");
  expect(restored.value("id:ai-url")).toBe(cloud.baseUrl);
  expect(restored.value("id:ai-model")).toBe(cloud.model);
  expect(restored.value("id:ai-key")).toBe("");
  expect(restored.enabled("测试连接")).toBe(false);
  await restored.press("忘记配置");
  expect(restored.storage()).toEqual(app.storage());
  await restored.press("确认移除");
  await restored.waitFor("已移除本机保存的配置。");
  expect(restored.storage()).toEqual({});
});

test("AI Chat macOS: fetch models without a model, select, test and stream across closing the dialog", async () => {
  const models = [...Array.from({ length: 511 }, (_, i) => `model-${i}`), "beta"];
  const app = await open(entry, { ...desktop, platform: "macos", colorScheme: "dark", host: { params: { steps: [
    start(1), { value: { ...frame(1, "").value, models } }, start(2), frame(2, ""),
    { ...start(3), input: "你好", history: [] }, frame(3, "片段", "running"), frame(3, "片段完整"),
    { ...start(4), input: "继续", history: [{ user: "你好", assistant: "片段完整" }] }, frame(4, "第二轮"),
  ] } } });
  await app.waitFor("id:ai-url");
  await app.type("id:ai-url", "http://[::1]:8000/v1");
  expect(app.enabled("测试连接")).toBe(false);
  await app.press("获取模型");
  await tick(app);
  await app.press("id:ai-models");
  await app.type("id:ai-query", "bet");
  await app.press("beta");
  expect(app.value("id:ai-model")).toBe("beta");
  await app.press("测试连接");
  await tick(app);
  expect(app.texts()).toContain("连接测试成功");
  await app.press("开始对话");
  await submit(app, "你好");
  await tick(app);
  expect(app.texts()).toContain("片段");
  await close(app);
  await tick(app);
  await app.press("打开 AI");
  expect(app.texts()).toContain("片段完整");
  await app.press("label:复制回复");
  expect(app.clipboard()).toBe("片段完整");
  await submit(app, "继续");
  await tick(app);
  expect(app.texts()).toContain("第二轮");
  await app.press("清空对话");
  expect(app.texts()).toContain("片段完整");
  await app.press("确认清空");
  expect(app.texts()).not.toContain("片段完整");
  await close(app);
  expect(app.texts()).toContain("调用 models / state 1 / cancel 1 / test / state 2 / cancel 2 / chat 0 / state 3 / state 3 / cancel 3 / chat 1 / state 4 / cancel 4");
  expect(app.storage()).toEqual({});
  expect(app.requests()).toEqual([]);
});

test("AI Chat Windows: compact form and composer stay reachable in a 296 pt dialog", async () => {
  const app = await open(entry, { ...desktop, platform: "windows", width: 320, height: 460, colorScheme: "dark" });
  await app.waitFor("id:ai-url");
  for (const field of ["id:ai-config", "id:ai-provider", "id:ai-url"]) expect(app.layout(field)?.clipped).toBe(false);
  await app.type("id:ai-url", "http://localhost:8080/v1");
  await app.scroll("id:tools-content", 600);
  for (const field of ["id:ai-model", "获取模型", "测试连接", "记住配置", "开始对话"]) expect(app.layout(field)?.clipped).toBe(false);
  await app.type("id:ai-model", "demo");
  await app.press("开始对话");
  for (const field of ["id:ai-message", "引用选区", "发送", "清空对话"]) expect(app.layout(field)?.clipped).toBe(false);
  await app.type("id:ai-message", "第一行");
  await app.keyboard.press("shift+enter");
  expect(app.value("id:ai-message")).toBe("第一行\n");
  await app.press("id:ai-config");
  await app.press("id:ai-config");
  expect(app.value("id:ai-message")).toBe("第一行\n");
  await close(app);
  expect(app.texts()).toContain("调用 无");
});

test("AI Chat quotes only on demand, never sends on insert and preserves the draft on errors", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { selections: ["", null, "界".repeat(5461), "error\n  详情"] } } });
  await app.waitFor("id:ai-message");
  await app.type("id:ai-message", "分析");
  for (const hint of ["请先在当前终端选中文字，再回来引用。", "选区超过 16 KiB，请缩小选区。", "引用后消息超过 16 KiB，请缩小选区或缩短草稿。"]) {
    await app.press("引用选区");
    expect(app.texts()).toContain(hint);
    expect(app.value("id:ai-message")).toBe("分析");
  }
  await app.press("引用选区");
  expect(app.value("id:ai-message")).toBe("分析\n> error\n>   详情\n");
  await app.type("id:ai-message", "原因");
  expect(app.value("id:ai-message")).toBe("分析\n> error\n>   详情\n原因");
  const warning = "已加入草稿，请先检查是否包含敏感信息。";
  expect(app.texts()).toContain(warning);
  await app.clear("id:ai-message");
  expect(app.texts()).not.toContain(warning);
  await close(app);
  expect(app.texts()).toContain("调用 quote / quote / quote / quote");
  expect(app.storage()).toEqual(storage);
});

test("AI Chat discards a pending selection when the composer closes", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { selections: ["old"], slowSelection: true } } });
  await app.waitFor("id:ai-message");
  await app.press("引用选区");
  await close(app);
  await app.press("打开 AI");
  await app.clock!.fastForward(700);
  expect(app.value("id:ai-message")).toBe("");
});

test("AI Chat rejects unsafe addresses, accepts literal loopback, and clears credentials when the target changes", async () => {
  const app = await open(entry, desktop);
  await app.waitFor("id:ai-url");
  await app.type("id:ai-model", "demo");
  for (const url of ["http://remote.example/v1", "http://localhost.example/v1", "http://127.1", "https://user:pw@host/v1",
    "https://example/v1?query", "https://example/v1#anchor", "https://example/v1@ignored", "file:///tmp/ignored"]) {
    await app.clear("id:ai-url");
    await app.paste("id:ai-url", { text: url });
    await app.type("id:ai-key", "dummy");
    expect(app.enabled("测试连接")).toBe(false);
    expect(app.enabled("记住配置")).toBe(false);
  }
  await app.clear("id:ai-url");
  await app.type("id:ai-url", local.baseUrl);
  expect(app.value("id:ai-key")).toBe("");
  expect(app.enabled("测试连接")).toBe(true);
  await app.type("id:ai-key", "dummy");
  await app.press("id:ai-provider");
  await app.press("Anthropic");
  expect(app.value("id:ai-key")).toBe("");
  expect(app.value("id:ai-model")).toBe("");
  await close(app);
  expect(app.texts()).toContain("调用 无");
  expect(app.storage()).toEqual({});
});

test("AI Chat bounds input by UTF-8 bytes and keeps only the latest six whole exchanges within the JSON budget", () => {
  const turns: Turn[] = Array.from({ length: 8 }, (_, id) => ({ id, user: String(id), assistant: "回答", status: "complete" }));
  turns.push({ ...turns[0], status: "failed" }, { ...turns[1], status: "stopped" });
  const input = "界".repeat(5461) + "!";
  expect(oversized(input)).toBe(false);
  expect(oversized(input + "!")).toBe(true);
  expect(request("chat", local, "", input + "!", turns)).toBe(undefined);
  expect(request("chat", local, "", "\u0000".repeat(16384), turns)).toBe(undefined);
  const payload = request("chat", local, "", input, turns);
  expect(payload?.history?.map(pair => pair.user)).toEqual(["2", "3", "4", "5", "6", "7"]);
  turns[7].assistant = "界".repeat(21333);
  turns[6].assistant = '"'.repeat(10000); // JSON escaping doubles the size of this reply.
  const trimmed = request("chat", local, "", input, turns);
  expect(trimmed?.history?.map(pair => pair.user)).toEqual(["7"]);
  expect(new TextEncoder().encode(JSON.stringify(trimmed)).length <= 96 * 1024).toBe(true);
});

test("AI Chat serializes polling, releases late starts and excludes stopped turns from the next request", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { steps: [
    { ...start(11), delay: 600 }, start(12), frame(12, "半句", "running"), { ...frame(12, "旧回复"), delay: 1000 },
    { ...start(13), input: "下一个", history: [] }, frame(13, "新回复"),
  ] } } });
  await submit(app, "稍后启动");
  await app.press("停止");
  await app.clock!.fastForward(600);
  await submit(app, "慢请求");
  await tick(app);
  await tick(app);
  await app.clock!.fastForward(500);
  expect(app.texts()).toContain("半句");
  await app.press("停止");
  await submit(app, "下一个");
  await tick(app);
  await app.clock!.fastForward(1000);
  expect(app.texts()).toContain("新回复");
  expect(app.texts()).not.toContain("旧回复");
  await close(app);
  expect(app.texts()).toContain("调用 chat 0 / cancel 11 / chat 0 / state 12 / state 12 / cancel 12 / chat 0 / state 13 / cancel 13");
});

test("AI Chat address edits and host retirement clear conversation, draft, key and pending reads", async () => {
  const app = await open(entry, { ...desktop, host: { params: { steps: [
    start(1), frame(1, "仅限原服务"), { ...start(2), history: [] }, frame(2, "旧会话", "running"),
  ] } } });
  await app.waitFor("id:ai-url");
  await app.type("id:ai-url", cloud.baseUrl);
  await app.type("id:ai-key", "dummy");
  await app.type("id:ai-model", "demo");
  await app.press("开始对话");
  await submit(app, "原问题");
  await tick(app);
  expect(app.texts()).toContain("仅限原服务");
  await app.type("id:ai-message", "暂不发送");
  await app.press("id:ai-config");
  await app.clear("id:ai-url");
  await app.type("id:ai-url", "https://second.example/v1");
  expect(app.value("id:ai-key")).toBe("");
  await app.type("id:ai-key", "second-dummy");
  await app.press("开始对话");
  expect(app.value("id:ai-message")).toBe("");
  expect(app.texts()).not.toContain("仅限原服务");
  await submit(app, "新问题");
  await tick(app);
  expect(app.texts()).toContain("旧会话");
  await close(app);
  await app.host.send("enabled", false);
  await app.clock!.fastForward(5000);
  await app.host.send("enabled", true);
  await app.press("打开 AI");
  await app.waitFor("id:ai-url");
  expect(app.value("id:ai-key")).toBe("");
  expect(app.shows("旧会话")).toBe(false);
  await close(app);
  expect(app.texts()).toContain("调用 chat 0 / state 1 / cancel 1 / chat 0 / state 2 / disabled");
  expect(app.storage()).toEqual({});
});

test("AI Chat keeps the stream and draft when enabling another tool, but releases them on disable", async () => {
  const app = await open(entry, { ...desktop, storage: { [storageKey]: JSON.stringify(cloud) }, host: { params: { steps: [
    start(8), frame(8, "回复中", "running"), frame(8, "完整回复"),
    { ...start(9), input: "追问", history: [{ user: "问题", assistant: "完整回复" }] }, frame(9, "待释放", "running"),
  ] } } });
  await app.waitFor("id:ai-key");
  await app.type("id:ai-key", "dummy");
  await app.press("开始对话");
  await submit(app, "问题");
  await tick(app);
  await app.type("id:ai-message", "追问");
  await app.host.send("other", true);
  await app.waitFor("会话诊断");
  expect(app.texts()).toContain("回复中");
  expect(app.value("id:ai-message")).toBe("追问");
  await tick(app);
  expect(app.texts()).toContain("完整回复");
  await app.press("发送");
  await tick(app);
  expect(app.texts()).toContain("待释放");
  await app.host.send("enabled", false);
  await app.waitFor("尚未启用工具。请选择要使用的插件。");
  await app.host.send("enabled", true);
  await app.waitFor("id:ai-key");
  expect(app.value("id:ai-key")).toBe("");
  await app.type("id:ai-key", "dummy");
  await app.press("开始对话");
  await app.clock!.fastForward(1200);
  expect(app.shows("完整回复")).toBe(false);
  expect(app.shows("待释放")).toBe(false);
  await close(app);
  expect(app.texts()).toContain("调用 chat 0 / state 8 / state 8 / cancel 8 / chat 1 / state 9 / disabled");
});

test("AI Chat shows only safe failures, rejects mismatched ids and does not retry a failed mutation", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { steps: [
    {}, start(2), { value: { ...frame(2, "", "failed").value, error: "服务暂时不可用。" } },
    start(3), frame(99, "其他请求的内容"), start(4), {},
  ] } } });
  await app.waitFor("id:ai-message");
  await app.press("id:ai-config");
  await app.press("测试连接");
  expect(app.texts()).toContain("请求未完成，请检查服务地址、密钥和模型后重试。");
  expect(app.shows("fixture rejection")).toBe(false);
  await app.press("测试连接");
  await tick(app);
  expect(app.texts()).toContain("服务暂时不可用。");
  await app.press("开始对话");
  await submit(app, "检查请求");
  await tick(app);
  expect(app.texts()).not.toContain("其他请求的内容");
  await submit(app, "读取失败");
  await tick(app);
  await app.clock!.fastForward(1000);
  expect(app.texts()).toContain("请求未完成，请检查服务地址、密钥和模型后重试。");
  await close(app);
  expect(app.texts()).toContain("调用 test / test / state 2 / cancel 2 / chat 0 / state 3 / cancel 3 / chat 0 / state 4 / cancel 4");
});

test("AI Chat: visible rows are a separate, bounded, manual read, not an implicit fallback or a send", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: {
    contexts: ["", null, "界".repeat(2731), "x\n".repeat(24), "输出\n  第二行"], selections: ["", "原选区"],
    steps: [{ ...start(1), input: "只发编辑后的文字", history: [] }, frame(1, "收到")],
  } } });
  await app.waitFor("id:ai-message");
  await app.type("id:ai-message", "解释");
  await app.press("引用选区");
  expect(app.value("id:ai-message")).toBe("解释");
  for (let i = 0; i < 4; i++) {
    await app.press("引用上下文");
    expect(app.value("id:ai-message")).toBe("解释");
  }
  await app.press("引用上下文");
  expect(app.value("id:ai-message")).toBe("解释\n> 输出\n>   第二行\n");
  await app.press("引用选区");
  expect(app.value("id:ai-message")).toBe("解释\n> 输出\n>   第二行\n\n> 原选区\n");
  await app.clear("id:ai-message");
  await submit(app, "只发编辑后的文字");
  await tick(app);
  expect(app.texts()).toContain("收到");
  await close(app);
  expect(app.texts()).toContain("调用 quote / context / context / context / context / context / quote / chat 0 / state 1 / cancel 1");
  expect(app.storage()).toEqual(storage);
});

test("AI Chat: a stale context cannot cross a pane switch and back, an edit and undo, a new chat, or an exit", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { contexts: ["旧窗格", "旧草稿", "旧会话", "旧进程"], slowSelection: true } } });
  await app.waitFor("id:ai-message");
  await app.press("引用上下文");
  await app.host.send("switchPane", true);
  await app.clock!.fastForward(550);
  expect(app.value("id:ai-message")).toBe("");
  await app.press("引用上下文");
  await app.type("id:ai-message", "改");
  await app.clear("id:ai-message");
  await app.clock!.fastForward(550);
  expect(app.value("id:ai-message")).toBe("");
  await app.press("引用上下文");
  await app.press("会话历史");
  await app.press("新建会话");
  await app.clock!.fastForward(550);
  expect(app.value("id:ai-message")).toBe("");
  await app.press("引用上下文");
  await app.host.send("ended", true);
  await app.clock!.fastForward(550);
  await app.press("引用上下文");
  expect(app.value("id:ai-message")).toBe("");
  await close(app);
  expect(app.texts()).toContain("调用 context / context / context / context");
});

test("AI Chat: named profiles isolate target, key, draft, history and delayed results", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { steps: [
    { ...start(12), delay: 500, model: "demo" }, { ...start(13), history: [], model: "other" }, frame(13, "另一模型"),
  ] } } });
  await app.waitFor("id:ai-message");
  await submit(app, "旧请求");
  await app.type("id:ai-message", "旧草稿");
  await app.press("id:ai-config");
  await app.press("新建配置");
  await app.type("id:ai-url", cloud.baseUrl);
  await app.type("id:ai-model", "other");
  await app.type("id:ai-key", "only-in-window");
  await app.press("记住配置");
  await app.type("id:ai-profile-name", "云端");
  await app.press("确认记住");
  await app.waitFor("已记住服务、地址和模型。");
  await app.clock!.fastForward(550);
  await app.press("开始对话");
  expect(app.value("id:ai-message")).toBe("");
  await submit(app, "新请求");
  await tick(app);
  expect(app.texts()).toContain("另一模型");
  await app.press("id:ai-config");
  await app.press("id:ai-profiles");
  await app.press("默认配置");
  expect(app.value("id:ai-key")).toBe("");
  expect(app.value("id:ai-url")).toBe(local.baseUrl);
  await app.press("开始对话");
  expect(app.texts()).not.toContain("另一模型");
  await close(app);
  expect(app.texts()).toContain("调用 chat 0 / cancel 12 / chat 0 / state 13 / cancel 13");
  expect(app.storage()).toEqual({ [storageKey]: JSON.stringify([{ name: "云端", ...cloud, model: "other" }, { name: "默认配置", ...local }]) });
});

test("AI Chat: named memory sessions retain separate drafts and complete turns, switching retires an active poll", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { steps: [
    start(1), frame(1, "答一"), { ...start(2), history: [] }, { ...frame(2, "旧响应"), delay: 500 },
    { ...start(3), input: "追问", history: [{ user: "问题一", assistant: "答一" }] }, frame(3, "答三"),
  ] } } });
  await submit(app, "问题一");
  await tick(app);
  await app.type("id:ai-message", "追问");
  await app.press("会话历史");
  await app.clear("id:ai-session-name");
  await app.type("id:ai-session-name", "部署");
  await app.press("更名");
  await app.press("新建会话");
  expect(app.value("id:ai-message")).toBe("");
  await submit(app, "问题二");
  await tick(app);
  await app.press("会话历史");
  await app.press("部署");
  await app.clock!.fastForward(550);
  expect(app.value("id:ai-message")).toBe("追问");
  expect(app.texts()).not.toContain("旧响应");
  await app.press("发送");
  await tick(app);
  expect(app.texts()).toContain("答三");
  expect(app.storage()).toEqual(storage);
  await app.press("会话历史");
  await app.press("label:移除会话 会话 1");
  await app.press("取消");
  await app.press("label:移除会话 会话 1");
  await app.press("确认移除");
  expect(app.shows("会话 1")).toBe(false);
});

test("AI Chat: one-shot history consent omits drafts and incomplete turns, supports deliberate restore and purge", async () => {
  const app = await open(entry, { ...desktop, storage, host: { params: { steps: [
    start(1), frame(1, "答复"), start(2), frame(2, "未完成内容", "running"),
  ] } } });
  await submit(app, "问题");
  await tick(app);
  await submit(app, "中止的问题");
  await tick(app);
  await app.press("停止");
  await app.type("id:ai-message", "私人草稿");
  await app.press("会话历史");
  await app.press("保存此会话");
  expect(app.storage()).toEqual(storage);
  await app.press("取消");
  await app.press("保存此会话");
  await app.press("确认保存");
  await app.waitFor("已保存本次副本。后续消息不会自动保存。");
  const snapshot = app.storage();
  const saved = JSON.parse(snapshot["desktop.tools.ai-chat.history.默认配置"]);
  expect(saved.sessions).toEqual([{ name: "会话 1", turns: [{ user: "问题", assistant: "答复" }] }]);
  const restored = await open(entry, { ...desktop, storage: snapshot });
  await restored.waitFor("id:ai-message");
  expect(restored.texts()).not.toContain("答复");
  await restored.press("会话历史");
  expect(restored.shows("打开副本 · 会话 1")).toBe(false);
  await restored.press("读取本机副本");
  await restored.press("打开副本 · 会话 1");
  expect(restored.texts()).toContain("答复");
  expect(restored.value("id:ai-message")).toBe("");
  await restored.press("会话历史");
  await restored.press("清理本机副本");
  expect(restored.storage()).toEqual(snapshot);
  await restored.press("确认清理");
  await restored.waitFor("已移除此配置的全部本机副本。窗口中的会话仍保留。");
  expect(restored.storage()).toEqual(storage);
  await close(restored);
  expect(restored.texts()).toContain("调用 无");
});

test("AI Chat: archive validation binds the exact endpoint, bounds records and projects only allowed fields", () => {
  const target = { name: "默认配置", ...local };
  expect(readProfiles(JSON.stringify({ ...local, apiKey: "never-import" }))).toEqual([target]);
  const pair = { user: "问题", assistant: "回复" };
  const item = { name: "会话", turns: [pair] };
  const record = { version: 1, target, sessions: [item] };
  const raw = JSON.stringify({ ...record, sessions: [{ ...item, draft: "never-import", turns: [{ ...pair, apiKey: "never-import" }] }] });
  expect(readArchive(raw, target)).toEqual([item]);
  const invalid = (source: string) => {
    try { readArchive(source, target); } catch { return true; }
    return false;
  };
  expect(invalid("x".repeat(archiveLimit + 1))).toBe(true);
  for (const patch of [
    { version: 2 }, { target: { ...target, baseUrl: cloud.baseUrl } }, { target: { ...target, model: "other" } },
    { sessions: [item, item] }, { sessions: Array.from({ length: maxSessions + 1 }, (_, i) => ({ ...item, name: String(i) })) },
    { sessions: [{ ...item, name: "\u202e伪装" }] }, { sessions: [{ ...item, turns: Array(maxTurns + 1).fill(pair) }] },
    { sessions: [{ ...item, turns: [{ ...pair, user: "界".repeat(5462) }] }] },
    { sessions: [{ ...item, turns: [{ ...pair, assistant: "a".repeat(65537) }] }] },
  ]) expect(invalid(JSON.stringify({ ...record, ...patch }))).toBe(true);
});

test("AI Chat: a key in metadata or message and a sensitive transcript never reach storage", async () => {
  const app = await open(entry, { ...desktop, host: { params: { steps: [start(1), frame(1, "token=sample")] } } });
  await app.waitFor("id:ai-url");
  await app.type("id:ai-url", cloud.baseUrl);
  await app.type("id:ai-model", "demo");
  await app.type("id:ai-key", "window-only");
  await app.press("记住配置");
  await app.type("id:ai-profile-name", "window-only");
  await app.press("确认记住");
  expect(app.storage()).toEqual({});
  await app.press("记住配置");
  await app.press("确认记住");
  await app.waitFor("已记住服务、地址和模型。");
  await app.press("开始对话");
  await submit(app, "window-only");
  expect(app.texts()).toContain("消息包含当前密钥，请移除后再发送。");
  await app.clear("id:ai-message");
  await submit(app, "问题");
  await tick(app);
  await app.press("会话历史");
  await app.press("保存此会话");
  await app.press("确认保存");
  await app.waitFor("会话可能包含密钥，未写入本机。");
  expect(app.storage()).toEqual({ [storageKey]: JSON.stringify([{ name: "demo", ...cloud }]) });
  await close(app);
  expect(app.texts()).toContain("调用 chat 0 / state 1 / cancel 1");
});

test("AI Chat: damaged history is never overwritten on load and can still be purged", async () => {
  const damaged = { ...storage, [archiveKey("默认配置")]: "broken" };
  const app = await open(entry, { ...desktop, storage: damaged });
  await app.waitFor("id:ai-message");
  await app.press("会话历史");
  await app.press("读取本机副本");
  await app.waitFor("无法读取或更新本机副本，请重试或清理后再保存。");
  expect(app.storage()).toEqual(damaged);
  await app.press("清理本机副本");
  await app.press("确认清理");
  await app.waitFor("已移除此配置的全部本机副本。窗口中的会话仍保留。");
  expect(app.storage()).toEqual(storage);
});
