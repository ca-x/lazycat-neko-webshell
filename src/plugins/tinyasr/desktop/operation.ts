import { cleanup, signal } from "nsh";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";

const messages: Record<string, string> = {
  download: "下载失败，请检查网络，或从本机导入官方语言包。",
  invalidPack: "模型校验或加载失败，请检查官方语言包及本机解码器。",
  remove: "无法移除语言包，请检查目录权限。",
  microphone: "无法录音，请检查默认麦克风和系统录音权限。",
  format: "不支持当前麦克风格式，请更换默认输入设备。",
  short: "录音太短，请再试一次。",
  silent: "没有识别到语音，请检查听写语言后重试。",
  recognition: "识别失败，请检查模型和 TinyASR 解码器。",
};
const unavailable = "TinyASR 暂不可用，请稍后重试。";
const running = ["opening", "recording", "decoding", "downloading", "installing", "removing"];

type Job = { owner: PluginHost; id?: number; timer?: number; started?: number; finish?: boolean; released?: boolean };
type Action = "record" | "language" | "remove" | "import" | "download";

/** A single caller owns a job. Serialize finish with polling, and retire the
 * handle before cancellation so late results cannot reach a new draft. */
export function operation(host: () => PluginHost | undefined, complete: (text: string) => void) {
  const phase = signal("");
  const error = signal("");
  const elapsed = signal(0);
  let current: Job | undefined;
  const live = (job: Job) => current === job && host() === job.owner;
  function release(job: Job) {
    clearTimeout(job.timer);
    // A pending start may not have a handle yet. A pending poll, on the
    // other hand, must not send a second cancellation on late delivery.
    if (job.id === undefined || job.released) return;
    job.released = true;
    void job.owner.invoke("cancel", { id: job.id }).catch(() => {});
  }
  function cancel() {
    const job = current;
    current = undefined;
    phase.set("");
    if (job) release(job);
  }
  cleanup(() => { if (current) release(current); current = undefined; });

  async function read(job: Job, action: Action | "state" | "finish", args: object) {
    try {
      const response = JSON.parse(await job.owner.invoke(action, args));
      if (job.id === undefined && Number.isSafeInteger(response?.id)) job.id = response.id;
      if (!live(job)) return release(job);
      if (job.id !== response?.id) throw Error();
      if (running.includes(response.status) && job.id !== undefined) {
        if (response.status === "recording") {
          job.started ??= Date.now();
          elapsed.set(Math.min(60, Math.floor((Date.now() - job.started) / 1000)));
        } else if (response.status === "decoding") job.finish = false;
        phase.set(job.finish ? "decoding" : response.status);
        job.timer = setTimeout(() => {
          if (!live(job)) return;
          const finish = job.finish;
          job.finish = false;
          void read(job, finish ? "finish" : "state", { id: job.id });
        }, 200);
        return;
      }
      if (!["complete", "failed", "idle"].includes(response.status)) throw Error();
      current = undefined;
      phase.set("");
      if (response.status === "failed") error.set(messages[response.error] || unavailable);
      if (response.status === "complete") complete(typeof response.text === "string" ? response.text : "");
    } catch {
      if (!live(job)) return;
      cancel();
      error.set(action === "record" ? "请先在「离线听写」中安装语言包，等待其他任务结束。" : unavailable);
    }
  }
  function start(action: Action, args: object = {}) {
    const owner = host();
    if (!owner || current) return;
    error.set("");
    elapsed.set(0);
    phase.set(action === "import" ? "picking" : "starting");
    current = { owner };
    void read(current, action, args);
  }
  function finish() {
    if (!current || phase() !== "recording") return;
    current.finish = true;
    phase.set("decoding");
  }
  return { phase, error, elapsed, start, finish, cancel };
}
