import { mount, signal, Text, View } from "nsh";
import { Button, Dialog } from "nsh-longbridge";
import type { RemotePhase, RemoteStatus, RemoteTerminalRef } from "neko-terminal-native";
import { Workspace } from "../workspace/Workspace";
import { RemoteContent, RemotePanel } from "./RemotePanel";

// Exercise the presentation alone: no route injection, shell, XDG or socket.
function Controls() {
  const phase = signal<RemotePhase>("unpaired");
  const status = (): RemoteStatus => ({
    phase: phase(), target: "网络 1 · 设备 90335e95-34f8-45d4-904c-d41a72707246", notice: "",
    host: phase() === "unpaired" ? "" : "h".repeat(43), viewer: "v".repeat(43),
  });
  const last = signal("");
  const api: Omit<RemoteTerminalRef, "node"> = {
    pair(code) { if (code === "a".repeat(43)) phase.set("verify"); },
    confirm() { phase.set("ready"); },
    forget() { phase.set("unpaired"); },
    connect() { phase.set("view"); },
    control(take) { phase.set(take ? "requesting" : "available"); },
    async sendLine(line) { last.set(line); return true; },
    disconnect() { phase.set("ready"); },
  };
  return (
    <Dialog open accessibilityLabel="远程终端">
      <RemoteContent status={status()} api={api}>
        <View testID="fixture-screen" class="flex-1">
          <If when={phase() === "view"}><Button onPress={() => phase.set("available")}>允许操作</Button></If>
          <If when={phase() === "requesting"}><Button onPress={() => phase.set("control")}>授予控制</Button></If>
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
