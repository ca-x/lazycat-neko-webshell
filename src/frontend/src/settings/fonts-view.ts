import { renderTerminalFontRenderingSettings } from "../terminal-fonts/settings-view";
import { renderSettingsSectionIntro } from "./navigation-view";
import { renderSettingsDisclosure } from "./disclosure-view";

export function renderFontsSettingsView(): string {
  return `
            <section class="settings-section" id="fontSettingsRootPanel" data-settings-panel="fonts" role="tabpanel" aria-labelledby="settings-tab-fonts" hidden>
              ${renderSettingsSectionIntro("fonts")}
              <label class="field">
                <span data-i18n="field.font">Font</span>
                <select id="fontFamily"></select>
              </label>
              <div class="settings-tabs settings-sub-tabs" id="fontTabs" role="tablist" aria-label="Fonts" data-i18n-aria="section.fonts">
                <button type="button" id="font-settings-tab" role="tab" aria-selected="true" aria-controls="fontSettingsPanel" data-font-tab="font-settings" data-i18n="tab.fontSettings">Font settings</button>
                <button type="button" id="font-upload-tab" role="tab" aria-selected="false" tabindex="-1" aria-controls="fontUploadPanel" data-font-tab="font-upload" data-i18n="tab.fontUpload">Manage fonts</button>
              </div>
              <div class="settings-tab-panel" id="fontSettingsPanel" data-font-panel="font-settings" role="tabpanel" aria-labelledby="font-settings-tab">
                <div class="font-preview" id="fontPreview" aria-label="Font preview" data-i18n-aria="field.fontPreview">
                  <span data-i18n="app.title">Neko Webshell</span>
                  <code>λ ~/app $ ls -la --color=auto 0123456789</code>
                </div>
                <label class="field">
                  <span><span data-i18n="field.fontSize">Font size</span> <output id="fontSizeValue"></output></span>
                  <input id="fontSize" type="range" min="11" max="22" step="1" />
                </label>
                ${renderSettingsDisclosure({ id: "font-rendering", title: "settings.group.fontRendering", description: "settings.group.fontRenderingHelp", content: `
                <label class="field">
                  <span><span data-i18n="field.lineHeight">Line height</span> <output id="lineHeightValue"></output></span>
                  <input id="lineHeight" type="range" min="1.05" max="1.6" step="0.01" />
                </label>
                <div id="fontRenderingSettings">${renderTerminalFontRenderingSettings()}</div>
                ` })}
              </div>
              <div class="settings-tab-panel" id="fontUploadPanel" data-font-panel="font-upload" role="tabpanel" aria-labelledby="font-upload-tab" hidden>
                <div class="font-actions">
                  <label class="file-button">
                    <input id="fontUpload" type="file" accept=".woff,.woff2,.ttf,.otf,font/woff,font/woff2,font/ttf,font/otf" />
                    <i data-lucide="upload" aria-hidden="true"></i>
                    <span data-i18n="action.uploadFont">Upload font</span>
                  </label>
                  <button class="command-button" id="removeFont" type="button">
                    <i data-lucide="trash-2" aria-hidden="true"></i>
                    <span data-i18n="action.removeFont">Remove font</span>
                  </button>
                </div>
              </div>
              <p id="fontStatus" class="field-status" role="status"></p>
            </section>

  `;
}
