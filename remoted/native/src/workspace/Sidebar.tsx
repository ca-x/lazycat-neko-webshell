import { computed, effect, List, signal, Text, View, type ListRef } from "nsh";
import { Icon } from "nsh-icon";
import { Check, Monitor, Settings, X } from "nsh-icon-lucide";
import { Button } from "nsh-longbridge";
import { SessionLabel, sessionName } from "./SessionLabel";
import type { WorkspaceProps } from "./Workspace";

interface SidebarProps extends Pick<WorkspaceProps, "sessions" | "active" | "onSelect" | "onSettings"> {
  device: string;
  dismiss?: () => void;
}

export function Sidebar(props: SidebarProps) {
  const list = signal<ListRef>();
  const current = computed(() => props.sessions.findIndex(item => item.id === props.active));
  effect(() => {
    const index = current();
    if (index >= 0) list()?.scrollToIndex({ index, viewPosition: 0.5, animated: false });
  });

  return (
    <View class="flex-1 min-h-0 bg-card">
      <View class="min-h-10 flex-row items-center gap-2 pl-3 pr-1 border-b border-border">
        <Icon icon={Monitor} class="text-muted-foreground" />
        <Text class="truncate flex-1 text-base font-semibold text-foreground">{props.device}</Text>
        <If when={props.dismiss}>
          <Button variant="ghost" iconOnly class="min-h-12 min-w-12" accessibilityLabel="关闭侧栏"
            onPress={() => props.dismiss?.()}>
            <Icon icon={X} size={20} />
          </Button>
        </If>
      </View>
      <Text role="header" class="px-3 pt-3 pb-1 text-sm font-medium text-muted-foreground">终端会话</Text>
      <List ref={list} testID="workspace-sessions" class="flex-1 min-h-0" contentClass="px-1 pb-1"
        each={props.sessions} keyExtractor={item => item.id} estimatedItemSize={props.dismiss ? 48 : 36}>
        {(item) => (
          <Button variant="ghost" testID={`session-row-${item().id}`} selected={item().id === props.active}
            accessibilityLabel={sessionName(item())} onPress={() => props.onSelect(item().id)}
            class={props.dismiss || item().agent ? "h-12 justify-start px-2" : "h-9 justify-start px-2"}>
            <SessionLabel session={item()} compact={!!props.dismiss} />
            <If when={item().id === props.active}><Icon icon={Check} class="text-primary" /></If>
          </Button>
        )}
      </List>
      <If when={props.onSettings}>
        <View class="border-t border-border p-1">
          <Button variant="ghost" class={props.dismiss ? "h-12 justify-start" : "h-9 justify-start"}
            accessibilityLabel="终端设置" onPress={() => props.onSettings?.()}>
            <Icon icon={Settings} size={16} />
            <Text>终端设置</Text>
          </Button>
        </View>
      </If>
    </View>
  );
}
