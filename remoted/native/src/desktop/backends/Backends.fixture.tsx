import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { type Backend, Backends } from "./Backends";

type Reply = { rows?: { id: string; label: string }[]; error?: string; delay?: number };

// Only the parent contract: no terminal, native extension, storage or transport.
mount(() => {
  const open = signal(false);
  const current = signal<Backend>((host.params.current ?? "pty") as Backend);
  const calls = signal<string[]>([]);
  const record = (call: string) => calls.update(log => [...log, call]);
  const replies = (host.params.replies ?? []) as Reply[];
  host.on<Backend>("current", current.set);

  async function list(backend: string) {
    record(`list ${backend}`);
    const reply = replies.shift();
    if (!reply) throw new Error("意外的列表请求");
    if (reply.delay) await new Promise(resolve => setTimeout(resolve, reply.delay));
    if (reply.error) throw new Error(reply.error);
    return reply.rows ?? [];
  }

  return (
    <View class="flex-1">
      <Button onPress={() => open.set(true)}>打开终端</Button>
      <Text>{`调用 ${calls().join(" / ") || "无"}`}</Text>
      <Backends open={open()} current={current()} list={list}
        edit={async (id, rev, action, value) => {
          record(`edit ${id} ${rev} ${action}:${value}`);
          if (host.params.fail) throw new Error("unconfirmed");
          return id;
        }}
        layouts={host.params.layouts ? {
          capture: (backend, name) => ({ backend, name, active: 0, tabs: [{ title: "测试", maximized: false,
            root: "11111111-1111-4111-8111-111111111111", current: "11111111-1111-4111-8111-111111111111" }] }),
          restore: item => record(`restore ${item.backend} ${item.name}`),
        } : undefined}
        onClose={() => { record("close"); open.set(false); }}
        onCreate={(...args) => {
          record(JSON.stringify(args));
          if (!host.params.keepOpen) open.set(false);
        }} />
    </View>
  );
});
