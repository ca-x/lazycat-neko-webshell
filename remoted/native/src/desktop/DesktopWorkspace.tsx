import { effect, signal, View } from "nsh";
import { Toaster } from "nsh-longbridge";
import { Backends } from "./backends/Backends";
import { ManagedPane } from "./backends/ManagedPane";
import { desktopPlugins, managedSessions } from "neko-terminal-native";
import { protocol } from "./protocol";
import { preferences } from "./preferences";
import { Settings } from "./Settings";
import { LocalPane } from "./LocalPane";
import { RemotePanel } from "./RemotePanel";
import { localWorkspace } from "./local-workspace";
import { TerminalWorkspace } from "./TerminalWorkspace";
import { SshProfiles } from "./ssh/SshProfiles";
import { Tools } from "./tools/Tools";

export function DesktopWorkspace(props: { isConfirming: () => boolean; onRunningChange: (count: number) => void }) {
  const prefs = preferences();
  const links = protocol();
  const model = localWorkspace();
  const timer = signal("");
  type Dialog = "settings" | "plugins" | "remote" | "ssh" | "tools" | "files" | "backends";
  const dialog = signal<Dialog>();
  // Replace tools with settings in one update; don't briefly resume PTY input.
  function open(name: Dialog, from?: Dialog) {
    if (props.isConfirming() || dialog() !== from) return;
    if (name === "settings" || name === "plugins") links.openSettings();
    dialog.set(name);
  }
  const filesEnabled = () => !!prefs.enabledPlugins()?.includes("file-transfer");
  const files = () => { if (filesEnabled()) open("files"); };
  const tools = () => dialog() === "tools" || dialog() === "files";
  const close = () => dialog.set(undefined);
  const settings = () => open("settings");
  effect(() => props.onRunningChange(model.running()));
  return (
    <View class="flex-1 min-w-0 min-h-0">
      <TerminalWorkspace model={model} suspended={!!dialog()} isConfirming={props.isConfirming}
        renderPane={pane => pane.pane.backend === "hc" || pane.pane.backend === "herdr"
          ? <ManagedPane {...pane} prefs={prefs} onFiles={files} /> : <LocalPane {...pane} prefs={prefs} onFiles={files} />}
        onBackends={() => open("backends")} onFiles={filesEnabled() ? files : undefined}
        shortcuts={{ ...prefs.zoomKeys, "mod+,": settings }} onSettings={settings}
        onSsh={() => open("ssh")} onTools={() => open("tools")} timer={timer()}
        onRemote={links.received() ? () => open("remote") : undefined} />
      <Toaster />
      <Settings prefs={prefs} protocol={links} open={dialog() === "settings" || dialog() === "plugins"}
        initialCategory={dialog() === "plugins" ? "plugins" : "appearance"} onClose={close} />
      <SshProfiles open={dialog() === "ssh"} onClose={close} onConnect={profile => {
        if (dialog() !== "ssh" || props.isConfirming()) return;
        model.create(profile);
        close();
      }} />
      <Backends open={dialog() === "backends"} current={model.current()?.backend ?? "pty"} onClose={close}
        layouts={model.layouts} edit={(...args) => managedSessions.edit(...args)} list={backend => managedSessions.list(backend)} onCreate={(backend, id, label) => {
          if (dialog() !== "backends" || props.isConfirming()) return;
          model.create(undefined, backend, id, label);
          close();
        }} />
      <Tools open={tools()} showFiles={dialog() === "files"} filePort={model.filePort} onClose={() => { if (tools()) close(); }}
        openZellij={(name, create) => {
          if (!tools() || props.isConfirming() || !prefs.enabledPlugins()?.includes("zellij")) return;
          model.openZellij(name, create);
          close();
        }}
        onManage={() => { if (tools()) open("plugins", dialog()); }} bridge={desktopPlugins} onBadge={timer.set}
        enabled={prefs.enabledPlugins()} quoteSelection={model.quoteSelection}
        tabs={model.state().tabs.length} panes={model.state().panes.length} running={model.running()}
        cols={model.current()?.grid?.cols ?? 0} rows={model.current()?.grid?.rows ?? 0}
        fontSize={prefs.font()} theme={prefs.themes.selected()?.label ?? "默认"} />
      <RemotePanel filesEnabled={filesEnabled()} open={dialog() === "remote"} onClose={close} />
    </View>
  );
}
