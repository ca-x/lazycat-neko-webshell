import { cleanup, signal, View } from "nsh";
import { ManagedTerminal, type ManagedTerminalRef } from "neko-terminal-native";
import { TerminalStatusBar } from "../../ui/TerminalStatusBar";
import type { PaneProps } from "../PaneSurface";
import type { Preferences } from "../preferences";
import { appendPath, RemoteInput } from "../RemoteInput";

export function ManagedPane(props: PaneProps & { prefs: Preferences; onFiles: () => void }) {
  const { id, backend, sessionId } = props.pane;
  const source = backend === "hc" ? "Herdr Core" : "Herdr";
  const api = signal<ManagedTerminalRef>();
  const draft = signal("");
  const input = signal(false);
  const focus = signal(0);
  const notice = signal(sessionId ? "正在接入…" : "正在创建…");
  const selected = () => props.selected && !props.suspended;
  const status = () => [props.position, source, notice() || (selected() ? "关闭仅断开" : "暂停输入")].filter(Boolean).join(" · ");
  function finish(ended: string, message: string) {
    input.set(false);
    notice.set(message);
    props.attach(id);
    props.update(id, { ended });
  }
  cleanup(() => props.attach(id));
  return (
    <View class="flex-1 min-w-0 min-h-0">
      {/* A native canvas press need not move OS focus away from the other
          pane's keyboard. Select the model before arming this pane. */}
      <View class="flex-1 min-h-0" focusable onPress={() => { props.activate(); focus.update(n => n + 1); }}>
        <ManagedTerminal class="flex-1 min-h-0" backend={backend!} sessionId={sessionId} selected={selected()}
          fontSize={props.prefs.font()} palette={props.prefs.themes.patch()}
          ref={ref => {
            api.set(ref);
            props.attach(id, undefined, { kind: "local", label: `本机 · ${source}`,
              file: (action, argument) => ref.file(action, argument), append: text => appendPath(draft, text) });
          }}
          onGrid={grid => props.update(id, { grid })}
          onFileDropped={() => { if (selected()) props.onFiles(); }}
          onCreated={event => props.update(id, { sessionId: event.id })}
          onStarted={() => { input.set(true); notice.set(""); }}
          onExited={({ code }) => finish("已退出", `已退出，退出码 ${code}`)}
          onFailed={({ message }) => finish("异常", message)} />
      </View>
      <If when={api() && input()}>
        <RemoteInput api={api()!} managed={{ draft, width: props.width, active: selected(), focus: props.focusRequest + focus() }} />
      </If>
      <TerminalStatusBar active={props.selected && !!props.position} shortGrid={props.width < 360}
        grid={props.pane.grid ?? { cols: 0, rows: 0 }} status={status()} />
    </View>
  );
}
