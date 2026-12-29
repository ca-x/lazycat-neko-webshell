import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const aiChatSetting = {
  category: "plugins", title: "AI 对话", keywords: "工具 聊天 模型配置 会话历史 服务 引用选区 上下文 OpenAI Anthropic plugins tools ai-chat",
} as const;

export function AiChatSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="ai-chat" title={aiChatSetting.title} target={props.target}
      description="可切换模型配置，手动引用选区或当前窗格上下文。历史默认仅在窗口中，不自动读取终端或执行命令。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
