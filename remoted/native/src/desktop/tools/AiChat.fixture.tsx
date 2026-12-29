import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { Tools } from "./Tools";
import type { DesktopPlugins } from "./bridge";
import { localWorkspace } from "../local-workspace";

type Step = { value?: object; delay?: number; input?: string; model?: string; history?: { user: string; assistant: string }[] };

async function answer(step: Step | undefined) {
  if (step?.delay) await new Promise(resolve => setTimeout(resolve, step.delay));
  if (!step?.value) throw new Error("fixture rejection");
  return JSON.stringify(step.value);
}

// Exercise the generated native page through its real host adapter, never the
// extension. Record only operation names, numeric handles and history counts.
mount(() => {
  const open = signal(true);
  const initial = host.params.allTools ? ["pomodoro", "ai-chat", "terminal-diagnostics", "tinyasr"]
    : host.params.voiceOnly ? ["tinyasr"] : host.params.voice ? ["ai-chat", "tinyasr"] : ["ai-chat"];
  const enabled = signal(initial);
  const trace = signal<string[]>([]);
  const steps = (host.params.steps ?? []) as Step[];
  const voiceSteps = (host.params.voiceSteps ?? []) as Step[];
  const selections = (host.params.selections ?? []) as (string | null)[];
  const contexts = (host.params.contexts ?? []) as (string | null)[];
  const workspace = localWorkspace();
  const pane = workspace.current()!.id;
  async function quote(rows: (string | null)[], kind: string) {
    trace.update(items => [...items, kind]);
    if (host.params.slowSelection) await new Promise(resolve => setTimeout(resolve, 500));
    return rows.length ? rows.shift()! : "";
  }
  workspace.attach(pane, {
    quoteSelection: () => quote(selections, "quote"), quoteContext: () => quote(contexts, "context"),
    async search() { return 0; }, findMatch() {}, scrollToEdge() {}, selectAll() {}, clearHistory() {},
  });
  host.on("switchPane", () => { workspace.divide("right"); workspace.focus(pane); });
  host.on("ended", () => workspace.update(pane, { ended: "已退出" }));
  let next = 0;
  const bridge: DesktopPlugins = {
    async configure(ids) {
      if (!ids.length) trace.update(rows => [...rows, "disabled"]);
    },
    invoke(plugin, action, json) {
      const payload = JSON.parse(json);
      if (plugin === "tinyasr") {
        const fields = ["state", "cancel", "finish"].includes(action) ? "id" : action === "language" ? "language,modelId"
          : action === "download" ? "modelId" : "";
        const label = Object.keys(payload).sort().join(",") === fields
          ? [action, payload.id, payload.modelId, payload.language].filter(Boolean).join(" ") : "protocol mismatch";
        trace.update(rows => [...rows, label]);
        if (action === "cancel") return Promise.resolve('{"status":"idle"}');
        return answer(voiceSteps.shift());
      }
      const handle = action === "state" || action === "cancel";
      const chat = action === "chat";
      const fields = handle ? "id" : chat ? "apiKey,baseUrl,history,input,model,provider" : "apiKey,baseUrl,model,provider";
      const step = action === "cancel" ? undefined : steps[next++];
      if (plugin !== "ai-chat" || !["models", "chat", "test", "state", "cancel"].includes(action) ||
          Object.keys(payload).sort().join(",") !== fields || (handle && !Number.isSafeInteger(payload.id)) ||
          (step?.input !== undefined && step.input !== payload.input) ||
          (step?.model !== undefined && step.model !== payload.model) ||
          (step?.history && (step.history.length !== payload.history?.length || step.history.some(({ user, assistant }, i) =>
            user !== payload.history[i]?.user || assistant !== payload.history[i]?.assistant)))) {
        trace.update(rows => [...rows, "protocol mismatch"]);
        return Promise.reject(new Error("protocol mismatch"));
      }
      const label = handle ? `${action} ${payload.id}` : chat ? `chat ${payload.history.length}` : action;
      trace.update(rows => [...rows, label]);
      if (action === "cancel") return Promise.resolve('{"status":"idle"}');
      return answer(step);
    },
  };
  host.on<boolean>("enabled", on => enabled.set(on ? initial : []));
  host.on("disableVoice", () => enabled.set(["ai-chat"]));
  host.on("other", () => enabled.set(["ai-chat", "terminal-diagnostics"]));
  return (
    <View class="flex-1">
      <Button onPress={() => open.set(true)}>打开 AI</Button>
      <Text>{`调用 ${trace().join(" / ") || "无"}`}</Text>
      <Tools bridge={bridge} enabled={enabled()} open={open()} onClose={() => open.set(false)} onManage={() => {}}
        quoteSelection={workspace.quoteSelection} onBadge={() => {}} tabs={3} panes={4} running={2} cols={82} rows={23} fontSize={14} theme="fixture" />
    </View>
  );
});
