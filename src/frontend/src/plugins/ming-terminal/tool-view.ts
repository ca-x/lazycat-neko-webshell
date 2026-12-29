import type { MessageKey } from "../../i18n";
import { escapeAttr, escapeHtml } from "../../utils.ts";
import type { Translate } from "../host";
import { hubUrl, type ShareRequest, type ShareStatus } from "./api.ts";
import type { ToolState } from "./controller.ts";
import { matchesTarget } from "./target.ts";

function approvalPage(status: ShareStatus, hub: string) {
  const { code, verificationUri } = status;
  // The SDK's public comparison code selects the approval screen. Accept
  // exactly its canonical URL, never a polling secret or terminal invitation.
  if (!verificationUri || !code || !/^SDK(?:-[0-9A-F]{4}){3}$/.test(code)) return;
  const base = verificationUri.split(/[?#]/, 1)[0];
  const url = hubUrl(base);
  if (!url || (hub.trim() && hubUrl(hub.trim())?.origin !== url.origin)) return;
  try {
    if (decodeURIComponent(url.href).toUpperCase().includes(code)) return;
  } catch { return; }
  if (verificationUri !== `${base}?sdk=${code}`) return;
  url.searchParams.set("sdk", code);
  return url;
}

export function renderShareTool(state: ToolState, tr: Translate): string {
  const { status, target, busy } = state;
  const text = (key: MessageKey) => escapeHtml(tr(key));
  const disabled = busy ? "disabled" : "";
  const button = (action: ShareRequest["action"], key: MessageKey, style = "", blocked = false) =>
    `<button type="button" class="command-button ${style}" data-share="${action}" ${blocked ? "disabled" : disabled}>${text(key)}</button>`;
  const detail = (key: MessageKey, value: string) =>
    `<div class="ming-detail"><span>${text(key)}</span><code dir="ltr" translate="no">${escapeHtml(value)}</code></div>`;
  const help = (key: MessageKey) => `<p class="settings-help">${text(key)}</p>`;
  const selected = status && matchesTarget(target, status);

  function pairing(share: ShareStatus) {
    const { pending, paired, hostFingerprint, invitation } = share;
    const viewer = pending ?? paired;
    const fingerprints = `${hostFingerprint ? detail("plugin.mingTerminal.host", hostFingerprint) : ""}
      ${viewer ? detail("plugin.mingTerminal.viewer", viewer.fingerprint) : ""}`;
    const uploads = `${text("action.pluginFileUpload")} → <code dir="ltr" translate="no">~/MingUploads/</code> (≤ 64 MiB)`;
    if (paired) return `${fingerprints}
      <strong>${text(paired.operate ? "remote.operate" : "remote.readOnly")} · ${text(share.connected ? "status.connected" : "remote.disconnected")}</strong>
      ${paired.files ? `<span>${uploads}</span>` : help("remote.noFiles")}
      ${button("revoke", "plugin.mingTerminal.revoke", "danger")}`;
    if (pending) return `<strong>${text("remote.pending")}</strong>${fingerprints}
      ${!hostFingerprint ? help("plugin.mingTerminal.missingHost") : ""}
      ${selected && hostFingerprint ? `
        <label class="switch"><input type="checkbox" name="verified" autocomplete="off" ${disabled}><span>${text("plugin.mingTerminal.verified")}</span></label>
        <label class="switch"><input type="checkbox" name="operate" autocomplete="off" ${disabled}><span>${text("plugin.mingTerminal.operate")}</span></label>
        <label class="switch"><input type="checkbox" name="files" autocomplete="off" disabled><span>${uploads}</span></label>
        ${button("approve", "plugin.mingTerminal.approveRead", "primary", true)}` : ""}
      ${button("reject", "remote.reject")}`;
    return `${selected ? `${fingerprints}${help("plugin.mingTerminal.pairHelp")}
      ${invitation ? detail("plugin.mingTerminal.invitation", invitation) : ""}
      ${button("invite", invitation ? "plugin.mingTerminal.replace" : "plugin.mingTerminal.invite", invitation ? "" : "primary")}` : ""}
      ${button("revoke", "plugin.mingTerminal.cancelInvite")}`;
  }

  function content(share: ShareStatus) {
    if (share.state === "off") return `
      ${target ? `${detail("plugin.mingTerminal.target", `${target.selector} · ${target.pane}`)}
        <label class="field"><span>${text("plugin.mingTerminal.hub")}</span>
          <input name="hub" type="url" inputmode="url" autocomplete="off" spellcheck="false" maxlength="2048" placeholder="https://hub.example" value="${escapeAttr(state.hub)}" ${disabled}>
        </label>
        ${help("plugin.mingTerminal.hubHelp")}
        ${button("start", "plugin.mingTerminal.start", "primary")}` : help("plugin.mingTerminal.select")}
      ${button("forget", "plugin.mingTerminal.forget")}`;
    const page = share.state === "enrolling" && selected ? approvalPage(share, state.hub) : undefined;
    return `
      ${share.selector && share.pane ? detail("plugin.mingTerminal.bound", `${share.selector} · ${share.pane}`) : ""}
      ${!selected ? help("plugin.mingTerminal.changed") : ""}
      ${share.state === "enrolling" && selected ? `
        ${help("plugin.mingTerminal.enrollHelp")}
        ${share.code ? detail("plugin.mingTerminal.comparison", share.code) : ""}
        ${page ? `<a class="command-button primary" href="${escapeAttr(page.href)}" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">${text("plugin.mingTerminal.visit")} · ${escapeHtml(page.host)} <i data-lucide="external-link"></i></a>` : help("plugin.mingTerminal.badLink")}` : ""}
      ${share.state === "ready" ? pairing(share) : ""}
      ${share.message ? `<p class="field-status" role="status" data-tone="${share.state === "error" ? "error" : "neutral"}">${escapeHtml(share.message)}</p>` : ""}
      ${button("stop", "plugin.mingTerminal.stop", "danger")}`;
  }

  return `<section class="plugin-tool ming-terminal" data-ming-terminal aria-busy="${busy}">
    <div class="plugin-tool-head">
      <div class="settings-group-title">${text("plugin.mingTerminal.name")}</div>
      <span class="network-badge" role="status">${text(busy ? "status.working" : status ? `plugin.mingTerminal.${status.state}` : "remote.unavailable")}</span>
    </div>
    ${help("plugin.mingTerminal.description")}
    ${state.error ? `<p class="field-status" data-tone="error" role="alert">${text(state.error)}</p>` : ""}
    ${status ? content(status) : ""}
    ${button("status", "action.refresh")}
  </section>`;
}
