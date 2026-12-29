import { cleanup, computed, resource } from "nsh";
import type { PluginHost } from "../../plugins/host";

/** Structural interface: only the desktop composition root imports the native extension. */
export interface DesktopPlugins {
  configure(enabled: string[]): Promise<void>;
  invoke(plugin: string, action: string, payload: string): Promise<string>;
}

type Registration = { bridge: DesktopPlugins; hosts: Map<string, PluginHost> };

export function configurePlugins(props: { bridge: DesktopPlugins; enabled?: readonly string[] }) {
  // An unrelated switch must not retire another tool's active request, draft or
  // timer. Never reuse a handle after its own disable, even on a fast re-enable.
  const settings = computed<Registration | undefined>(previous => {
    if (!props.enabled) return;
    const bridge = props.bridge;
    const hosts = new Map<string, PluginHost>();
    for (const id of props.enabled) {
      const kept = previous?.bridge === bridge && previous.hosts.get(id);
      const host: PluginHost = kept || {
        invoke(action, payload = {}) {
          if (available()?.get(id) !== host) return Promise.reject(new Error("Plugin disabled"));
          return bridge.invoke(id, action, JSON.stringify(payload));
        },
      };
      hosts.set(id, host);
    }
    return { bridge, hosts };
  });
  // The native surface applies changes in order. A new tool has no authority
  // until configure succeeds; a removed tool loses authority immediately.
  const configured = resource(settings, async options => {
    await options.bridge.configure([...options.hosts.keys()]);
    return options;
  });
  const active = computed(() => configured.state() === "ready" && configured() === settings()
    ? configured()?.hosts : undefined);
  const available = computed(() => {
    if (configured.state() === "errored") return;
    const current = settings()?.hosts;
    const ready = configured()?.hosts;
    return ready === current ? ready : new Map([...ready ?? []].filter(([id, host]) => current?.get(id) === host));
  });
  const host = (id: string) => computed(() => available()?.get(id));
  cleanup(() => { void props.bridge.configure([]).catch(() => {}); });
  return { active, host, failed: () => configured.state() === "errored", retry: configured.refetch };
}
