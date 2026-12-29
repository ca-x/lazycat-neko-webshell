import { computed, effect, linkedSignal, resource, signal, untracked, wakeCount } from "nsh";
import { dismissToast, toast } from "nsh-longbridge";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";

const reminder = "pomodoro.complete";

// Public projection of src/plugins/pomodoro/engine.rs. Never synthesize a task or
// change its status here: even at the deadline the manager must reconcile it.
interface PomodoroState {
  status: "idle" | "running" | "completed";
  durationMinutes: number;
  totalRounds: number;
  currentRound: number;
  startedAtMs: number;
  deadlineMs: number;
  notificationId?: string;
}

function readState(json: string): PomodoroState {
  const state = JSON.parse(json);
  if (!["idle", "running", "completed"].includes(state?.status) ||
      ![state.durationMinutes, state.totalRounds, state.currentRound, state.startedAtMs, state.deadlineMs]
        .every(n => Number.isSafeInteger(n) && n >= 0)) throw new Error("Unexpected PomodoroState");
  return state;
}

export function clock(ms: number) {
  const seconds = Math.ceil(ms / 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;
}

interface Invocation {
  plugin: PluginHost;
  action: "state" | "start" | "stop" | "dismiss";
  payload?: object;
}

/** The workspace owns this renderer even when no tool panel is visible. */
export function mountPomodoro(host: () => PluginHost | undefined, onTimer: (text: string) => void) {
  // A new registration always reads state. It must not replay a previous action
  // or render a late response from a retired registration.
  const command = linkedSignal<Invocation | undefined>(() => {
    const plugin = host();
    return plugin && { plugin, action: "state" };
  });
  const reply = resource(command, async ({ plugin, action, payload }) => ({
    plugin, state: readState(await plugin.invoke(action, payload)),
  }));
  const state = computed(() => reply()?.plugin === host() ? reply()?.state : undefined);
  const busy = reply.loading;
  const failed = () => reply.state() === "errored";
  const minutes = linkedSignal<number | null>(() => state()?.durationMinutes ?? null);
  const rounds = linkedSignal<number | null>(() => state()?.totalRounds ?? null);
  const remaining = signal(0);

  function request(action: Invocation["action"], payload?: object) {
    const plugin = host();
    if (plugin && !busy()) command.set({ plugin, action, payload });
  }
  // A failed action may have reached the manager. Re-read, never replay it.
  const refresh = () => request("state");

  // Only the display ticks locally. The manager, not the clock, confirms completion.
  effect(() => {
    const task = state();
    if (task?.status !== "running" || failed()) {
      untracked(() => onTimer(""));
      return;
    }
    wakeCount();
    const deadline = task.deadlineMs;
    let timer: number | undefined;
    function tick() {
      const ms = Math.max(0, deadline - Date.now());
      remaining.set(ms);
      onTimer(clock(ms));
      if (ms > 0) timer = setTimeout(tick, ms % 1000 || 1000);
      else refresh();
    }
    // Avoid a tight loop if the manager still sees a running task at zero.
    if (untracked(remaining) === 0 && deadline <= Date.now()) timer = setTimeout(refresh, 1000);
    else untracked(tick);
    return () => clearTimeout(timer);
  });

  let announced: string | undefined;
  effect(() => {
    const task = state();
    if (!task) return;
    if (task.status !== "completed") {
      announced = undefined;
      return;
    }
    const key = task.notificationId ?? String(task.deadlineMs);
    if (key !== announced) {
      announced = key;
      void toast("专注结束", { id: reminder, description: `已完成第 ${task.currentRound} 轮`, duration: 8000 });
    }
    return () => dismissToast(reminder);
  });

  function start() {
    const task = state();
    if (!task || task.status === "running") return;
    const currentRound = task.status === "completed" && task.currentRound < task.totalRounds ? task.currentRound + 1 : 1;
    return request("start", { minutes: minutes(), rounds: rounds(), currentRound });
  }
  return { state, minutes, rounds, remaining, busy, failed, refresh, start,
    stop: () => request("stop"), dismiss: () => request("dismiss") };
}
