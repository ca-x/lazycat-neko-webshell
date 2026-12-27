import { cleanup, platform, signal, Storage } from "nsh";
import { Application, currentWindow } from "nsh/desktop";
import { toast } from "nsh-longbridge";
import { DesktopProtocol, type AssociationStatus, type DesktopProtocolModule, type MingStatus } from "neko-terminal-native";

const asked = "desktop.neoko-terminal.asked";
export type Registration = "check" | "register" | "repair" | "unregister";
export type Protocol = ReturnType<typeof protocol>;

/** The desktop choice and the independently approved sender are separate. */
export function protocol(bridge: DesktopProtocolModule = DesktopProtocol) {
  const association = signal<AssociationStatus>({ state: "unavailable", owned: false });
  const ming = signal<MingStatus | null>(null);
  const busy = signal(false);
  const prompt = signal(false);
  const error = signal("");
  let closed = false;
  let opening = true;
  cleanup(() => { closed = true; });

  function dismiss() {
    prompt.set(false);
    void Storage.setItem(asked, "1").catch(() => {});
  }

  async function update(action: Registration) {
    if (busy()) return;
    busy.set(true);
    error.set("");
    try {
      const status = await bridge.association(action);
      if (closed) return;
      association.set(status);
      if (status.state === "error") error.set("请检查程序与用户目录的权限，再重试。");
      if (action !== "check") {
        dismiss();
        if (status.state === "registered") void toast("已设为默认应用，请在鸣台插件中核对小橘指纹");
        else if (action !== "unregister") void toast("未能设为默认应用，请在设置中检查关联");
      }
    } catch {
      error.set("无法读取或更新协议关联。");
    } finally {
      busy.set(false);
    }
  }

  async function sender(action: "inspect" | "confirm" | "forget") {
    if (busy()) return;
    busy.set(true);
    error.set("");
    try {
      const next = await bridge.ming(action, action === "confirm" ? ming()?.identity ?? "" : "");
      if (closed) return;
      ming.set(next);
      if (!next) error.set("鸣台程序已变化或不可用，请重新检查。");
    } catch {
      ming.set(null);
      error.set("无法核对鸣台身份。");
    } finally {
      busy.set(false);
    }
  }

  async function launch(args?: string[]) {
    if (args && args.length !== 1) return;
    try {
      const result = await bridge.launch(args ?? null);
      if (closed) return;
      if (result === "received") void toast("已收到鸣台设备提示。尚未连接，仍需独立配对。");
      if (result === "rejected") void toast("交接未通过，请检查鸣台身份后重新发起。");
      if (!args) {
        await update("check");
        if (result === "idle" && ["missing", "other", "repair"].includes(association().state)
            && !(await Storage.getItem(asked)) && opening && !closed) prompt.set(true);
      }
    } catch { /* Local shells do not depend on the desktop integration. */ }
  }

  if (platform.os === "linux" || platform.os === "windows") {
    cleanup(Application.on("secondInstance", ({ args }) => {
      if (!args.length) {
        const window = currentWindow();
        window.show();
        window.focus();
      } else if (platform.os === "linux") {
        void launch(args);
      }
    }));
  }
  if (platform.os === "linux") void launch();
  function openSettings() {
    opening = false;
    if (platform.os === "linux") {
      ming.set(null);
      void update("check");
    }
  }
  return { association, ming, prompt, busy, error, update, sender, dismiss, openSettings };
}
