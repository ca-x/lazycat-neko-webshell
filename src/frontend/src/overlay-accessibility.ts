const focusableSelector = 'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], summary, [tabindex="0"]';

export function bindOverlayAccessibility(root: HTMLElement, settingsPage: HTMLElement) {
  function setModality(modality: "pointer" | "keyboard") {
    if (root.dataset.overlayInput !== modality) root.dataset.overlayInput = modality;
  }
  document.addEventListener("pointerdown", () => setModality("pointer"), true);
  document.addEventListener("keydown", (event) => {
    setModality("keyboard");
    if (!(event.target instanceof Element)) return;
    const standalone = event.target.closest<HTMLElement>("[data-dialog-keys]");
    const dialog = standalone ?? event.target.closest<HTMLElement>('[aria-modal="true"]');
    if (!dialog) return;
    if (standalone) {
      // The shared notification/confirmation surface has its own Escape handlers.
      if (event.key === "Escape" && !(dialog instanceof HTMLDialogElement)) return;
      event.stopImmediatePropagation();
    } else if (settingsPage.hidden || !settingsPage.contains(dialog)) {
      return;
    }
    if (!standalone && event.key === "Escape" && !dialog.classList.contains("settings-dialog")) {
      const dismiss = dialog.querySelector<HTMLButtonElement>("[data-overlay-dismiss]");
      if (dismiss) {
        event.preventDefault();
        event.stopImmediatePropagation();
        dismiss.click();
      }
      return;
    }
    if (event.key !== "Tab") return;
    const controls = Array.from(dialog.querySelectorAll<HTMLElement>(focusableSelector))
      .filter((control) => control.tabIndex >= 0 && control.checkVisibility() && !control.closest("[inert]"));
    const first = controls[0];
    const last = controls.at(-1);
    if (!first || !last) return;
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }, true);
}
