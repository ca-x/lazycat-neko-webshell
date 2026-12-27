import { signal, View } from "nsh";
import { LocalTerminal } from "neko-terminal-native";
import { TerminalStatusBar } from "../ui/TerminalStatusBar";

interface LocalPaneProps {
  id: string;
  fontSize: number;
  maple: boolean;
  palette?: string;
  selected: boolean;
  suspended: boolean;
  focusRequest: number;
  onFinish: (id: string, status: string) => void;
}

export function LocalPane(props: LocalPaneProps) {
  const grid = signal({ cols: 0, rows: 0 });
  const status = signal("正在启动本机终端…");

  function exited({ code }: { code: number }) {
    status.set(`本机 · 已退出，退出码 ${code}`);
    props.onFinish(props.id, "已退出");
  }

  function failed() {
    status.set("本机终端异常，请新建终端重试");
    props.onFinish(props.id, "异常");
  }

  // A hidden terminal stays mounted: its PTY, scrollback and current directory
  // survive navigation. Only removing its stable key retires the shell.
  return (
    <View testID={`pane-${props.id}`} class="flex-1 flex-col min-h-0 min-w-0" style={props.selected ? undefined : { display: "none" }}>
      <LocalTerminal class="flex-1 min-h-0" selected={props.selected && !props.suspended} focusRequest={props.focusRequest}
        fontSize={props.fontSize} maple={props.maple} palette={props.palette} onGrid={grid.set}
        onStarted={() => status.set("本机 · 可输入")} onExited={exited} onFailed={failed}
        onInputResumed={() => status.set("本机 · 可输入")}
        onInputRejected={() => status.set("输入未发送，请减小粘贴内容或稍后重试")} />
      <TerminalStatusBar grid={grid()} status={status()} />
    </View>
  );
}
