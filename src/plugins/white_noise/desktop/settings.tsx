import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const setting = {
  category: "plugins", title: "专注音效", keywords: "白噪音 白噪声 粉红噪声 棕噪声 播放 音量 定时停止 white noise sound focus",
} as const;

export function NoiseSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="white-noise" title={setting.title} target={props.target}
      description="在本机生成白噪声、粉红噪声或棕噪声。点击播放才会使用音频输出，停用会停止播放。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
