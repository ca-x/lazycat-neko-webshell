import { computed, signal, Storage } from "nsh";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";
import { bytes, type Turn } from "./protocol";
import { archiveKey, archiveLimit, maxSessions, readArchive, sensitive, validName, type NamedProfile, type Snapshot } from "./records";

interface Session {
  scope: string;
  name: string;
  turns: Turn[];
  draft: string;
}

type Owner = {
  host: () => PluginHost | undefined;
  scope: () => string;
  profile: () => NamedProfile | undefined;
  key: () => string;
  retire: () => void;
  notice: (value: string) => void;
  error: (value: string) => void;
};

/** Only the active thread participates in a request. Parked conversations
 * never enter storage or a different model's request by switching profiles. */
export function history(owner: Owner) {
  const draft = signal("");
  const turns = signal<Turn[]>([]);
  const parked = signal<Session[]>([]);
  const sessions = computed(() => parked().filter(item => item.scope === owner.scope()));
  const name = signal("会话 1");
  const copies = signal<Snapshot[]>();
  const busy = signal(false);
  const revision = signal(0);
  let serial = 0;
  const nextId = () => ++serial;

  function availableName() {
    const taken = new Set(sessions().map(item => item.name));
    let i = 1;
    while (taken.has(`会话 ${i}`)) i++;
    return `会话 ${i}`;
  }
  function rename(value: string) {
    if (busy()) return;
    if (!validName(value) || sensitive(value, owner.key())) return owner.error("请填写不含敏感信息的会话名，最多 48 个字符。");
    if (sessions().some(item => item.name === value.trim())) return owner.error("本窗口已有同名会话。");
    name.set(value.trim());
    owner.error("");
  }
  function reset() {
    revision.update(i => i + 1);
    busy.set(false);
    copies.set(undefined);
    turns.set([]);
    draft.set("");
    name.set(availableName());
  }
  function park(withDraft: boolean) {
    if (!turns().length && !(withDraft && draft())) return;
    const item = { name: name(), turns: turns(), draft: withDraft ? draft() : "", scope: owner.scope() };
    // Bound the entire window, not just each named target.
    parked.update(rows => [item, ...rows].slice(0, maxSessions));
  }
  function leave(keep: boolean, transition?: () => void) {
    owner.retire();
    if (keep) park(false);
    else parked.update(rows => rows.filter(item => item.scope !== owner.scope()));
    transition?.();
    reset();
  }
  function open(item?: Session | Snapshot) {
    if (busy()) return false;
    const local = item && "scope" in item;
    if (item && !(local ? sessions().includes(item) : copies()?.includes(item))) return false;
    owner.retire();
    if (local) parked.update(rows => rows.filter(row => row !== item));
    park(true);
    reset();
    if (item) {
      // Loading a disk copy always opens a separate thread; don't overwrite
      // newer in-memory work with an older snapshot of the same name.
      if (!sessions().some(row => row.name === item.name)) name.set(item.name);
      if (local) {
        turns.set(item.turns);
        draft.set(item.draft);
      } else {
        turns.set(item.turns.map(turn => ({ ...turn, id: nextId(), status: "complete" })));
        owner.notice("已打开本机副本。发送新消息时会带上最近 6 轮完整对话。");
      }
    }
    return true;
  }
  function clear() {
    owner.retire();
    reset();
  }
  function dispose() {
    parked.set([]);
    reset();
  }
  function remove(item: Session) {
    if (!busy() && sessions().includes(item)) parked.update(rows => rows.filter(row => row !== item));
  }

  // Snapshots are a one-shot, confirmed write. Never watch `turns`, save a
  // draft, or read the archive on startup, during streaming, or on a switch.
  async function archive(action: "read" | "save" | "purge") {
    const host = owner.host();
    const target = owner.profile();
    if (!target || !host || busy()) return;
    const epoch = revision();
    const current = () => epoch === revision() && host === owner.host() && target === owner.profile();
    const key = archiveKey(target.name);
    busy.set(true);
    owner.error("");
    owner.notice("");
    try {
      if (action === "purge") {
        await Storage.removeItem(key);
        if (current()) {
          copies.set([]);
          owner.notice("已移除此配置的全部本机副本。窗口中的会话仍保留。");
        }
        return;
      }
      const raw = await Storage.getItem(key);
      if (!current()) return;
      const rows = readArchive(raw, target, owner.key());
      if (action === "read") {
        copies.set(rows);
        return;
      }
      const complete = turns().filter(t => t.status === "complete").map(({ user, assistant }) => ({ user, assistant }));
      if (!complete.length) return owner.error("没有可以保存的完整对话。");
      const next = [{ name: name(), turns: complete }, ...rows.filter(row => row.name !== name())];
      if (sensitive(name(), owner.key()) || complete.some(t => sensitive(t.user, owner.key()) || sensitive(t.assistant, owner.key()))) {
        return owner.error("会话可能包含密钥，未写入本机。");
      }
      const data = JSON.stringify({ version: 1, target, sessions: next });
      if (next.length > maxSessions || bytes(data) > archiveLimit) return owner.error("每个配置最多保存 12 份副本、共 512 KiB。请先清理本机副本。");
      await Storage.setItem(key, data);
      if (current()) {
        copies.set(next);
        owner.notice("已保存本次副本。后续消息不会自动保存。");
      }
    } catch {
      if (current()) owner.error("无法读取或更新本机副本，请重试或清理后再保存。");
    } finally {
      if (current()) busy.set(false);
    }
  }
  return { draft, turns, name, sessions, copies, revision, nextId, busy, rename, leave, clear, open, dispose, remove, archive };
}
