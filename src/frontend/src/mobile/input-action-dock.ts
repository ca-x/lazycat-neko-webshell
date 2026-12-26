import type { ShellElements } from "../shell";

// Move the same surface so file inputs, recording state and handlers survive a resize.
export function syncInputActionDock(elements: Pick<ShellElements, "topbar" | "mobileShortcuts" | "terminalInputActionsSurface">) {
  const surface = elements.terminalInputActionsSurface;
  const mobile = document.body.classList.contains("mobile-controls-enabled");
  const dock = mobile
    ? elements.mobileShortcuts.querySelector(".mobile-keyboard-toolbar")
    : elements.topbar.querySelector(".topbar-actions");
  if (!dock || surface.parentElement === dock) return;
  if (mobile) dock.querySelector(".mobile-keyboard-toolbar-actions")?.before(surface);
  else dock.prepend(surface);
}
