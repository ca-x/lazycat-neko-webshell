import { signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { MessageSquarePlus, Trash2 } from "nsh-icon-lucide";
import { Button, Field, FieldLabel, Input } from "nsh-longbridge";
import type { Chat } from "./controller";

export function SessionHistory(props: { chat: Chat }) {
  const chat = props.chat;
  const threads = chat.threads;
  const name = signal(threads.name());
  const pending = signal<{ message: string; label: string; apply: () => void }>();
  const back = () => chat.historyOpen.set(false);
  const open = (item?: Parameters<typeof threads.open>[0]) => { if (threads.open(item)) back(); };
  const save = () => pending.set({
    message: `将「${threads.name()}」的完整问答以明文保存到本机？可能含终端内容，会替换同名副本。不保存密钥、草稿或后续消息。`,
    label: "确认保存", apply: () => void threads.archive("save"),
  });
  const purge = () => pending.set({
    message: `移除「${chat.saved()?.name}」在本机的所有历史副本？窗口中的会话仍保留。`,
    label: "确认清理", apply: () => void threads.archive("purge"),
  });
  return (
    <View class="gap-3 min-w-0">
      <If when={pending()} else={
        <>
          <View class="flex-row flex-wrap items-center gap-2">
            <Button variant="outline" disabled={chat.busy()} onPress={() => open()}><Icon icon={MessageSquarePlus} size={16} />新建会话</Button>
            <Button variant="ghost" class="ml-auto" disabled={chat.busy()} onPress={back}>返回对话</Button>
          </View>
          <Field>
            <FieldLabel><Text>当前会话名称</Text></FieldLabel>
            <View class="flex-row gap-2 items-center">
              <Input class="flex-1 min-w-0" testID="ai-session-name" accessibilityLabel="当前会话名称" value={name()} autoComplete="off"
                autoCorrect={false} disabled={chat.busy()} onChange={({ value }) => name.set(value)} />
              <Button variant="outline" disabled={chat.busy() || name() === threads.name()} onPress={() => threads.rename(name())}>更名</Button>
            </View>
          </Field>
          <Text class="text-sm text-muted-foreground">默认仅在本窗口保留最近 12 个其他会话。只列出当前配置，切换会停止正在进行的请求。</Text>
          <Each of={threads.sessions()} key={row => row.name}>{row => (
            <View class="flex-row items-center gap-2">
              <Button class="flex-1 min-w-0 justify-start" variant="outline" disabled={chat.busy()} onPress={() => open(row())}>
                <Text class="truncate">{row().name}</Text>
              </Button>
              <Button iconOnly variant="ghost" accessibilityLabel={`移除会话 ${row().name}`} disabled={chat.busy()} onPress={() => {
                const item = row();
                pending.set({ message: `移除本窗口中的「${item.name}」及草稿？不会删除本机副本。`, label: "确认移除", apply: () => threads.remove(item) });
              }}><Icon icon={Trash2} size={16} /></Button>
            </View>
          )}</Each>
          <If when={chat.saved()} else={<Text class="text-sm text-muted-foreground">记住模型配置后，可单独保存会话副本。</Text>}>
            <View class="gap-2 border-t border-border pt-3">
              <Text class="text-sm font-medium text-foreground">本机副本</Text>
              <View class="flex-row flex-wrap items-center gap-1">
                <Button variant="outline" disabled={chat.busy() || !!chat.active() || name() !== threads.name() || !chat.turns().some(t => t.status === "complete")} onPress={save}>保存此会话</Button>
                <Button variant="ghost" disabled={chat.busy()} onPress={() => void threads.archive("read")}>读取本机副本</Button>
                <Button variant="ghost" disabled={chat.busy()} onPress={purge}>清理本机副本</Button>
              </View>
              <If when={threads.busy()}><Text class="text-sm text-muted-foreground">正在访问本机副本…</Text></If>
              <If when={threads.copies()?.length === 0}><Text class="text-sm text-muted-foreground">此配置没有本机副本。</Text></If>
              <Each of={threads.copies() ?? []} key={item => item.name}>{item => (
                <Button variant="outline" class="justify-start min-w-0" disabled={chat.busy()} onPress={() => open(item())}>
                  <Text class="truncate">{`打开副本 · ${item().name}`}</Text>
                </Button>
              )}</Each>
            </View>
          </If>
        </>
      }>{action => (
        <View class="gap-2">
          <Text class="text-sm text-foreground">{action().message}</Text>
          <View class="flex-row justify-end gap-2">
            <Button variant="outline" onPress={() => pending.set(undefined)}>取消</Button>
            <Button variant={action().label === "确认保存" ? "default" : "destructive"} onPress={() => {
              const { apply } = action();
              pending.set(undefined);
              apply();
            }}>{action().label}</Button>
          </View>
        </View>
      )}</If>
    </View>
  );
}
