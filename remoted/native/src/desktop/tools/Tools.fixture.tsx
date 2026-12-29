import { host, mount, signal, Text, View } from "nsh";
import { Button, Toaster } from "nsh-longbridge";
import { Tools } from "./Tools";
import type { DesktopPlugins } from "./bridge";

// Scripted replies, not another implementation of the plugins. No native extension,
// shell, disk, desktop window, network or system notification service is involved.
mount(() => {
  const open = signal(false);
  const timer = signal("");
  const pomodoro = signal(host.params.pomodoro !== false);
  const diagnostics = signal(host.params.diagnostics !== false);
  const empty = signal(false);
  const log = signal<string[]>([]);
  const replies = host.params.replies as { value?: unknown; delay?: number }[];
  let index = 0;
  let failConfigure = !!host.params.failConfigure;
  const bridge: DesktopPlugins = {
    async configure(enabled) {
      log.update(items => [...items, `configure ${enabled.includes("pomodoro")} ${enabled.includes("terminal-diagnostics")}`]);
      if (failConfigure) { failConfigure = false; throw new Error("configure"); }
    },
    async invoke(plugin, action, payload) {
      log.update(items => [...items, `${plugin}/${action} ${payload}`]);
      const response = replies[index++];
      if (response?.delay) await new Promise(resolve => setTimeout(resolve, response.delay));
      if (response?.value == null) throw new Error("invoke");
      return JSON.stringify(response.value);
    },
  };
  host.on<boolean>("pomodoro", pomodoro.set);
  host.on<boolean>("diagnostics", diagnostics.set);
  host.on<boolean>("empty", empty.set);
  return (
    <View class="flex-1">
      <Button onPress={() => open.set(true)}>打开工具</Button>
      <Text>{`按钮 ${timer() || "空闲"}`}</Text>
      <Each of={log()}>{item => <Text>{item()}</Text>}</Each>
      <Toaster />
      <Tools bridge={bridge} open={open()} onClose={() => open.set(false)} onBadge={timer.set}
        onManage={() => { open.set(false); log.update(items => [...items, "manage plugins"]); }}
        enabled={[...(pomodoro() ? ["pomodoro"] : []), ...(diagnostics() ? ["terminal-diagnostics"] : [])]}
        tabs={empty() ? 0 : 3} panes={empty() ? 0 : 5} running={empty() ? 0 : 4}
        cols={112} rows={38} fontSize={empty() ? 0 : 16} theme={empty() ? "" : "Catppuccin Mocha"} />
    </View>
  );
});
