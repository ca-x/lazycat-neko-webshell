import { cleanup, signal, Storage, Text, View } from "nsh";
import { Button, Input, Select } from "nsh-longbridge";
import { cleanTitle } from "../local-workspace";
import { leaves } from "../pane-layout";
import { readLayouts, type LayoutPort, type Resident, type SavedLayout } from "./layouts";

export function SavedWorkspaces(props: { backend: Resident; port: LayoutPort; list: (backend: string) => Promise<{ id: string }[]>; onClose: () => void }) {
  const backend = props.backend;
  const key = `desktop.resident.${backend}.layouts.v1`;
  const opened = signal(false), busy = signal(false), error = signal(""), message = signal("");
  const items = signal<SavedLayout[]>(), name = signal(""), index = signal(0), removing = signal(false);
  const selected = () => items()?.[index()];
  let live = true;
  cleanup(() => { live = false; });
  async function run(task: () => Promise<void>) {
    if (busy()) return;
    busy.set(true); error.set(""); message.set("");
    try { await task(); }
    catch (e) { if (live) error.set(e instanceof Error ? e.message : "操作失败，请检查本机存储或终端连接。"); }
    finally { if (live) busy.set(false); }
  }
  function toggle() {
    opened.set(!opened());
    removing.set(false);
    if (opened()) void run(async () => {
      items.set(undefined);
      const saved = readLayouts(await Storage.getItem(key), backend);
      if (live) { index.set(0); items.set(saved); }
    });
  }
  function save(remove: boolean) {
    void run(async () => {
      const current = items();
      if (!current || (remove && !removing())) return;
      const title = cleanTitle(name());
      if (!remove && current.some(item => item.name === title)) throw new Error("已有同名布局，请换个名称。");
      const next = remove ? current.filter(item => item !== selected()) : [props.port.capture(backend, title), ...current];
      const data = JSON.stringify(next);
      readLayouts(data, backend);
      const stored = readLayouts(await Storage.getItem(key), backend);
      if (!live) return;
      if (JSON.stringify(stored) !== JSON.stringify(current)) throw new Error("布局已变化，请收起后重新打开。");
      await Storage.setItem(key, data);
      if (!live) return;
      items.set(next); index.set(0); name.set(""); removing.set(false); message.set(remove ? "已移除布局，未关闭终端。" : "已保存到本机。");
    });
  }
  function restore() {
    void run(async () => {
      const item = selected();
      if (!item) return;
      const ids = new Set((await props.list(backend)).map(row => row.id));
      if (!live || item !== selected()) return;
      if (!item.tabs.every(tab => leaves(tab.root).every(id => ids.has(id)))) throw new Error("部分会话已失效，未恢复。请刷新列表并重新选择。");
      props.port.restore(item);
      props.onClose();
    });
  }
  return <View class="gap-2 border-t border-border pt-2">
    <Button variant="ghost" disabled={busy()} onPress={toggle}>{opened() ? "收起本机布局" : "保存或恢复布局"}</Button>
    <If when={opened()}>
      <Text class="text-sm text-muted-foreground">仅记录此后端已连接的标签、分屏和会话标识，不保存终端内容。恢复只尝试重接，服务重启后可能失效。</Text>
      <If when={!!items()}>
        <If when={!!selected()}>
          <Select class="w-full" triggerClass="w-full" accessibilityLabel="已保存的布局" triggerTestID="saved-layout" value={String(index())}
            items={items()!.map((item, i) => ({ value: String(i), title: `${item.name} · ${item.tabs.length} 个标签` }))}
            onChange={({ value }) => { if (!busy()) { index.set(Number(value)); removing.set(false); } }} />
          <View class="flex-row flex-wrap gap-2">
            <Button disabled={busy()} onPress={removing() ? () => removing.set(false) : restore}>{removing() ? "保留" : "恢复布局"}</Button>
            <Button disabled={busy()} variant={removing() ? "destructive" : "ghost"} onPress={() => removing() ? save(true) : removing.set(true)}>
              {removing() ? "确认移除布局" : "移除布局"}</Button>
          </View>
        </If>
        <If when={(items()?.length ?? 8) < 8 && !removing()}>
          <Input testID="layout-name" accessibilityLabel="布局名称" placeholder="新布局名称" value={name()} maxLength={64} onChange={({ value }) => name.set(value)} />
          <Button variant="outline" disabled={busy() || !cleanTitle(name())} onPress={() => save(false)}>保存当前布局</Button>
        </If>
      </If>
      <If when={!!error()}><Text role="alert" class="text-sm text-destructive">{error()}</Text></If>
      <If when={busy() || !!message()}><Text role="status" class="text-sm text-muted-foreground">{busy() ? "正在处理…" : message()}</Text></If>
    </If>
  </View>;
}
