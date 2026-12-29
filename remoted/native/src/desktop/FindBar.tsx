import { cleanup, keymap, signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { ChevronDown, ChevronUp, X } from "nsh-icon-lucide";
import { Button, Input, Tooltip } from "nsh-longbridge";
import type { Viewport } from "./local-workspace";

/** Hold a single VT reference throughout a search, including on cancellation. */
export function FindBar(props: { viewport: Viewport; onClose: () => void }) {
  const viewport = props.viewport;
  const query = signal("");
  const count = signal(0);
  let revision = 0;
  async function search(value: string) {
    const current = ++revision;
    query.set(value);
    count.set(0);
    try {
      const matches = await viewport.search(value);
      if (current === revision) count.set(matches);
    } catch { if (current === revision) count.set(-1); }
  }
  cleanup(() => {
    ++revision;
    void viewport.search("").catch(() => {});
  });
  keymap.bind("escape", props.onClose, { when: "always", overFocused: true });
  return (
    <View class="absolute right-1 top-1 left-1 flex-row justify-end">
      <View class="flex-1 max-w-96 min-w-0 flex-row gap-1 items-center p-1 rounded-lg border border-border bg-card">
        <Input class="flex-1 min-w-0" testID="find-query" accessibilityLabel="查找终端内容" placeholder="查找" autoFocus
          maxLength={250} value={query()} onChange={({ value }) => void search(value)}
          onSubmit={() => { if (count() > 0) viewport.findMatch(true); }} />
        <If when={query()}><Text class="text-xs text-muted-foreground">{count() < 0 ? "查找失败" : `${count()} 处`}</Text></If>
        <Button variant="ghost" iconOnly accessibilityLabel="上一处" disabled={count() <= 0} tooltip={<Tooltip>上一处</Tooltip>}
          onPress={() => viewport.findMatch(true)}><Icon icon={ChevronUp} /></Button>
        <Button variant="ghost" iconOnly accessibilityLabel="下一处" disabled={count() <= 0} tooltip={<Tooltip>下一处</Tooltip>}
          onPress={() => viewport.findMatch(false)}><Icon icon={ChevronDown} /></Button>
        <Button variant="ghost" iconOnly accessibilityLabel="关闭查找" onPress={props.onClose}><Icon icon={X} /></Button>
      </View>
    </View>
  );
}
