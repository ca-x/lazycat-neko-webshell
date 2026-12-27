import { Toaster } from "nsh-longbridge";
import { protocol } from "./protocol";
import { ProtocolPrompt } from "./ProtocolSettings";
import { effect, platform, signal, View } from "nsh";
import { Workspace, type WorkspaceSession } from "../workspace/Workspace";
import { preferences } from "./preferences";
import { Settings } from "./Settings";
import { LocalPane } from "./LocalPane";
import { RemotePanel } from "./RemotePanel";

interface LocalSession extends WorkspaceSession { ended?: boolean }

export function DesktopWorkspace(props: { isConfirming: () => boolean; onRunningChange: (count: number) => void }) {
  let serial = 0;
  function newTab(): LocalSession {
    serial += 1;
    return { id: `local-${serial}`, title: `终端 ${serial}` };
  }

  const prefs = preferences();
  const links = protocol();
  const focus = signal(0);
  const settings = signal(false);
  const remote = signal(false);
  const modal = () => props.isConfirming() || settings() || links.prompt() || remote();
  const openRemote = () => { if (!modal()) remote.set(true); };
  const openSettings = () => { if (!modal()) { links.openSettings(); settings.set(true); } };
  const activate = () => focus.update(n => n + 1);
  const first = newTab();
  const sessions = signal([first]);
  const active = signal<string | null>(first.id);

  effect(() => props.onRunningChange(sessions().filter(tab => !tab.ended).length));

  function create() {
    if (modal()) return;
    const next = newTab();
    sessions.update(items => [...items, next]);
    active.set(next.id);
  }

  function close(id: string) {
    if (modal()) return;
    const index = sessions().findIndex(tab => tab.id === id);
    if (index < 0) return;
    const remaining = sessions().filter(tab => tab.id !== id);
    sessions.set(remaining);
    if (active() === id) active.set((remaining[index] ?? remaining[index - 1])?.id ?? null);
  }

  function finish(id: string, status: string) {
    sessions.update(items => items.map(tab => tab.id === id ? { ...tab, ended: true, title: `${tab.title} · ${status}` } : tab));
  }

  const modifier = platform.os === "macos" ? "cmd" : "ctrl+shift";
  const shortcuts = {
    ...prefs.zoomKeys,
    "mod+,": openSettings,
    [`${modifier}+t`]: create,
    [`${modifier}+w`]: () => { const id = active(); if (id) close(id); },
  };

  return (
    <View class="flex-1 min-w-0 min-h-0">
      <Workspace sessions={sessions()} active={active()} onCreate={create} onSelect={active.set} onClose={close}
        onRemote={platform.os === "linux" ? openRemote : undefined}
        onActivate={activate} onSettings={openSettings} shortcuts={shortcuts} shortcutsBlocked={modal}>
        <Each of={sessions()} key={tab => tab.id}>
          {tab => <LocalPane fontSize={prefs.font()} maple={prefs.face.value() === "maple"} palette={prefs.themes.patch()}
            id={tab().id} selected={active() === tab().id} suspended={remote()}
            focusRequest={focus()} onFinish={finish} />}
        </Each>
      </Workspace>
      <Toaster />
      <ProtocolPrompt model={links} onDismiss={activate} />
      <Settings prefs={prefs} protocol={links} open={settings()} onClose={() => { settings.set(false); activate(); }} />
      <RemotePanel open={remote()} onClose={() => { remote.set(false); activate(); }} />
    </View>
  );
}
