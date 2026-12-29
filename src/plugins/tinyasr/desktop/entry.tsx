import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { setting, SpeechSettings } from "./settings";
import { bindDictation } from "./dictation";
import { ModelPanel } from "./panel";

export const plugin: DesktopPlugin = {
  width: 522, setting, bindDictation, Settings: SpeechSettings,
  mount({ host }) { return () => <ModelPanel host={host} />; },
};
