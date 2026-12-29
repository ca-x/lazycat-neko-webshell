import { host, mount, signal, Text, View } from "nsh";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";
import { plugin } from "./entry";

// Scripted local list responses and captured user intent only. No PTY or native CLI.
mount(() => {
  const replies = (host.params.replies ?? []) as { value?: unknown; delay?: number }[];
  const log = signal<string[]>([]);
  const record = (value: string) => log.update(items => [...items, value]);
  const bridge: PluginHost = {
    async invoke(action, payload = {}) {
      record(`${action} ${JSON.stringify(payload)}`);
      const reply = replies.shift();
      if (reply?.delay) await new Promise(resolve => setTimeout(resolve, reply.delay));
      if (!reply?.value) throw new Error("unavailable");
      return JSON.stringify(reply.value);
    },
  };
  const enabled = signal(true);
  host.on<boolean>("enabled", enabled.set);
  const Panel = plugin.mount({
    host: () => enabled() ? bridge : undefined,
    session: { tabs: 0, panes: 0, running: 0, cols: 0, rows: 0, fontSize: 0, theme: "" },
    badge: () => {},
    openZellij: host.params.noPort ? undefined : (name, create) => record(JSON.stringify([name, create])),
  });
  return (
    <View class="flex-1 p-4">
      <Text>{`调用 ${log().join(" / ") || "无"}`}</Text>
      <Panel />
    </View>
  );
});
