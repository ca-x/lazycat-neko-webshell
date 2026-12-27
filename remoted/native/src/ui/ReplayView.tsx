import { cleanup, keymap, platform, signal, View } from "nsh";
import type { SharedScreenRef } from "neko-terminal-native";
import { onSystemBack, safeAreaPadding } from "../mobile/workspace";
import { enter, layout, leave, shell } from "../session/replay";
import { ReplayToolbar, type ReplayState } from "./ReplayToolbar";
import { TerminalStatusBar } from "./TerminalStatusBar";
import { TerminalViewport } from "./TerminalViewport";

export function ReplayView() {
  const state = signal<ReplayState>("starting");
  const canZoom = signal(false);
  const zoomed = signal(false);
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
    if (screen === view) return;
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

  function back() {
    if (zoomed()) zoomed.set(false);
    else if (state() === "fullscreen") advance();
    else return false;
    return true;
  }

  if (platform.desktop) keymap.bind("escape", back);
  else onSystemBack(back);

  return (
    <View class="flex-1 min-w-0 min-h-0 bg-background" style={platform.desktop ? undefined : safeAreaPadding()}>
      <ReplayToolbar
        state={state()}
        onPress={advance}
        canZoom={canZoom()}
        zoomed={zoomed()}
        onZoom={() => zoomed.update(value => !value)}
      />
      <TerminalViewport
        grid={layout}
        attach={attach}
        zoomed={zoomed()}
        onCanZoomChange={available => {
          canZoom.set(available);
          if (!available) zoomed.set(false);
        }}
      />
      <TerminalStatusBar status="本地回放 · 只读" grid={layout} />
    </View>
  );
}
