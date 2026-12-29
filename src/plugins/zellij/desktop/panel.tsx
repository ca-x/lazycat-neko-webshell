import { resource, signal, Text, View, windowSize } from "nsh";
import { Button, Field, FieldDescription, FieldError, FieldLabel, Input } from "nsh-longbridge";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";

export const unsupported = "当前平台不支持本机 Zellij 会话，仅支持 Linux 和 macOS。";
const failed = "无法读取本机 Zellij 会话，请检查安装后重试。";
const valid = (name: string) => /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(name);
interface Session { name: string; running: boolean }
interface Listing { sessions: Session[]; skipped: number }

async function list(host: PluginHost): Promise<Listing | string> {
  const data = JSON.parse(await host.invoke("list"));
  switch (data.status) {
    case "unsupported": return unsupported;
    case "missing": return "未找到本机 Zellij，请安装后刷新列表。";
    case "timeout": return "读取 Zellij 会话超时，请重试。";
    case "ready": break;
    default: return failed;
  }
  if (!Number.isSafeInteger(data.skipped) || data.skipped < 0 || !Array.isArray(data.sessions) ||
      data.sessions.length + data.skipped > 256) return failed;
  const seen = new Set<string>();
  for (const row of data.sessions) {
    if (typeof row?.name !== "string" || !valid(row.name) || typeof row.running !== "boolean" || seen.has(row.name)) return failed;
    seen.add(row.name);
  }
  return { sessions: data.sessions, skipped: data.skipped };
}

export function Sessions(props: { host: PluginHost; open: (name: string, create: boolean) => void }) {
  const requested = signal(false);
  const reading = resource(() => requested() ? props.host : undefined, list);
  // A resource retains its previous result on refresh and failure. Never offer it for launch.
  const result = () => reading.state() === "ready" ? reading() : reading.state() === "errored" ? failed : undefined;
  const listing = () => { const value = result(); return typeof value === "object" ? value : undefined; };
  const name = signal("");
  const problem = () => !name() ? "" : !valid(name()) ? "名称格式不正确。"
    : listing()?.sessions.some(row => row.name === name()) ? "此名称已被占用，请换一个名称。" : "";
  const canCreate = () => !!listing() && !!name() && !problem();
  const control = () => windowSize().width <= 760 ? "min-h-12 text-base" : "";

  function refresh() {
    if (reading.loading()) return;
    if (requested()) reading.refetch();
    else requested.set(true);
  }

  function attach(row: Session) {
    if (row.running && listing()?.sessions.includes(row)) props.open(row.name, false);
  }

  return (
    <View class="gap-3 min-w-0">
      <View class="flex-row flex-wrap items-center justify-between gap-2">
        <Text class="text-sm font-medium text-foreground">本机会话</Text>
        <Button variant="outline" class={control()} disabled={reading.loading()} onPress={refresh}>
          刷新列表
        </Button>
      </View>
      <If when={!requested()}><Text class="text-sm text-muted-foreground">刷新列表后，可新建或接入本机 Zellij 会话。</Text></If>
      <If when={reading.loading()}><Text role="status" class="text-sm text-muted-foreground">正在读取本机会话…</Text></If>
      <If when={typeof result() === "string"}><Text role="alert" class="text-sm text-destructive">{String(result())}</Text></If>
      <If when={listing()}>{current => (
        <View class="gap-3">
          <Field invalid={!!problem()}>
            <FieldLabel><Text>新会话名称</Text></FieldLabel>
            <View class="flex-row items-center gap-2">
              <Input class="flex-1 min-w-0" accessibilityLabel="新会话名称" value={name()} placeholder="例如 dev-1"
                autoComplete="off" autoCorrect={false} autoCapitalize="none" onChange={({ value }) => name.set(value)} />
              <Button class={control()} disabled={!canCreate()} onPress={() => { if (canCreate()) props.open(name(), true); }}>
                新建
              </Button>
            </View>
            <FieldDescription>1–64 个字符，以英文字母或数字开头，可含连字符和下划线。</FieldDescription>
            <If when={problem()}><FieldError>{problem()}</FieldError></If>
          </Field>
          <If when={!current().sessions.length && !current().skipped}>
            <Text role="status" class="text-sm text-muted-foreground">本机暂无 Zellij 会话。</Text>
          </If>
          <If when={current().skipped > 0}>
            <Text class="text-sm text-muted-foreground">{`已隐藏 ${current().skipped} 个名称格式不支持的会话。`}</Text>
          </If>
          <Each of={current().sessions} key={row => row.name}>
            {row => (
              <View class="flex-row gap-2 items-center border-t border-border pt-2">
                <Text class="flex-1 min-w-0 text-sm text-foreground">{row().name}</Text>
                <If when={row().running} else={<Text class="text-sm text-muted-foreground">已退出</Text>}>
                  <Button class={control()} variant="outline" accessibilityLabel={`接入 ${row().name}`}
                    onPress={() => attach(row())}>接入</Button>
                </If>
              </View>
            )}
          </Each>
        </View>
      )}</If>
    </View>
  );
}
