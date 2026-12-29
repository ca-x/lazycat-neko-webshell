import { computed, linkedSignal, signal, View, type JSX, type Size } from "nsh";
import { Workspace, type WorkspaceProps } from "../workspace/Workspace";
import { FindBar } from "./FindBar";
import type { LocalWorkspace, LocalTab, Viewport } from "./local-workspace";
import { arrange, parentSplit } from "./pane-layout";
import { PaneSurface, type PaneProps } from "./PaneSurface";
import { CloseTab, RenameTab } from "./TabDialogs";
import { keys, TerminalMenu } from "./TerminalMenu";

interface TerminalWorkspaceProps extends Pick<WorkspaceProps, "onSsh" | "onRemote" | "onTools" | "onSettings" | "timer" | "shortcuts"> {
  model: LocalWorkspace;
  renderPane: (props: PaneProps) => JSX.Element;
  suspended?: boolean;
  onFiles?: () => void;
  onBackends?: () => void;
  isConfirming?: () => boolean;
}

export function TerminalWorkspace(props: TerminalWorkspaceProps) {
  const model = props.model;
  const focus = signal(0);
  const activate = () => focus.update(n => n + 1);
  const menu = signal(false);
  const closing = signal<LocalTab>();
  const renaming = signal<LocalTab>();
  // A selection happens before DropdownMenu closes. Only invalidate a search
  // on a different pane/dialog, never on that trailing menu-close event.
  const scope = computed(() => props.suspended || closing() || renaming() || props.isConfirming?.()
    ? undefined : model.active()?.current);
  const finding = linkedSignal<Viewport | undefined>(() => { scope(); return undefined; });
  const modal = () => !!(props.suspended || closing() || renaming() || menu());
  const blocked = () => modal() || !!finding() || !!props.isConfirming?.();
  const dismiss = () => {
    closing.set(undefined);
    renaming.set(undefined);
    finding.set(undefined);
    activate();
  };

  const tab = (id: string) => model.state().tabs.find(t => t.id === id);
  function close(id: string) {
    const target = tab(id);
    if (!target) return;
    if (typeof target.root === "string") {
      model.closeTab(id);
      activate();
    } else closing.set(target);
  }
  const size = signal<Size>({ width: 0, height: 0 });
  const layout = computed(() => arrange(model.active(), size()));
  const split = computed(() => {
    const active = model.active();
    if (!active) return;
    const parent = parentSplit(active.root, active.current);
    const line = parent && layout().dividers.find(item => item.id === parent.id);
    if (line) return { line, sign: parent.first ? 1 : -1 };
  });
  function resize(step: number) {
    const pair = split();
    if (!pair) return;
    const { line: { id, span, min, max, offset }, sign } = pair;
    model.adjust(id, step ? Math.max(min, Math.min(max, offset + step * sign * 32)) / span : 0.5);
  }
  const commands = {
    ...props.shortcuts,
    [keys.create]: () => model.create(),
    [keys.close]: model.closePane,
    [keys.rename]: () => renaming.set(model.active()),
    [keys.right]: () => model.divide("right"),
    [keys.down]: () => model.divide("down"),
    [keys.next]: () => model.nextPane(1),
    [keys.maximize]: model.maximize,
    [keys.promote]: model.promote,
    [keys.search]: () => finding.set(model.viewport()),
  };
  return (
    <View class="flex-1 min-w-0 min-h-0">
      <Workspace sessions={model.sessions()} active={model.state().active} onCreate={() => model.create()}
        onSelect={model.select} onActivate={id => { if (id) model.jumpToReport(id); activate(); }}
        onClose={close} onRename={id => renaming.set(tab(id))}
        onRemote={props.onRemote} onSsh={props.onSsh} onTools={props.onTools} timer={props.timer} onSettings={props.onSettings}
        shortcuts={commands} shortcutsBlocked={blocked}
        actions={<TerminalMenu model={model} onFiles={props.onFiles} onBackends={props.onBackends} commands={commands} onOpen={open => { if (open) finding.set(undefined); menu.set(open); }}
          canResize={!!split()} resize={resize} restoreFocus={activate} />}>
        <PaneSurface model={model} layout={layout()} restoreFocus={activate} renderPane={props.renderPane} size={size()} setSize={size.set}
          focusRequest={focus()} suspended={modal() || !!finding()} />
        <If when={finding()}>{ref => <FindBar viewport={ref()} onClose={dismiss} />}</If>
      </Workspace>
      <RenameTab tab={renaming()} onClose={dismiss} onRename={value => {
        const target = renaming();
        if (target) model.rename(target.id, value);
        dismiss();
      }} />
      <CloseTab tab={closing()} panes={model.state().panes} onCancel={dismiss} onConfirm={() => {
        const target = closing();
        if (target) model.closeTab(target.id);
        dismiss();
      }} />
    </View>
  );
}
