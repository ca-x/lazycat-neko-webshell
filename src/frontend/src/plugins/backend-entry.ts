import type { PluginEntry } from "./host";

export type EntryResources = { refresh: () => void };
export function backendEntry(id: string) {
  return ({ refresh }: EntryResources): PluginEntry => {
    let enabled: boolean | undefined;
    return { id, configured(plugin) {
      if (enabled !== undefined && enabled !== plugin.enabled) refresh();
      enabled = plugin.enabled;
    } };
  };
}
export function renderSettings(): string { return ""; }
export function isSettingsOpen(): boolean { return false; }
