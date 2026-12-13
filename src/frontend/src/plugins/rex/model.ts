import type { TerminalPane } from "../../types";

type Choice = { id: string; label?: string; window?: string };
export type RexState = { type: "rex-state"; session: string; block: string; sessions: Choice[]; panes: Choice[] };

export function choiceLabel(item: Choice, index: number): string {
  return [item.window, item.label || item.id].filter(Boolean).join(" · ") + ` (${index + 1})`;
}

export function selectionKey(pane: TerminalPane): string {
  return `neko:rex:${JSON.stringify([pane.selector, pane.sessionId, pane.workspacePaneId])}`;
}

export function rexInput(pane: TerminalPane, block: string | undefined, data: string): boolean {
  if (!block || pane.replaying || pane.closing || pane.socket?.readyState !== WebSocket.OPEN) return false;
  pane.socket.send(JSON.stringify({ type: "rex-input", block, data }));
  return true;
}
