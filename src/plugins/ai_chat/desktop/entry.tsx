import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { aiChatSetting, AiChatSettings } from "./settings";
import { mountChat } from "./controller";
import { ChatPanel } from "./panel";

export const plugin: DesktopPlugin = {
  width: 608,
  setting: aiChatSetting,
  Settings: AiChatSettings,
  mount({ host, quoteSelection, dictation }) {
    const chat = mountChat(host, quoteSelection, dictation);
    return () => <ChatPanel chat={chat} />;
  },
};
