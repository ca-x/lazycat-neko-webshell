import { cleanup, signal } from "nsh";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";

import type { RemoteChoice } from "./listing";

export interface Snapshot {
  index?: number;
  items?: { name?: string; size?: number; path?: string; saved?: string }[];
  paths?: string[];
  saved?: string[];
  phase: "idle" | "picking" | "selected" | "uploading" | "saving" | "downloading" | "saved" | "ready" | "error";
  ticket?: string;
  name?: string;
  size?: number;
  confirmed?: number;
  path?: string;
  quoted?: string | null;
  shell?: string;
  message?: string;
}

type Action = "pick" | "state" | "upload" | "insert" | "reference" | RemoteChoice["action"];

// The panel is mounted for one particular pane/lease. A stale picker, timer or
// native response cannot apply its result to another selection or input draft.
export function transfer(port: FilePort) {
  const state = signal<Snapshot>({ phase: "idle" });
  const directory = signal("");
  const browsing = signal(false);
  const lastDirectory = signal("");
  const pending = signal(false);
  const notice = signal("");
  let shell = "";
  let generation = 0;
  let poll: number | undefined;
  let closed = false;

  async function release(ticket?: string) {
    if (!ticket) return;
    try { await port.file("cancel", JSON.stringify({ ticket })); } catch { /* Retired pane. */ }
  }
  function stop() {
    ++generation;
    clearTimeout(poll);
    void release(state().ticket);
  }
  cleanup(() => { closed = true; stop(); });

  function cancel() {
    const phase = state().phase;
    stop();
    state.set({ phase: "idle" });
    pending.set(false);
    notice.set(phase === "uploading" ? "已停止上传。如远端已提交，请在目标目录核对。"
      : phase === "downloading" ? "已停止下载，请在本机保存目录核对。" : "");
  }

  async function request(action: Action, choice?: RemoteChoice) {
    if (closed || pending()) return;
    const revision = ++generation;
    clearTimeout(poll);
    const ticket = choice?.ticket ?? state().ticket;
    const current = () => !closed && generation === revision;
    pending.set(true);
    notice.set("");
    try {
      const next: Snapshot = JSON.parse(await port.file(action, JSON.stringify({
        ticket, shell, entry: choice?.entry, entries: choice?.entries, directory: action === "upload" && port.kind === "ssh" ? directory() : undefined,
      })));
      if (!current()) {
        if (choice || action === "pick" || !ticket) void release(next.ticket);
        return;
      }
      if (!choice && ticket && action !== "pick" && next.ticket && next.ticket !== ticket) throw new Error();
      if (action === "reference" && next.phase === "ready" && next.ticket === ticket && next.quoted && port.append) {
        port.append(next.quoted);
        cancel();
        notice.set("已加入输入框，未发送。");
        port.onInserted?.();
        return;
      }
      if (action === "insert" && next.phase === "idle" && next.ticket === ticket) {
        state.set({ phase: "idle" });
        notice.set("已插入路径，未发送回车。");
        port.onInserted?.();
        return;
      }
      if (next.phase === "error" && ticket && !next.ticket) void release(ticket);
      state.set(next);
      if (["picking", "uploading", "saving", "downloading"].includes(next.phase)) {
        poll = setTimeout(() => { if (current()) void request("state"); }, 140);
      }
    } catch {
      if (current()) {
        void release(ticket);
        state.set({ phase: "error", message: "无法访问当前终端，请检查连接和文件传输权限。" });
      }
    } finally {
      if (current()) pending.set(false);
    }
  }
  void request("state"); // Includes a pending drop made before the dialog opened.
  return {
    state, directory, pending, notice, cancel, browsing, lastDirectory,
    useDirectory(path: string) {
      directory.set(path);
      lastDirectory.set(path);
      browsing.set(false);
    },
    async remote(choice: RemoteChoice) {
      if (closed || pending()) return;
      lastDirectory.set(choice.directory);
      await request(choice.action, choice);
      if (!closed) browsing.set(false);
    },
    pick: () => request("pick"), upload: () => request("upload"),
    insert: () => request(port.append ? "reference" : "insert"),
    dialect(value: string) { if (!pending()) { shell = value; void request("state"); } },
  };
}
