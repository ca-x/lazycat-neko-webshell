import { mount } from "nsh";
import { isAvailable, Window } from "nsh/desktop";
import { ReplayView } from "./src/ui/ReplayView";

// Keep read-only UI tests independent of the app's real terminal entry.
mount(() => isAvailable ? (
  <Window id="main" title="小橘终端" defaultSize={{ width: 1100, height: 760 }} minSize={{ width: 320, height: 220 }}>
    {ReplayView}
  </Window>
) : <ReplayView />);
