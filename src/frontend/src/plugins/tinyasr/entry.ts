import "../asr/model.css";
import "./styles.css";
import type { PluginDescriptor } from "../../gen/lazycat/webshell/v1/capability_pb";
import type { PluginSettingsViewState } from "../../plugin-views";
import type { createTinyAsrController } from "./controller";
import { settingsDisabled, type PluginEntry } from "../host";
import { renderTinyAsrSettings } from "./settings-view";
export type EntryResources = { controller: ReturnType<typeof createTinyAsrController> };
export function createEntry(resources: EntryResources): PluginEntry {
  return { id: "tinyasr", configured: plugin => resources.controller.configured(plugin.enabled) };
}
export function renderSettings(plugin: PluginDescriptor, state: PluginSettingsViewState): string {
  return renderTinyAsrSettings(plugin, state.tinyAsr, settingsDisabled(plugin, state), state.tr);
}
export function isSettingsOpen(): boolean { return false; }
