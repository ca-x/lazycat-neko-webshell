import { cleanup, computed, signal } from "nsh";
import { details } from "./details";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";

export interface Entry { name: string; folder: boolean; size: number | null }
interface Listing { directory: string; entries: Entry[]; skipped: number; truncated: boolean }
interface Response { phase: "listing" | "listed" | "error"; ticket?: string; listing?: Listing; message?: string }
export interface RemoteChoice { action: "download" | "useRemote" | "useDirectory"; ticket: string; entry?: string; entries?: string[]; directory: string }

export function bytes(n = 0) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KiB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MiB`;
  return `${(n / 1024 ** 3).toFixed(1)} GiB`;
}

// Listing and transfer tickets have separate lifetimes. Closing the browser
// never cancels a pending local file or permits the next listing to reuse it.
export function directoryBrowser(port: FilePort, initial: string, foldersOnly: boolean) {
  const path = signal(initial);
  const result = signal<Response>({ phase: "listing" });
  const busy = () => result().phase === "listing";
  const listing = () => result().listing;
  const dirty = () => !!listing() && listing()?.directory !== path();
  const filter = signal("");
  const selected = signal<Entry[]>([]);
  const acrossPages = signal(false);
  const notice = signal("");
  const detail = details(port, () => !dirty() ? result().ticket : undefined, name => {
    open(path());
    notice.set(`已创建目录 · ${name}`);
  });
  const page = signal(0);
  const pageSize = 6;
  const items = computed(() => {
    const term = filter().toLowerCase();
    return listing()?.entries.filter(item => (!foldersOnly || item.folder) && item.name.toLowerCase().includes(term)) ?? [];
  });
  const visible = computed(() => items().slice(page() * pageSize, (page() + 1) * pageSize));
  const pages = () => Math.ceil(items().length / pageSize);
  let poll: number | undefined;
  let generation = 0;
  async function release(ticket?: string) {
    if (!ticket) return;
    try { await port.file("cancel", JSON.stringify({ ticket })); } catch { /* Retired. */ }
  }
  cleanup(() => { ++generation; clearTimeout(poll); void release(result().ticket); });

  function go(index: number) {
    if (!acrossPages()) selected.set([]);
    page.set(index);
  }
  function search(value: string) { filter.set(value); selected.set([]); page.set(0); }
  function togglePages() {
    if (acrossPages()) selected.set([]);
    acrossPages.set(!acrossPages());
  }
  function edit(value: string) {
    if (path() !== value) selected.set([]);
    path.set(value);
  }
  function open(directory: string) {
    detail.close();
    notice.set("");
    const revision = ++generation;
    clearTimeout(poll);
    void release(result().ticket);
    acrossPages.set(false);
    search("");
    path.set(directory);
    result.set({ phase: "listing" });
    async function read(ticket?: string) {
      try {
        const next: Response = JSON.parse(await port.file(ticket ? "listing" : "browse", JSON.stringify(ticket ? { ticket } : { directory })));
        if (revision !== generation) { void release(next.ticket); return; }
        if (next.phase !== "error" && (!next.ticket || (ticket && ticket !== next.ticket))) throw new Error();
        if (next.phase === "listed" && next.listing) path.set(next.listing.directory);
        result.set(next);
        if (next.phase === "listing") poll = setTimeout(() => void read(next.ticket), 140);
      } catch {
        if (revision !== generation) return;
        void release(ticket);
        result.set({ phase: "error", message: "无法访问此 SSH 终端，请检查连接。" });
      }
    }
    void read();
  }
  function activate(item: Entry) {
    const root = listing()?.directory;
    if (!root || dirty()) return;
    if (item.folder) open(`${root.replace(/\/$/, "")}/${item.name}`);
    else {
      notice.set("");
      if (order(item)) selected.set(selected().filter(file => item.name !== file.name));
      else if (selected().length < 32) selected.set([...selected(), item]);
      else notice.set("一次最多选择 32 个文件");
    }
  }
  function order(item: Entry) { return selected().findIndex(file => file.name === item.name) + 1; }
  function choice(action: RemoteChoice["action"]): RemoteChoice | undefined {
    const { ticket, listing } = result();
    if (!ticket || !listing || dirty() || detail.mode() || foldersOnly) return;
    const base = { action, ticket, directory: listing.directory };
    if (action === "useDirectory") return base;
    const entries = selected().map(file => file.name);
    if (entries.length === 1) return { ...base, entry: entries[0] };
    if (entries.length) return { ...base, entries };
  }
  open(initial);
  return { detail, notice, order, acrossPages, togglePages, path, edit, result, busy, listing, dirty, filter, search, go, page, pages, items, visible, selected, open, activate, choice };
}
