import { computed, effect, linkedSignal, resource } from "nsh";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";

export const kinds = [
  { value: "white", title: "白噪声" },
  { value: "pink", title: "粉红噪声" },
  { value: "brown", title: "棕噪声" },
] as const;

interface Settings {
  kind: typeof kinds[number]["value"];
  volume: number;
  minutes: number;
}

interface State extends Settings {
  status: "idle" | "starting" | "playing" | "elapsed" | "failed";
  remainingMs: number | null;
  error: string | null;
}

function read(json: string): State {
  const state = JSON.parse(json);
  const valid = (n: number, max: number) => Number.isInteger(n) && n >= 0 && n <= max;
  if (!["idle", "starting", "playing", "elapsed", "failed"].includes(state?.status) ||
      !kinds.some(item => item.value === state.kind) || !valid(state.volume, 100) || !valid(state.minutes, 180) ||
      (state.status === "playing" && state.minutes > 0 && !valid(state.remainingMs, state.minutes * 60_000))) {
    throw new Error("Unexpected focus sound state");
  }
  return state;
}

interface Command {
  plugin: PluginHost;
  action: "state" | "start" | "update" | "stop";
  payload?: Settings;
}

export function observeNoise(host: () => PluginHost | undefined) {
  const command = linkedSignal<Command | undefined>(() => {
    const plugin = host();
    return plugin && { plugin, action: "state" };
  });
  const reply = resource(command, async ({ plugin, action, payload }) => ({
    plugin, state: read(await plugin.invoke(action, payload)),
  }));
  const state = computed(() => reply()?.plugin === host() ? reply()?.state : undefined);
  const busy = () => reply.loading() && command()?.action !== "state";
  const failed = () => reply.state() === "errored";
  const active = () => state()?.status === "starting" || state()?.status === "playing";
  function invoke(action: Command["action"], payload?: Settings) {
    const plugin = host();
    if (plugin && !busy()) command.set({ plugin, action, payload });
  }
  const refresh = () => invoke("state");
  // Poll only the mounted panel. An action may supersede a pending read, never
  // the other way around. Closing the panel does not cancel the native timer.
  effect(() => {
    if (reply.state() !== "ready" || !active()) return;
    const timer = setTimeout(refresh, state()?.status === "starting" ? 200 : 1000);
    return () => clearTimeout(timer);
  });
  function change(patch: Partial<Settings>, action: "update" | "start" = "update") {
    const current = state();
    if (!current || failed()) return;
    const { kind, volume, minutes } = current;
    invoke(action, { kind, volume, minutes, ...patch });
  }
  return { state, busy, active, failed, refresh, change,
    start: () => change({}, "start"), stop: () => invoke("stop") };
}
