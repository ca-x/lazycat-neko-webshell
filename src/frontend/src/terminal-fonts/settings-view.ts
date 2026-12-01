import type { Settings } from "../types";
import { FONT_HINT_TARGETS } from "./options";

export function renderTerminalFontRenderingSettings(): string {
  return `
    <div class="font-rendering-options">
      <label class="switch">
        <input id="fontLigatures" type="checkbox" />
        <span data-i18n="setting.fontLigatures">Font ligatures</span>
      </label>
      <label class="switch">
        <input id="fontHinting" type="checkbox" />
        <span data-i18n="setting.fontHinting">Font hinting</span>
      </label>
      <label class="field font-hint-target">
        <span data-i18n="field.fontHintTarget">Hinting target</span>
        <select id="fontHintTarget">
          ${FONT_HINT_TARGETS.map(({ id, labelKey }) => `<option value="${id}" data-i18n="${labelKey}">${id}</option>`).join("")}
        </select>
      </label>
      <p class="settings-help" data-i18n="setting.fontRenderingHelp"></p>
    </div>`;
}

export function syncTerminalFontRenderingSettings(root: HTMLElement, settings: Pick<Settings, "fontLigatures" | "fontHinting" | "fontHintTarget">) {
  root.querySelector<HTMLInputElement>("#fontLigatures")!.checked = settings.fontLigatures;
  root.querySelector<HTMLInputElement>("#fontHinting")!.checked = settings.fontHinting;
  const target = root.querySelector<HTMLSelectElement>("#fontHintTarget")!;
  target.disabled = !settings.fontHinting;
  target.value = settings.fontHintTarget;
}
