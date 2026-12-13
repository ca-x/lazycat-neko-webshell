export function bindBackendMenuKeyboard(trigger: HTMLButtonElement, menu: HTMLElement, close: () => void) {
  trigger.setAttribute("aria-controls", menu.id);
  const choices = () => Array.from(menu.querySelectorAll<HTMLButtonElement>("button:enabled"));
  trigger.addEventListener("click", event => {
    if (!menu.hidden && event.detail === 0) choices()[0]?.focus();
  });
  trigger.addEventListener("keydown", event => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    if (menu.hidden) trigger.click();
    choices().at(event.key === "ArrowDown" ? 0 : -1)?.focus();
  });
  menu.addEventListener("keydown", event => {
    if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
      trigger.focus();
      return;
    }
    if (!(event.target instanceof HTMLButtonElement)) return;
    const items = choices();
    const current = items.indexOf(event.target);
    if (current < 0) return;
    const next = { Home: 0, End: -1, ArrowDown: (current + 1) % items.length, ArrowUp: current - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    items.at(next)?.focus();
  });
}
