import { computed, effect, signal, Storage, untracked } from "nsh";
import type { Dictation, PluginHost, QuoteSelection } from "../../../../remoted/native/src/plugins/host";
import { bytes, endpoint, oversized, profile, providers, request, validKey, validModel, type Action, type Profile, type Turn } from "./protocol";
import { history } from "./history";
import { archiveKey, maxProfiles, maxTurns, readProfiles, sameTarget, sensitive, storageKey, validName, type NamedProfile } from "./records";

const initial: Profile = { provider: "openai", baseUrl: "", model: "" };
const requestError = "请求未完成，请检查服务地址、密钥和模型后重试。";
interface Job {
  host: PluginHost;
  action: Action;
  id?: number;
  timer?: number;
}

async function release(job: Job) {
  clearTimeout(job.timer);
  if (job.id === undefined) return;
  try { await job.host.invoke("cancel", { id: job.id }); } catch { /* Already released or disabled. */ }
}

export type Chat = ReturnType<typeof mountChat>;

/** Mounted once per window. Closing the panel does not discard an in-flight reply. */
export function mountChat(host: () => PluginHost | undefined, quoteSelection?: QuoteSelection, dictation?: Dictation) {
  const settings = signal<Profile>(initial);
  const apiKey = signal("");
  const models = signal<string[]>([]);
  const expanded = signal(true);
  const loaded = signal(false);
  const profiles = signal<NamedProfile[]>([]);
  const selected = signal("");
  const saved = computed(() => profiles().find(item => item.name === selected() && sameTarget(item, settings())));
  const unreadable = signal(false);
  const saving = signal(false);
  const notice = signal("");
  const error = signal("");
  const historyOpen = signal(false);
  const threads = history({ host, profile: saved, key: apiKey, notice: notice.set, error: error.set,
    retire() { stop(); resetFeedback(); },
    scope: () => JSON.stringify([saved()?.name, settings().provider, settings().baseUrl.trim(), settings().model.trim()]),
  });
  const { draft, turns } = threads;
  const active = signal<Job>();
  const address = computed(() => endpoint(settings().baseUrl));
  const connected = () => !!address() && validKey(apiKey()) && (!!apiKey().trim() || address()?.local === true);
  const ready = () => connected() && validModel(settings().model);
  const tooLong = computed(() => oversized(draft()));
  const full = () => turns().length >= maxTurns;
  const busy = () => saving() || threads.busy();
  const canSend = () => ready() && !active() && !busy() && !historyOpen() && !full() && !!draft().trim() && !tooLong();

  function resetFeedback() {
    notice.set("");
    error.set("");
  }
  function changeTarget(value: Profile, name = "") {
    if (busy()) return;
    threads.leave(true, () => {
      settings.set({ provider: value.provider, baseUrl: value.baseUrl, model: value.model });
      selected.set(name);
    });
    apiKey.set("");
    models.set([]);
    historyOpen.set(false);
  }
  function chooseProfile(name: string) {
    const item = profiles().find(row => row.name === name);
    if (item && saved() !== item) changeTarget(item, item.name);
    if (!name) changeTarget(initial);
  }
  function changeProvider(value: string | null) {
    const provider = providers.find(p => p.value === value)?.value;
    if (provider && settings().provider !== provider) changeTarget({ ...initial, provider });
  }
  function changeAddress(baseUrl: string) {
    if (settings().baseUrl !== baseUrl) changeTarget({ ...settings(), baseUrl });
  }
  function changeKey(value: string) {
    if (apiKey() === value || busy()) return;
    threads.leave(true);
    models.set([]);
    apiKey.set(value);
  }
  function changeModel(model: string) {
    if (model === settings().model || busy() || active()) return;
    threads.leave(true, () => {
      selected.set("");
      settings.update(s => ({ ...s, model }));
    });
  }

  effect(() => {
    const owner = host();
    if (!owner) return;
    let live = true;
    void Storage.getItem(storageKey).then(raw => {
      if (!live) return;
      const items = readProfiles(raw);
      profiles.set(items);
      if (items.length) {
        chooseProfile(items[0].name);
        expanded.set(!ready());
      }
    }).catch(() => {
      if (live) unreadable.set(true);
    }).finally(() => { if (live) loaded.set(true); });
    return () => {
      live = false;
      untracked(() => {
        stop();
        resetFeedback();
        apiKey.set("");
        models.set([]);
        threads.dispose();
        profiles.set([]);
        selected.set("");
        settings.set(initial);
        loaded.set(false);
        saving.set(false);
        unreadable.set(false);
        historyOpen.set(false);
        expanded.set(true);
      });
    };
  });

  async function remember(keep: boolean, title = "") {
    const owner = host();
    const previous = saved();
    if (!owner || busy() || active() || !loaded() || unreadable() || keep === !!previous) return;
    const data = profile(settings());
    const name = title.trim() || data?.model || "";
    resetFeedback();
    if (keep && (!data || !validName(name) || [name, data.baseUrl, data.model].some(text => sensitive(text, apiKey())))) {
      return error.set("请检查服务地址和模型，配置名限 48 个字符，勿填写密钥。");
    }
    if (keep && profiles().some(item => item.name === name)) return error.set("此配置名已使用，请换一个名称。");
    if (keep && profiles().length >= maxProfiles) return error.set("最多可记住 16 个配置，请先移除一个。");
    const next = keep ? [{ name, ...data! }, ...profiles()] : profiles().filter(item => item !== previous);
    saving.set(true);
    try {
      if (!keep) await Storage.removeItem(archiveKey(previous!.name));
      if (host() !== owner) return;
      if (next.length) await Storage.setItem(storageKey, JSON.stringify(next));
      else await Storage.removeItem(storageKey);
      if (host() !== owner) return;
      if (!keep) {
        threads.leave(false);
        apiKey.set("");
        models.set([]);
        settings.set(initial);
      }
      profiles.set(next);
      selected.set(keep ? name : "");
      notice.set(keep ? "已记住服务、地址和模型。" : "已移除本机保存的配置。");
    } catch {
      if (host() === owner) error.set("无法更新本机配置，仍可在本窗口使用。");
    } finally {
      if (host() === owner) saving.set(false);
    }
  }

  const current = (job: Job) => active() === job && host() === job.host;
  function updateTurn(status: Turn["status"], text?: string) {
    const rows = turns();
    const last = rows.at(-1);
    if (!last || last.status !== "running" || (status === "running" && text === last.assistant)) return;
    turns.set([...rows.slice(0, -1), { ...last, status, assistant: text ?? last.assistant }]);
  }
  function finish(job: Job, status: "complete" | "failed" | "stopped", message?: string) {
    active.set(undefined);
    void release(job);
    if (job.action === "chat") updateTurn(status);
    if (status === "failed") error.set(message || requestError);
    else if (status === "stopped") notice.set("已停止");
  }
  function stop() {
    const job = active();
    if (job) finish(job, "stopped");
  }

  // Schedule the next read only after the last one settled. An old host or a
  // stopped request cannot publish text or schedule another poll.
  function schedule(job: Job) {
    job.timer = setTimeout(() => void poll(job), 120);
  }
  async function poll(job: Job) {
    if (!current(job)) return;
    try {
      const result = JSON.parse(await job.host.invoke("state", { id: job.id }));
      if (!current(job)) return;
      if (result?.id !== job.id || !["running", "complete", "failed"].includes(result.status)) {
        return finish(job, "failed");
      }
      if (job.action === "chat") {
        if (typeof result.text !== "string" || bytes(result.text) > 64 * 1024) return finish(job, "failed");
        const secret = apiKey().trim();
        if (secret && result.text.includes(secret)) return finish(job, "failed", "回复包含当前密钥，已停止显示。");
        updateTurn("running", result.text);
      }
      if (result.status === "running") return schedule(job);
      if (result.status === "failed") return finish(job, "failed", typeof result.error === "string" ? result.error : undefined);
      if (job.action === "models") {
        const names: string[] = result.models.slice(0, 512).filter((m: unknown) => typeof m === "string" && validModel(m) && !sensitive(m, apiKey()));
        models.set([...new Set(names)]);
        notice.set(names.length ? "" : "未获取到模型，请手动输入模型名。");
      } else if (job.action === "test") notice.set("连接测试成功");
      else if (!result.text?.trim()) return finish(job, "failed", "模型未返回文本，请重试。");
      finish(job, "complete");
    } catch {
      if (current(job)) finish(job, "failed");
    }
  }

  async function start(action: Action) {
    const owner = host();
    if (!owner || active() || busy() || !loaded() || !connected() || (action !== "models" && !ready())) return;
    if (action === "chat" && !canSend()) return;
    resetFeedback();
    const input = draft();
    if (action === "chat" && apiKey().trim() && input.includes(apiKey().trim())) return error.set("消息包含当前密钥，请移除后再发送。");
    const payload = request(action, settings(), apiKey(), input, turns());
    if (!payload) return error.set("请求过大，请缩短消息或配置内容。");
    const job: Job = { host: owner, action };
    active.set(job);
    if (action === "chat") {
      turns.update(rows => [...rows, { id: threads.nextId(), user: input, assistant: "", status: "running" }]);
      draft.set("");
      expanded.set(false);
    }
    if (action === "models") models.set([]);
    try {
      const result = JSON.parse(await owner.invoke(action, payload));
      if (!Number.isSafeInteger(result?.id) || result.id <= 0 || result.status !== "running") {
        if (current(job)) finish(job, "failed");
        return;
      }
      job.id = result.id;
      if (!current(job)) return void release(job);
      schedule(job);
    } catch {
      if (current(job)) finish(job, "failed");
    }
  }

  return { settings, apiKey, models, expanded, loaded, saved, saving, notice, error, draft, turns, active, dictation, quoteSelection,
    address, connected, ready, tooLong, canSend, changeProvider, changeAddress, changeKey, changeModel,
    remember, profiles, chooseProfile, unreadable, start, stop, clear: threads.clear, threads, historyOpen, full, busy };
}
