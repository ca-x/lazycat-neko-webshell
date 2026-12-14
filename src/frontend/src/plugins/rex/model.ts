import type { TerminalPane } from "../../types";

type Choice = { id: string; label?: string; window?: string; windowId?: string; layer?: string; rect?: number[]; focused?: boolean; zoomed?: boolean };
export type RexDetails = { title?: string; cwd?: string; process?: string; pid?: number; exit?: number; rows: number; columns: number; clients: number };
export type RexState = { history?: string; passive?: boolean; notice?: string; details?: RexDetails; type: "rex-state"; session: string; block: string; sessions: Choice[]; panes: Choice[] };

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
