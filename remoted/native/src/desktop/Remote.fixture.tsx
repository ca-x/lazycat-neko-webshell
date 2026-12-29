import { host, mount, signal, Text, View } from "nsh";
import { Button, Dialog } from "nsh-longbridge";
import type { RemotePhase, RemoteStatus, RemoteTerminalRef } from "neko-terminal-native";
import { scriptedFiles } from "../../../../src/plugins/file_transfer/desktop/fixture";
import { Workspace } from "../workspace/Workspace";
import { RemoteContent, RemotePanel } from "./RemotePanel";

// Exercise the presentation alone: no route injection, shell, XDG or socket.
function Controls() {
  const phase = signal<RemotePhase>("unpaired");
  const offered = signal(false);
  host.on<boolean>("uploadOffered", offered.set);
  const status = (): RemoteStatus => ({
    filesReady: phase() === "control" && offered(),
    phase: phase(), target: "网络 1 · 设备 90335e95-34f8-45d4-904c-d41a72707246", notice: "",
    host: phase() === "unpaired" ? "" : "h".repeat(43), viewer: "v".repeat(43),
  });
  const last = signal("");
  const action = signal("");
  const files = scriptedFiles("direct", action.set);
  host.on<string>("revoke", () => phase.set("view"));
  const api: Omit<RemoteTerminalRef, "node"> = {
    file: files.file,
    pair(code) { if (code === "a".repeat(43)) phase.set("verify"); },
    confirm() { phase.set("ready"); },
    forget() { phase.set("unpaired"); },
    connect() { phase.set("view"); },
    control(take) { phase.set(take ? "requesting" : "available"); },
    async sendLine(line) { last.set(`整行 ${line}`); return true; },
    async sendText(text) { last.set(`文本 ${text}`); return true; },
    async sendKey(key) { last.set(`按键 ${key}`); return true; },
    disconnect() { phase.set("ready"); },
  };
  return (
    <Dialog open accessibilityLabel="远程终端">
      <RemoteContent filesEnabled status={status()} api={api}>
        <View testID="fixture-screen" class="flex-1">
          <If when={phase() === "view"}><Button onPress={() => phase.set("available")}>允许操作</Button></If>
          <If when={phase() === "requesting"}><Button onPress={() => phase.set("control")}>授予控制</Button></If>
          <If when={phase() === "control"}>
            <Button onPress={() => phase.set("view")}>撤回操作</Button>
            <Button onPress={() => phase.set("ready")}>模拟掉线</Button>
          </If>
          <Text>{action()}</Text>
          <Text>{`收到 ${last()}`}</Text>
        </View>
      </RemoteContent>
    </Dialog>
  );
}

mount(() => {
  const open = signal(false);
  const controls = signal(false);
  const preserved = signal(0);
  return (
    <View class="flex-1">
      <If when={!controls()}>
        <Workspace sessions={[{ id: "a", title: "甲" }]} active="a" onSelect={() => {}}
          onRemote={() => open.set(true)} shortcutsBlocked={open} shortcuts={{ "ctrl+shift+t": () => preserved.set(99) }}>
          <Button onPress={() => preserved.update(n => n + 1)}>{`本机 ${preserved()}`}</Button>
          <Button onPress={() => controls.set(true)}>测试操作</Button>
        </Workspace>
        <RemotePanel open={open()} onClose={() => open.set(false)} />
      </If>
      <If when={controls()}><Controls /></If>
    </View>
  );
});
