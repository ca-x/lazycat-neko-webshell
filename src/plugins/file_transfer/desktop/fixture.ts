import { host } from "nsh";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";

// In-memory native replies only. No picker, terminal, clipboard or network.
export function scriptedFiles(kind: FilePort["kind"], record: (event: string) => void): FilePort {
  const name = "蓝 图.txt";
  let phase = "idle", ticket = 0, confirmed = 0, directory = "";
  let finish = "";
  let listing = "", listingId = 0;
  let names = [name], index = 0;
  const folders = new Map<string, string[]>();
  host.on<string>("finish", value => { finish = value; });
  return {
    kind, label: kind === "local" ? "本机" : "SSH · office",
    async file(action, argument) {
      const options = JSON.parse(argument);
      const json = JSON.stringify;
      if (action === "browse") {
        if (kind !== "ssh") throw new Error("not SSH");
        listing = options.directory || "/home/b";
        ++listingId;
        if (listing === "/missing") return json({ phase: "error", message: "没有此目录" });
        if (listing === "/slow") return json({ phase: "listing", ticket: `list-${listingId}` });
        const folder = (name: string) => ({ name, folder: true, size: null });
        const file = (name: string, size = 1024) => ({ name, folder: false, size });
        const entries = [...(folders.get(listing) ?? []).map(folder), ...(listing === "/home/b" ? [folder("项目"), file(name), file("large", 70 * 1024 ** 2),
          ...Array.from({ length: 6 }, (_, i) => file(`log-${i}`))] : [])];
        return json({ phase: "listed", ticket: `list-${listingId}`, listing: { directory: listing, entries, skipped: 0, truncated: false } });
      }
      if (action === "listing") return json({ phase: "listing", ticket: options.ticket });
      if (action === "cancel" && /^(list|detail)-/.test(options.ticket)) {
        record(`cancel ${options.ticket}`);
        return json({ phase: "idle" });
      }
      if (["preview", "mkdir", "download", "useRemote", "useDirectory"].includes(action) &&
          (kind !== "ssh" || options.ticket !== `list-${listingId}`)) throw new Error("stale listing");
      if (action === "detail") return json({ phase: "working", ticket: options.ticket });
      if (action === "preview") {
        const ticket = `detail-${listingId}`;
        if (options.entry === "log-0") return json({ phase: "error", ticket, message: "仅支持预览不含控制字符的 UTF-8 文本" });
        if (options.entry === "log-1") return json({ phase: "working", ticket });
        return json({ phase: "preview", ticket, text: "这是只读文本 $(echo hello)" });
      }
      if (action === "mkdir") {
        const list = folders.get(listing) ?? [];
        if (options.entry === "项目" || list.includes(options.entry)) return json({ phase: "error", message: "已存在同名文件或目录" });
        folders.set(listing, [...list, options.entry]);
        return json({ phase: "created", ticket: `detail-${listingId}` });
      }
      if (action === "download" || action === "useRemote" || action === "useDirectory") {
        ++ticket;
        directory = action === "useDirectory" ? "" : listing;
        names = action === "useDirectory" ? [listing] : options.entries ?? [options.entry];
        index = 0;
        phase = action === "download" ? "downloading" : "ready";
        confirmed = 512;
      } else if (action === "pick") {
        names = host.params.multi ? [name, "a.txt", "z.log"] : [name];
        index = 0;
        phase = kind === "local" ? "ready" : "selected";
        ++ticket;
        confirmed = 0;
      } else if (action !== "state" && options.ticket !== String(ticket)) throw new Error("stale");
      if (action === "upload") {
        phase = "uploading";
        confirmed = 512;
        directory = options.directory;
      }
      if ((phase === "uploading" || phase === "downloading") && action === "state") {
        if (finish === "received") confirmed = 1024;
        if (finish === "done") {
          if (index + 1 < names.length) { ++index; confirmed = 512; }
          else phase = phase === "uploading" ? "ready" : "saved";
        }
        if (finish === "fail") phase = "error";
        finish = "";
      }
      if (action === "insert" || action === "cancel") {
        record(`${action} ${ticket}`);
        phase = "idle";
      }
      const paths = names.map(n => n.startsWith("/") ? n : (kind === "local" ? "C:\\docs\\" : kind === "direct" ? "/home/a/MingUploads/" : (directory || "/home/b") + "/") + n);
      const items = names.map((name, i) => i >= index ? { name, size: 1024 } : phase === "downloading" ? { saved: name } : { path: paths[i] });
      return json({ phase, name: names[index], size: 1024, confirmed, ticket: ticket ? String(ticket) : undefined,
        message: phase === "error" ? "远端已存在同名文件" : undefined,
        ...(["selected", "uploading", "downloading", "error"].includes(phase) ? { index, items } : {}),
        ...(phase === "saved" ? { saved: names } : {}),
        ...(phase === "ready" ? { path: paths.length === 1 ? paths[0] : undefined, paths, quoted: paths.map(p => `'${p}'`).join(" "), shell: "posix" } : {}),
      });
    },
  };
}
