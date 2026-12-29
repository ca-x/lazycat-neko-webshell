import { platform, Text } from "nsh";
import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { Sessions, unsupported } from "./panel";

const supported = platform.os === "linux" || platform.os === "macos";

export const plugin: DesktopPlugin = {
  setting: { category: "plugins", title: "Zellij", keywords: "本机 会话 终端 新建 接入 工具 plugins zellij" },
  Settings(props) {
    return <Toggle name="zellij" title="Zellij" target={props.target} checked={props.enabled} onChange={props.onChange}
      description={supported ? "列出本机 Zellij 会话，按名称新建或接入运行中的会话。" : unsupported} />;
  },
  mount({ host, openZellij }) {
    return () => {
      if (!supported) return <Text class="text-sm text-muted-foreground">{unsupported}</Text>;
      if (!openZellij) return <Text class="text-sm text-muted-foreground">当前窗口无法打开本机 Zellij 终端。</Text>;
      return <If when={host()}>{current => <Sessions host={current()} open={openZellij} />}</If>;
    };
  },
};
