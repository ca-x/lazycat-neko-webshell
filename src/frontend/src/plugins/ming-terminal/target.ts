import type { Instance } from "../../gen/lazycat/webshell/v1/capability_pb";
import type { RuntimeInfo } from "../../runtime";
import type { TerminalTab } from "../../types";
import { instanceSelector, isRunningInstance } from "../../workspace-selection.ts";

export type ShareTarget = { selector: string; pane: string };
export type Selection = { runtime: RuntimeInfo; instance?: Instance; tab?: TerminalTab };

// The server verifies ownership and the live Agent binding. Never fall back to
// a different pane, a display label, a session ID or a browser workspace ID.
export function selectedShareTarget({ runtime, instance, tab }: Selection): ShareTarget | undefined {
  const kind = instance?.kind as unknown;
  if (runtime.mode !== "lightos" || !runtime.lightosFeaturesEnabled
    || (kind !== 1 && kind !== "INSTANCE_KIND_LIGHTOS") || !isRunningInstance(instance)
    || !tab || tab.closing) return;
  const selector = instanceSelector(instance);
  const pane = tab.panes.find(item => item.id === tab.activePaneId);
  if (!/^[^@:\s/\\]+@[^@:\s/\\]+$/.test(selector) || selector.startsWith("-") || selector.endsWith("@ssh")
    || tab.selector !== selector || pane?.selector !== selector || !/^pane-[1-9]\d*$/.test(pane.workspacePaneId) || !pane.sessionId
    || pane.sessionBackend !== "webshell" || pane.programKind || pane.terminalReplyAuthority !== "server"
    || pane.connectionState !== "connected" || pane.sessionStatus !== "running"
    || pane.closing || pane.exited || pane.processExitObserved || pane.workspaceRefreshPending) return;
  return { selector, pane: pane.workspacePaneId };
}

export function matchesTarget(target: ShareTarget | undefined, status: Partial<ShareTarget>): boolean {
  return !!target && target.selector === status.selector && target.pane === status.pane;
}
