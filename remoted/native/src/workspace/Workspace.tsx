import { computed, keymap, linkedSignal, platform, Text, View, windowSize, type JSX } from "nsh";
import { Icon } from "nsh-icon";
import { PanelLeft, Plus, Terminal } from "nsh-icon-lucide";
import { Button, Sheet, SheetContent, Tooltip } from "nsh-longbridge";
import { onSystemBack } from "../mobile/workspace";
import { SessionTabs } from "./SessionTabs";
import { Sidebar } from "./Sidebar";

export interface WorkspaceSession {
  /** Non-empty and stable within this workspace, independent of the display title. */
  id: string;
  title: string;
  paneCount?: number;
  ssh?: boolean;
  /** Reported identity and activity only. Never inferred from terminal output. */
  agent?: { name: string; status?: string; description?: string };
}

export interface WorkspaceProps {
  deviceName?: string;
  sessions: readonly WorkspaceSession[];
  active: string | null;
  onSelect: (id: string) => void;
  onCreate?: () => void;
  onRename?: (id: string) => void;
  actions?: JSX.Element;
  onSsh?: () => void;
  onTools?: () => void;
  timer?: string;
  onActivate?: (pressedId?: string) => void;
  onSettings?: () => void;
  onRemote?: () => void;
  onClose?: (id: string) => void;
  onBack?: () => boolean;
  shortcuts?: Record<string, () => void>;
  shortcutsBlocked?: () => boolean;
  /** The caller owns this persistent set of panes, including per-pane visibility. */
  children?: JSX.Element;
}

export function Workspace(props: WorkspaceProps) {
  const compact = computed(() => !platform.desktop || windowSize().width < 760);
  const drawer = linkedSignal(() => { compact(); return false; });
  const selected = computed(() => props.sessions.findIndex(session => session.id === props.active));
  const device = () => props.deviceName ?? (platform.desktop ? "本机" : "未选择设备");

  function select(id: string) {
    drawer.set(false);
    if (props.sessions.some(session => session.id === id)) props.onSelect(id);
  }

  function activate(id: string) {
    select(id);
    props.onActivate?.(id);
  }

  function settings() {
    drawer.set(false);
    props.onSettings?.();
  }

  function fromSidebar(action?: () => void) {
    drawer.set(false);
    action?.();
  }
  const sidebar = {
    onSsh: () => fromSidebar(props.onSsh), onTools: () => fromSidebar(props.onTools),
    onRemote: () => fromSidebar(props.onRemote),
  };

  function step(delta: number) {
    const count = props.sessions.length;
    if (selected() < 0 || count < 2) return;
    select(props.sessions[(selected() + delta + count) % count].id);
  }

  function wheel(delta: number) {
    if (drawer() || props.shortcutsBlocked?.()) return;
    step(delta);
    props.onActivate?.();
  }

  // Over-focused bindings also fire inside dialogs. Check at dispatch, not
  // mount, so even a pending native quit request protects the running PTY.
  const commands = {
    ...props.shortcuts,
    "ctrl+pageup": () => step(-1),
    "ctrl+pagedown": () => step(1),
  };
  for (const [key, run] of Object.entries(commands)) {
    keymap.bind(key, () => {
      if (!drawer() && !props.shortcutsBlocked?.()) run();
    }, { when: "always", overFocused: true });
  }
  // Sheet handles native cancel/back itself. Do not reserve Escape from a PTY.
  if (props.onBack) {
    const back = () => {
      if (!drawer()) return props.onBack?.() ?? false;
      drawer.set(false);
      return true;
    };
    if (platform.desktop) keymap.bind("escape", back);
    else onSystemBack(back);
  }

  return (
    <View class="flex-1 min-h-0 min-w-0 flex-row bg-background">
      <If when={!compact()}>
        <View class="w-56 shrink-0 border-r border-border bg-card" testID="workspace-sidebar">
          <Sidebar device={device()} sessions={props.sessions} active={props.active} onSelect={activate}
            onSsh={props.onSsh ? sidebar.onSsh : undefined} onTools={props.onTools ? sidebar.onTools : undefined}
            timer={props.timer} onRemote={props.onSettings && props.onRemote ? sidebar.onRemote : undefined}
            onSettings={props.onSettings ? settings : undefined} />
        </View>
      </If>
      <View class="flex-1 min-w-0 min-h-0">
        <View testID="workspace-tab-bar" class="shrink-0 flex-row items-center gap-1 px-1 border-b border-border">
          <If when={compact()}>
            <Sheet
              open={drawer()} onOpenChange={({ open }) => drawer.set(open)} accessibilityLabel="设备与会话"
              trigger={
                <Button variant="ghost" iconOnly class="min-h-12 min-w-12" accessibilityLabel="设备侧栏">
                  <Icon icon={PanelLeft} size={20} />
                </Button>
              }
            >
              <SheetContent side="left" showCloseButton={false} style={{ width: Math.max(0, Math.min(320, windowSize().width - 48)) }}>
                <Sidebar device={device()} sessions={props.sessions} active={props.active} onSelect={activate}
                  onSsh={props.onSsh ? sidebar.onSsh : undefined} onTools={props.onTools ? sidebar.onTools : undefined}
                  timer={props.timer} onRemote={props.onSettings && props.onRemote ? sidebar.onRemote : undefined}
                  onSettings={props.onSettings ? settings : undefined}
                  dismiss={() => drawer.set(false)} />
              </SheetContent>
            </Sheet>
          </If>
          <SessionTabs sessions={props.sessions} active={props.active} compact={compact()} onSelect={select}
            onClose={props.onClose} onActivate={props.onActivate} onRename={props.onRename} onStep={wheel} />
          <If when={props.onCreate}>
            <Button variant="ghost" iconOnly accessibilityLabel="新建终端" tooltip={<Tooltip>新建终端</Tooltip>}
              class={compact() ? "min-w-12 min-h-12" : ""} onPress={() => props.onCreate?.()}>
              <Icon icon={Plus} size={compact() ? 20 : 16} />
            </Button>
          </If>
          {props.actions}
          <If when={!props.onSettings && props.onRemote}>
            <Button variant="ghost" class={compact() ? "min-h-12 px-1" : ""}
              onPress={() => props.onRemote?.()}>远程终端</Button>
          </If>
        </View>
        {/* TabsContent unmounts inactive panels. Keep the caller's VT tree outside all navigation branches. */}
        <View class="flex-1 min-h-0 min-w-0" style={{ display: selected() < 0 ? "none" : "flex" }}>
          {props.children}
        </View>
        <If when={selected() < 0}>
          <View class="flex-1 items-center justify-center gap-2 px-3">
            <Icon icon={Terminal} size={24} class="text-muted-foreground" />
            <Text class="text-base text-foreground">{props.sessions.length ? "请选择会话" : "暂无终端会话"}</Text>
          </View>
        </If>
      </View>
    </View>
  );
}
