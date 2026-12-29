export function renderSettingsSearch(): string {
  return `<search class="settings-search">
    <div class="settings-search-field">
      <i data-lucide="search" aria-hidden="true"></i>
      <input id="settingsSearch" type="search" autocomplete="off" spellcheck="false" placeholder=" "
        role="combobox" aria-autocomplete="list" aria-expanded="false" aria-controls="settingsResults" data-i18n-aria="settings.search" />
      <span class="settings-search-hint" aria-hidden="true" data-i18n="settings.search"></span>
      <button type="button" class="icon-button" data-search-clear data-i18n-aria="settings.clearSearch" hidden>
        <i data-lucide="x" aria-hidden="true"></i>
      </button>
    </div>
    <div class="settings-search-popup" hidden>
      <div id="settingsResults" role="listbox" data-i18n-aria="settings.search"></div>
      <p role="status" data-i18n="settings.searchEmpty" hidden></p>
    </div>
  </search>`;
}
