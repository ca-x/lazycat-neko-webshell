import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const pomodoroSetting = {
  category: "plugins", title: "番茄钟", keywords: "工具 番茄时钟 计时 专注 时长 轮数 plugins tools pomodoro timer",
} as const;

export function PomodoroSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="pomodoro" title={pomodoroSetting.title} target={props.target}
      description="设置专注时长和轮数，到时在终端内提醒。停用会结束当前计时。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
