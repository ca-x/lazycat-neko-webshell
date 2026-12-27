import { mount, platform, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { Workspace, type WorkspaceSession } from "./Workspace";

// Local state in a child, not its parent: remounting the slot loses the count.
function Panes() {
  const edits = signal(0);
  return <Button onPress={() => edits.set(edits() + 1)}>{`保留 ${edits()}`}</Button>;
}

function Fixture() {
  const sessions = signal<WorkspaceSession[]>([{ id: "a", title: "甲" }, { id: "b", title: "乙" }]);
  const active = signal<string | null>("a");
  const backs = signal(0);
  let serial = 0;
  function create() {
    const id = `new-${++serial}`;
    sessions.set([...sessions(), { id, title: `终端 ${serial}` }]);
    active.set(id);
  }
  function close(id: string) {
    sessions.set(sessions().filter(session => session.id !== id));
    if (id === active()) active.set(sessions()[0]?.id ?? null);
  }
  function toggleAgent() {
    sessions.set(sessions().map(session => session.id !== active() ? session : {
      ...session, agent: session.agent ? undefined : { name: "测试助手", status: "等待输入" },
    }));
  }
  return (
    <View class="flex-1">
      <Workspace deviceName={platform.desktop ? undefined : "测试设备"} sessions={sessions()} active={active()}
        onSelect={active.set} onCreate={platform.desktop ? create : undefined}
        onClose={platform.desktop ? close : undefined} onBack={() => { backs.set(backs() + 1); return true; }}>
        <Panes />
        <Button onPress={toggleAgent}>切换报告</Button>
        <Button onPress={() => active.set(null)}>取消选择</Button>
      </Workspace>
      <Text>{`当前 ${active() ?? "无"} 返回 ${backs()}`}</Text>
    </View>
  );
}

mount(Fixture);
