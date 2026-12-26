import { createElement, icons } from "lucide";

// Lucide keeps data-lucide on the resulting SVG. Only <i> elements are pending.
export function updateIcons(root: ParentNode = document) {
  for (const placeholder of root.querySelectorAll<HTMLElement>("i[data-lucide]")) {
    renderIcon(placeholder, placeholder.dataset.lucide!);
  }
}

export function setIconName(element: Element, name: string) {
  if (element.getAttribute("data-lucide") !== name) renderIcon(element, name);
}

function renderIcon(element: Element, name: string) {
  if (!/^[\w-]+$/.test(name)) return;
  const key = name.replace(/(?:^|[-_]+)([a-z0-9])/gi, (_, letter: string) => letter.toUpperCase());
  const icon = icons[key as keyof typeof icons];
  if (!Array.isArray(icon)) return;
  const svg = createElement(icon);
  for (const { name, value } of element.attributes) svg.setAttribute(name, value);
  const previous = element.getAttribute("data-lucide");
  if (previous && !/\s/.test(previous)) svg.classList.remove(`lucide-${previous}`);
  svg.setAttribute("data-lucide", name);
  svg.classList.add("lucide", `lucide-${name}`);
  if (!element.getAttributeNames().some(attr => attr.startsWith("aria-") || attr === "role" || attr === "title")) {
    svg.setAttribute("aria-hidden", "true");
  }
  element.replaceWith(svg);
}
