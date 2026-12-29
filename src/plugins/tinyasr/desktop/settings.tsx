import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const setting = {
  category: "plugins", title: "离线听写", keywords: "TinyASR 语音识别 麦克风 AI 语言包 模型 下载 导入 录音 dictation",
} as const;

export function SpeechSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="tinyasr" title={setting.title} target={props.target}
      description="在终端工具中下载或导入 TinyASR 模型，然后在 AI 对话中听写。录音只在本机处理。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
