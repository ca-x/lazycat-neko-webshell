import { cleanup, host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import type { SavedLayout } from "./backends/layouts";
import { localWorkspace } from "./local-workspace";
import type { PaneProps } from "./PaneSurface";
import { TerminalWorkspace } from "./TerminalWorkspace";

// The fixture cannot launch a shell. Like the native view, each keyed instance
// has local state that must survive changes to its frame or containing tab.
function FakePane(props: PaneProps) {
  const id = props.pane.id;
  const count = signal(0);
  const action = signal("");
  props.attach(id, {
    async quoteSelection() { return id; },
    async search(query) { action.set(query); return query === "text" ? 2 : 0; },
    findMatch(older) { action.set(older ? "older" : "newer"); },
    scrollToEdge(bottom) { action.set(bottom ? "bottom" : "top"); },
    selectAll() { action.set("all"); }, clearHistory() { action.set("clear"); },
  }, { kind: "local", label: id, async file(action) { return `${action} ${id}`; } });
  cleanup(() => props.attach(id));
  return (
    <View class="flex-1 min-h-0 justify-center">
      <If when={props.pane.backend === "hc" || props.pane.backend === "herdr"}>
        {/* Like a native canvas, a press here need not deliver focus-in. */}
        <View testID={`canvas-${id}`} focusable={false} onPress={props.activate}><Text>画布</Text></View>
      </If>
      <Button testID={`keep-${id}`} onPress={() => count.update(n => n + 1)}>{`${id} 保留 ${count()}`}</Button>
      <Text>{`${id} ${props.position}`}</Text>
      <Text>{`${id} ${props.selected && !props.suspended ? "输入" : "等待"}`}</Text>
      <Text>{`${id} 视口 ${action() || "空"}`}</Text>
    </View>
  );
}

mount(() => {
  const model = localWorkspace();
  const quoted = signal("");
  const files = signal("");
  host.on<"hc" | "herdr" | "ssh" | "hc-fresh">("attach", backend => {
    if (backend === "ssh") model.create({ name: "开发", target: "dev", port: 0 });
    else if (backend === "hc-fresh") model.create(undefined, "hc", "fresh-id", "新建会话");
    else model.create(undefined, backend, "shared", `测试 ${backend}`);
  });
  host.on<SavedLayout>("restore", saved => {
    try { model.layouts.restore(saved); }
    catch (error) { files.set((error as Error).message); }
  });
  host.on<{ name: string; create: boolean }>("zellij", ({ name, create }) => model.openZellij(name, create));
  host.on<string>("created", sessionId => model.update(model.current()!.id, { sessionId }));
  host.on<number>("switch", async step => {
    const port = model.filePort()!;
    model.nextPane(step);
    const inserted = await port.file("insert", "{}").catch(() => "已拦截");
    files.set(`${inserted} / ${await port.file("cancel", "{}")}`);
  });
  async function quote(switchPane: boolean) {
    const result = model.quoteSelection();
    if (switchPane) model.nextPane(1);
    quoted.set((await result) || "空");
  }
  return (
    <View class="flex-1">
      <TerminalWorkspace model={model} renderPane={FakePane} onSettings={() => {}} onSsh={() => {}} onTools={() => {}} />
      <View class="flex-row">
        <Button testID="report" onPress={() => {
          model.update("pty-1", { agent: { name: "codex", status: "blocked", description: "等待授权" } });
          model.update("pty-2", { agent: { name: "claude", status: "working" } });
        }}>报告</Button>
        <Button testID="clear" onPress={() => model.update(model.active()!.current, { agent: undefined })}>清除</Button>
        <Button testID="quote" onPress={() => quote(false)}>引用</Button>
        <Button testID="quote-switch" onPress={() => quote(true)}>切换</Button>
        <Text>{`选区 ${quoted()}`}</Text>
      </View>
      <If when={!!host.params.identities}>
        <Text>{`${model.current()?.id} ${model.current()?.backend ?? "pty"} ${model.current()?.sessionId ?? "新建"}`}</Text>
        <Text>{files()}</Text>
      </If>
      <Text>{`${model.state().tabs.length} 标签 ${model.running()} 进程`}</Text>
    </View>
  );
});
