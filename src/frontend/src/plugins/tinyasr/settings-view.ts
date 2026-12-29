import type { PluginDescriptor } from "../../gen/lazycat/webshell/v1/capability_pb";
import type { Translate } from "../host";
import type { TinyAsrState } from "./controller";
import { languageNames } from "./catalog";
import { escapeAttr, escapeHtml } from "../../utils";

const busyMessages = {
  status: "asr.modelChecking", download: "asr.modelDownloading", upload: "tinyAsr.uploading",
  language: "tinyAsr.switching", remove: "asr.modelRemoving",
} as const;

export function renderTinyAsrSettings(plugin: PluginDescriptor, state: TinyAsrState | undefined, disabled: boolean, tr: Translate): string {
  const { status, operation, selected, confirmRemove, error } = state ?? {};
  const { models = [], active } = status ?? {};
  const installed = models.find(pack => pack.id === active?.modelId);
  const choice = models.find(pack => pack.id === selected);
  const off = disabled || !plugin.enabled || operation ? "disabled" : "";
  const languageName = languageNames(document.documentElement.lang.startsWith("zh") ? "zh-CN" : "en");
  const packName = (id: string) => id.split("-").map(languageName).join(" / ");
  const message = !plugin.enabled ? tr("tinyAsr.enableFirst")
    : operation ? tr(busyMessages[operation])
    : installed ? tr("tinyAsr.installed", { name: packName(installed.id) })
    : tr(status ? "asr.modelMissing" : "asr.modelUnknown");
  const button = (action: string, label: string, danger = false) => `<button type="button" class="command-button${danger ? " danger" : ""}" data-tinyasr-action="${action}" ${off}>${escapeHtml(label)}</button>`;
  const option = (value: string, label: string, current?: string) => `<option value="${escapeAttr(value)}" ${value === current ? "selected" : ""}>${escapeHtml(label)}</option>`;
  return `<div class="asr-model-settings tinyasr-settings" aria-busy="${Boolean(operation)}">
    <div class="asr-model-row">
      <div class="asr-model-summary"><strong role="status" aria-live="polite">${escapeHtml(message)}</strong></div>
      <div class="asr-model-actions">${confirmRemove
        ? button("remove", tr("asr.confirmRemove"), true) + button("cancel-remove", tr("action.cancel"))
        : button("status", tr("asr.refresh")) + (installed ? button("confirm-remove", tr("asr.remove"), true) : "")}</div>
    </div>
    ${installed && installed.languages.length > 1 ? `<label class="field"><span>${escapeHtml(tr("tinyAsr.language"))}</span>
      <select data-tinyasr-language ${off}>${installed.languages.map(lang => option(lang, languageName(lang), active?.language)).join("")}</select></label>` : ""}
    ${status && choice && !confirmRemove ? `<div class="asr-model-row">
      <label class="field"><span>${escapeHtml(tr("tinyAsr.pack"))}</span>
        <select data-tinyasr-pack ${off}>${models.map(pack => option(pack.id, `${packName(pack.id)} · ${(pack.compressedBytes / 1048576).toFixed(1)} MiB`, selected)).join("")}</select>
      </label>
      <div class="asr-model-actions">
        ${button("download", tr(installed ? "tinyAsr.replace" : "tinyAsr.download"))}
        ${button("upload", tr("tinyAsr.upload"))}
        <input type="file" data-tinyasr-file hidden accept=".tzf,.tzf.gz,.gz" ${off} />
      </div>
    </div>
    <p class="settings-help"><a href="${escapeAttr(status.source + choice.id)}.tzf.gz" target="_blank" rel="noopener noreferrer">${escapeHtml(tr("tinyAsr.source", { file: `${choice.id}.tzf.gz` }))}</a> · ${escapeHtml(tr("tinyAsr.importHelp"))}</p>` : ""}
    ${error ? `<p role="alert" class="settings-help">${escapeHtml(error)}</p>` : ""}
    ${plugin.enabled ? `<p class="settings-help">${escapeHtml(tr("tinyAsr.help"))}</p>` : ""}
    <p class="settings-help"><a href="./licenses/tinyasr-NOTICE.txt" target="_blank" rel="noopener noreferrer">${escapeHtml(tr("tinyAsr.credits"))}</a> · <a href="./licenses/tinyasr-GPL-3.0.txt" target="_blank" rel="noopener noreferrer">GPL-3.0</a> · <a href="https://github.com/ca-x/lazycat-neko-webshell/tree/v${escapeAttr(import.meta.env.VITE_APP_VERSION)}" target="_blank" rel="noopener noreferrer">${escapeHtml(tr("tinyAsr.code"))}</a></p>
  </div>`;
}
