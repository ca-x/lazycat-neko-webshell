import { computed, signal, Text, View } from "nsh";
import { Button, Input } from "nsh-longbridge";
import type { details } from "./details";

export function DirectoryDetails(props: { detail: ReturnType<typeof details> }) {
  const { mode, busy, name, error, text, close, submit } = props.detail;
  const preview = () => mode() === "preview";
  // Limit the native text run too, including a file with no line breaks.
  const page = signal(0);
  const chunks = computed(() => {
    const parts: string[] = [];
    let part = "", lines = 0;
    for (const ch of text()) {
      part += ch;
      if (ch === "\n") lines++;
      if (lines === 24 || part.length >= 1024) {
        parts.push(part);
        part = "";
        lines = 0;
      }
    }
    if (part) parts.push(part);
    return parts;
  });
  const pages = () => chunks().length;
  return (
    <View class="gap-2 min-w-0">
      <Text class="text-sm font-medium text-foreground">{preview() ? `文本预览 · ${name()}` : "新建目录"}</Text>
      <If when={!preview()}>
        <Input class="w-full" accessibilityLabel="新目录名" placeholder="当前目录下的名称" value={name()} disabled={busy()}
          autoCapitalize="none" autoCorrect={false} onChange={({ value }) => { name.set(value); error.set(""); }} onSubmit={submit} />
        <Text class="text-xs text-muted-foreground">只创建一级目录，不覆盖已有文件或目录。</Text>
      </If>
      <If when={busy()}><Text role="status" class="text-sm text-muted-foreground">{preview() ? "正在读取文本…" : "正在创建目录…"}</Text></If>
      <If when={error()}><Text role="alert" class="text-sm text-destructive">{error()}</Text></If>
      <If when={preview() && !busy() && !error()}>
        <Text class="text-xs text-muted-foreground">UTF-8 · 只读</Text>
        <Text class="font-mono text-sm rounded-lg bg-muted text-foreground p-2" testID="file-preview">
          {text() ? chunks()[page()] : "空文件"}
        </Text>
        <If when={pages() > 1}>
          <View class="flex-row items-center justify-end gap-2 flex-wrap">
            <Button variant="ghost" disabled={!page()} onPress={() => page.set(page() - 1)}>上一段</Button>
            <Text class="text-xs text-muted-foreground">{`${page() + 1} / ${pages()}`}</Text>
            <Button variant="ghost" disabled={page() + 1 >= pages()} onPress={() => page.set(page() + 1)}>下一段</Button>
          </View>
        </If>
      </If>
      <View class="flex-row flex-wrap gap-2 justify-end">
        <Button variant="outline" onPress={close}>{preview() ? "返回列表" : "取消"}</Button>
        <If when={!preview()}><Button disabled={busy() || !name().trim()} onPress={submit}>创建目录</Button></If>
      </View>
    </View>
  );
}
