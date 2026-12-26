const editingKeys = [
  { value: "left", icon: "arrow-left", name: "Left arrow" },
  { value: "up", icon: "arrow-up", name: "Up arrow" },
  { value: "down", icon: "arrow-down", name: "Down arrow" },
  { value: "right", icon: "arrow-right", name: "Right arrow" },
  { value: "backspace", icon: "delete", name: "Backspace" },
  { value: "enter", icon: "corner-down-left", name: "Enter" },
] as const;

export function renderMobileQuickBar(): string {
  return `
    <div class="mobile-keyboard-quick-keys mobile-keyboard-aux-keys">
      <button type="button" class="mobile-quick-key" data-mobile-shortcut="escape" aria-label="Escape">Esc</button>
      <button type="button" class="mobile-quick-key" data-mobile-shortcut="tab" aria-label="Tab">Tab</button>
      <button type="button" class="mobile-quick-key" data-mobile-shortcut="ctrl" data-mobile-modifier="ctrl" aria-pressed="false">Ctrl</button>
      <button type="button" class="mobile-quick-key" data-mobile-chord="ctrl-c" aria-label="Ctrl+C">Ctrl+C</button>
      <button type="button" class="mobile-quick-key" data-mobile-action="paste-clipboard" aria-label="Paste" data-i18n-aria="action.pasteClipboard">Ctrl+V</button>
      <button type="button" class="mobile-quick-key" data-mobile-chord="ctrl-z" aria-label="Ctrl+Z">Ctrl+Z</button>
      <button type="button" class="mobile-quick-key" data-mobile-shortcut="alt" data-mobile-modifier="alt" aria-pressed="false">Alt</button>
      <button type="button" class="mobile-quick-key" data-mobile-shortcut="shift" data-mobile-modifier="shift" aria-pressed="false">Shift</button>
    </div>
    <div class="mobile-keyboard-quick-keys mobile-keyboard-edit-keys">
      ${editingKeys.map(({ value, icon, name }) => `
        <button type="button" data-mobile-shortcut="${value}"${value === "enter" ? "" : ' data-mobile-repeat="true"'} aria-label="${name}" data-i18n-aria="mobileKeyboard.${value}">
          <i data-lucide="${icon}" aria-hidden="true"></i>
        </button>`).join("")}
    </div>
  `;
}
