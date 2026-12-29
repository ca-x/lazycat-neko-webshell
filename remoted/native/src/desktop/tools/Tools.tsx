import { computed, linkedSignal, Scroll, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Plug, X } from "nsh-icon-lucide";
import { Button, Dialog, DialogContent, DialogTitle, Select, Tabs, TabsContent, TabsList, TabsTrigger, Tooltip } from "nsh-longbridge";
import { desktopPlugins } from "../../plugins/entries.generated";
import type { FilePort, QuoteSelection, QuoteSource, SessionMetrics } from "../../plugins/host";
import { configurePlugins, type DesktopPlugins } from "./bridge";

interface ToolsProps extends SessionMetrics {
  bridge: DesktopPlugins;
  open: boolean;
  onClose: () => void;
  onManage: () => void;
  enabled?: readonly string[];
  onBadge: (text: string) => void;
  quoteSelection?: QuoteSelection;
  filePort?: () => FilePort | undefined;
  showFiles?: boolean;
  openZellij?: (name: string, create: boolean) => void;
}

export function Tools(props: ToolsProps) {
  const registry = configurePlugins(props);
  // Project measurements rather than passing a reference to the raw bridge.
  const session: SessionMetrics = {
    get tabs() { return props.tabs; }, get panes() { return props.panes; }, get running() { return props.running; },
    get cols() { return props.cols; }, get rows() { return props.rows; },
    get fontSize() { return props.fontSize; }, get theme() { return props.theme; },
  };
  const speech = desktopPlugins.find(plugin => plugin.bindDictation);
  const dictation = speech?.bindDictation?.(registry.host(speech.id));
  const pages = desktopPlugins.map(({ id, width, setting, mount }) => ({
    id, width, title: setting.title,
    Panel: mount({ host: registry.host(id), session, badge: text => props.onBadge(text),
      openZellij: id === "zellij" && props.openZellij ? (name, create) => {
        if (props.open && current()?.id === id && registry.active()?.has(id)) props.openZellij?.(name, create);
      } : undefined,
      filePort: id === "file-transfer" ? () => {
        if (!props.open || current()?.id !== id) return;
        const port = props.filePort?.();
        if (port) return { ...port, onInserted: props.onClose };
      } : undefined,
      dictation: id === "ai-chat" ? dictation : undefined,
      quoteSelection: id === "ai-chat" && props.quoteSelection ? quoteSelection : undefined }),
  }));
  const enabled = computed(() => pages.filter(page => props.enabled?.includes(page.id)));
  const selected = linkedSignal<string | undefined>(() => props.showFiles ? "file-transfer" : undefined);
  const current = computed(() => enabled().find(page => page.id === selected()) ?? enabled()[0]);
  const title = () => enabled().length === 1 ? enabled()[0].title : "终端工具";
  const compact = () => windowSize().width <= 760;
  const folded = () => enabled().length > 3 && windowSize().width < Math.max(520, enabled().length * 120);
  const empty = () => registry.active() && !current();

  // Never expose a viewport, clipboard, or background read to a plugin.
  async function quoteSelection(source: QuoteSource = "selection"): Promise<string | null> {
    const visible = () => props.open && current()?.id === "ai-chat" && registry.active()?.get("ai-chat");
    const owner = visible();
    if (!owner || !props.quoteSelection) return "";
    const text = await props.quoteSelection(source);
    return visible() === owner ? text : "";
  }

  return (
    <Dialog open={props.open} accessibilityLabel={title()} onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <DialogContent class="gap-2 p-4" overlayClass="bg-overlay/40" showCloseButton={false}
        style={{ width: Math.min(current()?.width ?? (enabled().length > 3 ? 480 : 396), windowSize().width - 24), maxWidth: 608, maxHeight: windowSize().height - 16 }}>
        <View class="flex-row items-center gap-1 shrink-0">
          <View class="flex-1 min-w-0"><DialogTitle>{title()}</DialogTitle></View>
          <If when={!empty()}>
            <Button variant="ghost" iconOnly={compact()} class={compact() ? "min-w-12 min-h-12" : ""}
              accessibilityLabel="管理插件" tooltip={compact() ? <Tooltip>管理插件</Tooltip> : undefined}
              onPress={props.onManage}>
              <Icon icon={Plug} size={16} />
              <If when={!compact()}><Text class="text-sm">管理插件</Text></If>
            </Button>
          </If>
          <Button variant="ghost" iconOnly class={compact() ? "min-w-12 min-h-12" : ""}
            accessibilityLabel="关闭工具" onPress={props.onClose}>
            <Icon icon={X} size={18} />
          </Button>
        </View>
        <Scroll class="min-h-0 shrink" contentClass="gap-2 p-1" testID="tools-content">
          <If when={registry.failed()}>
            <Text class="text-sm text-destructive">无法应用插件设置。</Text>
            <Button variant="outline" onPress={registry.retry}>重试配置</Button>
          </If>
          <If when={!registry.active() && !registry.failed()}><Text class="text-muted-foreground">正在加载工具…</Text></If>
          <If when={empty()}>
            <Text class="text-sm text-muted-foreground">尚未启用工具。请选择要使用的插件。</Text>
            <Button class={compact() ? "min-h-12" : ""} onPress={props.onManage}>
              <Icon icon={Plug} size={16} />管理插件
            </Button>
          </If>
          <If when={registry.active() && current()}>
            <Tabs class="flex-none gap-3" value={current()?.id} onChange={({ value }) => selected.set(value)}>
              <If when={folded()}>
                <Select class="w-full" triggerClass="w-full" accessibilityLabel="工具切换" value={current()?.id}
                  items={enabled().map(page => ({ value: page.id, title: page.title }))}
                  onChange={({ value }) => { if (value) selected.set(value); }} />
              </If>
              <If when={enabled().length > 1 && !folded()}>
                <TabsList class="w-full" accessibilityLabel="工具切换">
                  <Each of={enabled()} key={page => page.id}>{page => (
                    <TabsTrigger class="flex-1" value={page().id}>{page().title}</TabsTrigger>
                  )}</Each>
                </TabsList>
              </If>
              <Each of={enabled()} key={page => page.id}>{page => {
                const { id, title, Panel } = page();
                return (
                  <TabsContent class="flex-none" value={id} accessibilityLabel={title}>
                    <If when={props.open && current()?.id === id}><Panel /></If>
                  </TabsContent>
                );
              }}</Each>
            </Tabs>
          </If>
        </Scroll>
      </DialogContent>
    </Dialog>
  );
}
