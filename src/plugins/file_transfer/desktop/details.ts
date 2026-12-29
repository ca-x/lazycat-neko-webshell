import { cleanup, signal } from "nsh";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";

interface Reply {
  phase: "working" | "preview" | "created" | "error";
  ticket?: string;
  text?: string;
  message?: string;
}

// Keep the inline operation separate from both the listing and the pending
// upload. Cancel its own ticket, never the listing ticket used to start it.
export function details(port: FilePort, current: () => string | undefined, created: (name: string) => void) {
  const mode = signal<"preview" | "mkdir" | undefined>(undefined);
  const name = signal("");
  const busy = signal(false);
  const error = signal("");
  const text = signal("");
  let generation = 0;
  let ticket: string | undefined;
  let poll: number | undefined;
  async function release(token?: string) {
    if (!token) return;
    try { await port.file("cancel", JSON.stringify({ ticket: token })); } catch { /* Pane retired. */ }
  }
  function close() {
    ++generation;
    clearTimeout(poll);
    void release(ticket);
    ticket = undefined;
    mode.set(undefined);
    text.set("");
    name.set("");
    error.set("");
    busy.set(false);
  }
  cleanup(close);
  function submit() {
    const action = mode(), entry = name(), listing = current();
    if (!listing || busy() || !action) return;
    if (action === "mkdir" && (!entry.trim() || entry === "." || entry === ".." || /[/\\:\x00-\x1f]/.test(entry))) {
      error.set("请输入有效的单级目录名");
      return;
    }
    const revision = ++generation;
    busy.set(true);
    error.set("");
    async function read(token?: string) {
      try {
        const reply: Reply = JSON.parse(await port.file(token ? "detail" : action!, JSON.stringify(token ? { ticket: token } : { ticket: listing, entry })));
        if (revision !== generation || listing !== current()) { void release(reply.ticket); return; }
        if ((token && reply.ticket !== token) || (!reply.ticket && reply.phase !== "error")) throw new Error();
        ticket = reply.ticket;
        if (reply.phase === "working") {
          poll = setTimeout(() => void read(reply.ticket), 140);
          return;
        }
        if (reply.phase === "created" && action === "mkdir") { close(); created(entry); return; }
        if (reply.phase === "preview" && typeof reply.text === "string" && action === "preview") text.set(reply.text);
        else error.set(reply.message || "无法完成目录操作，请刷新后重试。");
      } catch {
        if (revision !== generation) return;
        error.set("无法确认操作结果，请刷新目录核对。");
      }
      void release(ticket);
      ticket = undefined;
      busy.set(false);
    }
    void read();
  }
  return { mode, name, busy, error, text, close, submit,
    preview(entry: string) { name.set(entry); mode.set("preview"); submit(); },
    mkdir() { mode.set("mkdir"); },
  };
}
