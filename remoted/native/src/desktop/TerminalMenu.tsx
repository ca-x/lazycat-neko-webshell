import { keymap, platform, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import {
  ChevronDown, FolderUp, ArrowDownToLine, ArrowUpToLine, ArrowLeftRight, Eraser, LayoutPanelLeft, Maximize2, Minimize2,
  PanelBottomOpen, PanelLeftOpen, PanelRightOpen, PanelTopOpen, PencilLine, Search, SquareArrowOutUpRight,
  TextSelect, Terminal, X,
} from "nsh-icon-lucide";
import {
  Button, DropdownMenu, DropdownMenuItem as Item, DropdownMenuSeparator as Separator,
  DropdownMenuShortcut as Shortcut, DropdownMenuSub as Sub, DropdownMenuSubTrigger as Trigger, Tooltip,
} from "nsh-longbridge";
import type { LocalWorkspace } from "./local-workspace";
import { maxPanes } from "./pane-layout";

const mac = platform.os === "macos";
const mod = mac ? "cmd" : "ctrl+shift";
const pane = mac ? "cmd+shift" : mod;
export const keys = {
  create: `${mod}+t`, close: `${mod}+w`, search: `${mod}+f`, rename: `${pane}+r`,
  right: `${mod}+d`, down: `${mod}+e`, next: `${pane}+j`, maximize: `${pane}+m`, promote: `${pane}+p`,
};

export function TerminalMenu(props: {
  model: LocalWorkspace;
  onFiles?: () => void;
  onBackends?: () => void;
  commands: Record<string, () => void>;
  onOpen: (open: boolean) => void;
  restoreFocus: () => void;
  canResize: boolean;
  resize: (step: number) => void;
}) {
  const model = props.model;
  const full = () => model.ids().length >= maxPanes;
  const single = () => model.ids().length < 2;
  const maximized = () => model.active()?.maximized;
  const run = (key: string) => () => props.commands[key]();
  return (
    <View class="flex-row items-center">
      <If when={props.onBackends}>
        <Button variant="ghost" iconOnly accessibilityLabel="新建或接入终端" tooltip={<Tooltip>选择后端或接入已有终端</Tooltip>}
          class={windowSize().width < 760 ? "min-w-12 min-h-12" : ""} onPress={() => props.onBackends?.()}>
          <Icon icon={ChevronDown} size={windowSize().width < 760 ? 20 : 16} />
        </Button>
      </If>
      <DropdownMenu align="end" onOpenChange={({ open }) => props.onOpen(open)} onCloseAutoFocus={props.restoreFocus}
        trigger={
          <Button variant="ghost" iconOnly accessibilityLabel="终端操作" tooltip={<Tooltip>终端操作</Tooltip>}
            disabled={!model.active()} class={windowSize().width < 760 ? "min-w-12 min-h-12" : ""}>
            <Icon icon={LayoutPanelLeft} size={windowSize().width < 760 ? 20 : 16} />
          </Button>
        }>
        <Item disabled={full()} onSelect={run(keys.right)}><Icon icon={PanelRightOpen} />向右分屏<Shortcut>{keymap.label(keys.right)}</Shortcut></Item>
        <Item disabled={full()} onSelect={run(keys.down)}><Icon icon={PanelBottomOpen} />向下分屏<Shortcut>{keymap.label(keys.down)}</Shortcut></Item>
        <Item disabled={full()} onSelect={() => model.divide("left")}><Icon icon={PanelLeftOpen} />向左分屏</Item>
        <Item disabled={full()} onSelect={() => model.divide("up")}><Icon icon={PanelTopOpen} />向上分屏</Item>
        <Separator />
        <Item disabled={single()} onSelect={run(keys.next)}><Icon icon={ArrowLeftRight} />下一个窗格<Shortcut>{keymap.label(keys.next)}</Shortcut></Item>
        <Item disabled={single()} onSelect={run(keys.maximize)}>
          <Icon icon={maximized() ? Minimize2 : Maximize2} />{maximized() ? "还原分屏" : "最大化窗格"}<Shortcut>{keymap.label(keys.maximize)}</Shortcut>
        </Item>
        <Item disabled={single()} onSelect={run(keys.promote)}><Icon icon={SquareArrowOutUpRight} />移至新标签<Shortcut>{keymap.label(keys.promote)}</Shortcut></Item>
        <Sub disabled={!props.canResize} trigger={<Trigger><Icon icon={LayoutPanelLeft} />调整窗格大小</Trigger>}>
          <Item closeOnSelect={false} onSelect={() => props.resize(1)}>放大窗格</Item>
          <Item closeOnSelect={false} onSelect={() => props.resize(-1)}>缩小窗格</Item>
          <Item onSelect={() => props.resize(0)}>均分空间</Item>
        </Sub>
        <Separator />
        <If when={props.onFiles}>
          <Item disabled={!!model.current()?.ended} onSelect={() => props.onFiles?.()}><Icon icon={FolderUp} />{model.current()?.ssh ? "上传文件" : "引用文件"}</Item>
        </If>
        <Item disabled={!!model.current()?.backend && model.current()?.backend !== "pty"} onSelect={run(keys.search)}><Icon icon={Search} />查找<Shortcut>{keymap.label(keys.search)}</Shortcut></Item>
        <Sub disabled={!!model.current()?.backend && model.current()?.backend !== "pty"} trigger={<Trigger><Icon icon={Terminal} />终端内容</Trigger>}>
          <Item onSelect={() => model.viewport()?.selectAll()}><Icon icon={TextSelect} />全选</Item>
          <Item onSelect={() => model.viewport()?.scrollToEdge(false)}><Icon icon={ArrowUpToLine} />滚动到顶部</Item>
          <Item onSelect={() => model.viewport()?.scrollToEdge(true)}><Icon icon={ArrowDownToLine} />滚动到底部</Item>
          <Item onSelect={() => model.viewport()?.clearHistory()}><Icon icon={Eraser} />清除回滚历史</Item>
        </Sub>
        <Item onSelect={run(keys.rename)}><Icon icon={PencilLine} />重命名标签<Shortcut>{keymap.label(keys.rename)}</Shortcut></Item>
        <Separator />
        <Item onSelect={run(keys.close)}><Icon icon={X} />关闭当前窗格<Shortcut>{keymap.label(keys.close)}</Shortcut></Item>
      </DropdownMenu>
    </View>
  );
}
