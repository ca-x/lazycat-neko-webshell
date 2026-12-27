import { cleanup, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { SharedScreen, type SharedScreenRef } from "neko-terminal-native";
import { enter, layout, leave, shell } from "./src/session/replay";
import { ReplayToolbar, type ReplayState } from "./src/ui/ReplayToolbar";

function App() {
  const state = signal<ReplayState>("starting");
  let screen: SharedScreenRef | undefined;
  cleanup(() => { screen = undefined; });

  async function start(view: SharedScreenRef) {
    state.set("starting");
    try {
      const ready = await view.begin(layout.cols, layout.rows);
      if (view !== screen) return;
      if (!ready) return state.set("error");
      view.observe(shell);
      state.set("shell");
    } catch {
      if (view === screen) state.set("error");
    }
  }

  function attach(view: SharedScreenRef) {
    screen = view;
    // Ref callbacks can precede the native mount commit.
    queueMicrotask(() => { if (screen === view) void start(view); });
  }

  function advance() {
    if (!screen || state() === "starting") return;
    if (state() === "error") return void start(screen);
    const exiting = state() === "fullscreen";
    screen.observe(exiting ? leave : enter);
    state.set(exiting ? "shell" : "fullscreen");
  }

  return (
    <View class="flex-1 bg-background">
      <ReplayToolbar state={state()} onPress={advance} />
      <SharedScreen class="flex-1" ref={attach} />
      <View class="px-3 py-2 border-t border-border">
        {state() === "error" ? (
          <Text class="text-xs text-destructive">无法加载终端回放</Text>
        ) : (
          <Text class="text-xs text-muted-foreground">{`${layout.cols} 列 · ${layout.rows} 行`}</Text>
        )}
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main" title="小橘终端" defaultSize={{ width: 960, height: 640 }} minSize={{ width: 320, height: 220 }}>
    {App}
  </Window>
));
