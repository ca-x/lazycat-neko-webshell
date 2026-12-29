import { cleanup, signal, View } from "nsh";
import { toast } from "nsh-longbridge";
import { LocalTerminal } from "neko-terminal-native";
import { TerminalStatusBar } from "../ui/TerminalStatusBar";
import type { PaneProps } from "./PaneSurface";
import type { Preferences } from "./preferences";

export function LocalPane(props: PaneProps & { prefs: Preferences; onFiles: () => void }) {
  const { id, ssh, zellij } = props.pane;
  const prefs = props.prefs;
  const source = ssh ? `SSH · ${ssh.name}` : zellij ? `Zellij · ${zellij.name}` : "本机";
  const notice = signal("正在启动…");
  const status = () => {
    const input = notice() || (props.suspended ? "暂停输入" : props.selected ? "可输入" : "点击输入");
    return [props.position, input, source].filter(Boolean).join(props.width < 360 ? "  " : " · ");
  };
  function finish(ended: string, message: string) {
    notice.set(message);
    props.update(id, { ended, agent: undefined });
  }
  cleanup(() => props.attach(id));
  return (
    <View class="flex-1 min-w-0 min-h-0">
      <LocalTerminal class="flex-1 min-h-0" ref={ref => props.attach(id, ref, {
          kind: ssh ? "ssh" : "local",
          label: ssh ? `SSH · ${ssh.target}${ssh.port ? ` · 端口 ${ssh.port}` : ""}` : "本机终端",
          file: (action, argument) => ref.file(action, argument),
        })} onFileDropped={() => { if (props.selected && !props.suspended) props.onFiles(); }} sshTarget={ssh?.target} sshPort={ssh?.port}
        zellijName={zellij?.name} zellijCreate={zellij?.create}
        selected={props.selected && !props.suspended} focusRequest={props.focusRequest}
        fontSize={prefs.font()} maple={prefs.face.value() === "maple"} palette={prefs.themes.patch()}
        lineHeight={prefs.lineHeight.value()} cursorStyle={prefs.cursorStyle.value()} cursorBlink={prefs.cursorBlink.value()}
        scrollback={prefs.scrollback.value()} onGrid={grid => props.update(id, { grid })}
        onProgram={agent => props.update(id, { agent: agent.name ? agent : undefined })}
        onStarted={() => notice.set("")}
        onExited={({ code }) => finish("已退出", `已退出，退出码 ${code}`)}
        onFailed={() => finish("异常", ssh ? "启动失败，请检查 OpenSSH 和主机配置" : zellij ? "Zellij 会话不可用，请刷新列表并核对名称" : "终端异常，请新建终端重试")}
        onInputResumed={() => notice.set("")}
        onInputDiscarded={() => void toast("切换焦点时有按键未发送，请检查输入。", { id: "terminal.input-discarded" })}
        onInputRejected={() => notice.set("输入未发送，请减小粘贴内容或稍后重试")} />
      <TerminalStatusBar active={props.selected && !!props.position} shortGrid={props.width < 360}
        grid={props.pane.grid ?? { cols: 0, rows: 0 }} status={status()} />
    </View>
  );
}
