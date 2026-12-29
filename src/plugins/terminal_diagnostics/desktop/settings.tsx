import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const diagnosticsSetting = {
  category: "plugins", title: "会话诊断", keywords: "工具 终端诊断 标签 窗格 网格 信息 复制 plugins tools terminal-diagnostics",
} as const;

export function DiagnosticsSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="terminal-diagnostics" title={diagnosticsSetting.title} target={props.target}
      description="查看和复制本机标签、窗格、终端网格和客户端信息。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
