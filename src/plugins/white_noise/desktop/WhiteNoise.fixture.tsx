import { computed, host, mount, Scroll, signal, Text } from "nsh";
import { configurePlugins } from "../../../../remoted/native/src/desktop/tools/bridge";
import { plugin } from "./entry";

// Script the native boundary, never import the extension or open an audio device.
mount(() => {
  const visible = signal(true);
  const enabled = signal(host.params.enabled !== false);
  const steps = host.params.steps as { value?: object; delay?: number }[];
  const log = signal<{ name: string; data: unknown }[]>([]);
  function record(name: string, data: unknown) {
    log.update(items => [...items, { name, data }]);
  }
  let index = 0;
  const registry = configurePlugins({
    get enabled() { return enabled() ? ["white-noise"] : []; },
    bridge: {
      async configure(ids) { record("configure", ids); },
      async invoke(plugin, action, payload) {
        record("invoke", { plugin, action, payload: JSON.parse(payload) });
        const step = steps[index++];
        if (step?.delay) await new Promise(resolve => setTimeout(resolve, step.delay));
        if (!step?.value) throw new Error("unavailable");
        return JSON.stringify(step.value);
      },
    },
  });
  const ready = computed(() => registry.active()?.has("white-noise"));
  const Panel = plugin.mount({
    host: registry.host("white-noise"), badge: () => {},
    session: { tabs: 0, panes: 0, running: 0, cols: 0, rows: 0, fontSize: 0, theme: "" },
  });
  const Settings = plugin.Settings;
  host.on<boolean>("visible", visible.set);
  return (
    <Scroll class="flex-1" contentClass="gap-3 p-4">
      <Settings enabled={enabled()} onChange={enabled.set} />
      <If when={ready() && visible()}><Panel /></If>
      <Text>{`调用 ${JSON.stringify(log())}`}</Text>
    </Scroll>
  );
});
