// The scrollback and touch-keyboard guards run in the capture phase, before
// the controls can stop propagation. Panning is not a terminal gesture.
export function isViewportToolEvent(event: Event): boolean {
  return Boolean((event.target as Element | null)?.closest?.('.viewport-pan, .viewport-controls'));
}
