import type { PluginJsonInvoker } from "../invoke-json";
import { ASR_PLUGIN_TIMEOUT_MS } from "../asr/providers";
import { errorMessage } from "../../utils";
import type { Translate } from "../host";
import { modelStatus, type ModelStatus } from "./catalog";

type Operation = "status" | "download" | "upload" | "remove" | "language";
export type TinyAsrState = {
  status?: ModelStatus;
  selected: string;
  operation?: Operation;
  error: string;
  confirmRemove: boolean;
};

async function upload(file: File, signal: AbortSignal) {
  const response = await fetch("/api/plugins/tinyasr/model", {
    method: "POST", body: file, headers: { "Content-Type": "application/octet-stream" },
    redirect: "error", signal: AbortSignal.any([signal, AbortSignal.timeout(ASR_PLUGIN_TIMEOUT_MS)]),
  });
  if (!response.ok) throw new Error((await response.text()).slice(0, 512) || `HTTP ${response.status}`);
  return modelStatus(await response.json());
}

export function createTinyAsrController(options: { root: HTMLElement; invoke: PluginJsonInvoker; refresh: () => void; tr: Translate }) {
  const initial = (): TinyAsrState => ({ selected: "", error: "", confirmRemove: false });
  let state = initial();
  let lifetime: AbortController | undefined;
  async function request(operation: Operation, metadata: Record<string, string> = {}, file?: File) {
    const signal = lifetime?.signal;
    if (!signal || state.operation) return;
    state = { ...state, operation, error: "", confirmRemove: false };
    options.refresh();
    try {
      const status = file ? await upload(file, signal) : modelStatus(await options.invoke("tinyasr", "", operation, metadata));
      if (signal.aborted) return;
      state.status = status;
      state.selected = status.active?.modelId ?? (status.models.some(pack => pack.id === state.selected) ? state.selected : status.models[0].id);
    } catch (error) {
      if (!signal.aborted) state.error = errorMessage(error);
    } finally {
      if (!signal.aborted) { state.operation = undefined; options.refresh(); }
    }
  }
  options.root.addEventListener("click", event => {
    const button = event.target instanceof Element ? event.target.closest<HTMLButtonElement>("[data-tinyasr-action]") : null;
    if (!button || button.disabled || !lifetime || state.operation) return;
    const action = button.dataset.tinyasrAction;
    if (action === "upload") options.root.querySelector<HTMLInputElement>("[data-tinyasr-file]")?.click();
    else if (action === "confirm-remove" || action === "cancel-remove") {
      state.confirmRemove = action === "confirm-remove";
      options.refresh();
    } else if (action === "download") void request(action, { modelId: state.selected });
    else if (action === "status" || (action === "remove" && state.confirmRemove)) void request(action);
  });
  options.root.addEventListener("change", event => {
    const field = event.target;
    if (!lifetime || state.operation || !(field instanceof HTMLInputElement || field instanceof HTMLSelectElement) || field.disabled) return;
    if (field.hasAttribute("data-tinyasr-pack")) {
      state.selected = field.value;
      state.error = "";
      options.refresh();
    } else if (field.hasAttribute("data-tinyasr-language") && state.status?.active) {
      void request("language", { modelId: state.status.active.modelId, language: field.value });
    } else if (field instanceof HTMLInputElement && field.hasAttribute("data-tinyasr-file")) {
      const file = field.files?.[0];
      field.value = "";
      if (!file) return;
      if (!state.status?.models.some(pack => file.size === pack.bytes || file.size === pack.compressedBytes)) {
        state.error = options.tr("tinyAsr.invalidFile");
        options.refresh();
        return;
      }
      void request("upload", {}, file);
    }
  });
  return {
    state: (): TinyAsrState => ({ ...state }),
    configured(enabled: boolean) {
      if (enabled === Boolean(lifetime)) return;
      lifetime?.abort();
      lifetime = enabled ? new AbortController() : undefined;
      state = initial();
      if (enabled) void request("status");
    },
  };
}
