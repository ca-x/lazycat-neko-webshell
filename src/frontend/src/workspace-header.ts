import type { ShellElements } from "./shell";
import type { Tone } from "./types";

// Compare with the DOM: target selection and connection events can also update it.
export function syncWorkspaceHeader(
  elements: Pick<ShellElements, "emptyState" | "targetLabel" | "instanceStatusDot">,
  next: { empty: boolean; target: string; status: string; title: string },
) {
  const { emptyState, targetLabel, instanceStatusDot } = elements;
  const hidden = !next.empty;
  if (emptyState.hidden !== hidden) emptyState.hidden = hidden;
  if (targetLabel.textContent !== next.target) targetLabel.textContent = next.target;
  if (instanceStatusDot.dataset.status !== next.status) instanceStatusDot.dataset.status = next.status;
  if (document.title !== next.title) document.title = next.title;
}

export function syncStatusLine(line: HTMLElement, message: string, tone: Tone) {
  if (line.textContent !== message) line.textContent = message;
  if (line.dataset.tone !== tone) line.dataset.tone = tone;
}
