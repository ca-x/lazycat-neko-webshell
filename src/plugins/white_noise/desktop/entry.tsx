import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { NoisePanel } from "./panel";
import { NoiseSettings, setting } from "./settings";

export const plugin: DesktopPlugin = {
  setting, Settings: NoiseSettings,
  // The Rutis instance owns playback. A visible panel only observes and controls it.
  mount({ host }) { return () => <NoisePanel host={host} />; },
};
