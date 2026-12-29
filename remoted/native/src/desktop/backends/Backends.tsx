import { cleanup, computed, resource, Scroll, signal, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Plus, RefreshCw } from "nsh-icon-lucide";
import {
  Button, Dialog, DialogClose, DialogContent, DialogHeader, DialogTitle, Field, FieldDescription,
  FieldLabel, RadioGroup, RadioGroupItem, Select,
} from "nsh-longbridge";

import { HerdrActions, type Edit, type Session } from "./HerdrActions";
import { SavedWorkspaces } from "./SavedWorkspaces";
import type { LayoutPort } from "./layouts";

export type Backend = "pty" | "hc" | "herdr";

interface BackendsProps {
  open: boolean;
  current: Backend;
  onClose: () => void;
  onCreate: (backend: Backend, id?: string, label?: string) => void;
  list: (backend: string) => Promise<Session[]>;
  edit?: Edit;
  layouts?: LayoutPort;
}

const description = {
  pty: "在本机运行系统 Shell，关闭终端会结束会话。",
  hc: "需安装 Herdr Core（hc）。列表仅显示本应用记录的终端。断开连接不会关闭驻留终端。",
  herdr: "需安装并启动 Herdr。可接入已有工作区的窗格。断开连接不会关闭驻留终端。",
};

export function Backends(props: BackendsProps) {
  return (
    <Dialog open={props.open} accessibilityLabel="新建或接入终端" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <If when={props.open}>
        <BackendPicker {...props} />
      </If>
    </Dialog>
  );
}

function BackendPicker(props: BackendsProps) {
  // One draft per opening. Only Refresh supplies a source; switching or closing retires the old request.
  const backend = signal<Backend>(props.current);
  const requested = signal<"hc" | "herdr">();
  const sessions = resource(requested, async target => {
    const rows = await props.list(target);
    if (rows.some(row => !row.id.trim())) throw new Error("终端标识为空");
    return rows;
  });
  // A resource retains its last value on refresh, failure and even when its source is cleared.
  const rows = computed(() => requested() === backend() && sessions.state() === "ready" ? sessions() : undefined);
  const busy = signal(false), error = signal(""), message = signal("");
  const group = signal(""), tab = signal("");
  const options = (labels: (string | undefined)[]) => Array.from(new Set(labels.filter((s): s is string => !!s)))
    .map(value => ({ value, title: value }));
  const workspaces = computed(() => options(rows()?.map(row => row.workspace) ?? []));
  const workspace = () => group() || selected()?.workspace || workspaces()[0]?.value;
  const tabs = computed(() => options(rows()?.filter(row => row.workspace === workspace()).map(row => row.tab) ?? []));
  const currentTab = () => tab() || selected()?.tab || tabs()[0]?.value;
  const items = computed(() => rows()?.filter(row => !workspaces().length || (row.workspace === workspace() && row.tab === currentTab()))
    .map(({ id, label }) => ({ value: id, title: label || id })) ?? []);
  const selectedId = signal<string | null>(null);
  const selected = computed(() => rows()?.find(row => row.id === selectedId()));
  const name = () => backend() === "herdr" ? "Herdr" : backend();
  const narrow = () => windowSize().width < 760;
  const control = () => narrow() ? "min-h-12 min-w-12 items-center text-base" : "";

  let alive = true;
  cleanup(() => { alive = false; });
  function reset() {
    group.set(""); tab.set(""); selectedId.set(null); error.set(""); message.set("");
  }
  async function edit(row: Session, action: string, value: string) {
    if (!props.edit || busy() || backend() !== "herdr" || !row.revision || selected()?.id !== row.id) return;
    busy.set(true);
    try {
      const next = await props.edit(row.id, row.revision, action, value);
      if (!alive) return;
      reset();
      selectedId.set(next || null);
      message.set("已更新 Herdr，正在核对列表。" );
      sessions.refetch();
    } catch {
      if (!alive) return;
      reset(); requested.set(undefined);
      error.set("无法确认修改。请刷新核对工作区，操作不会自动重试。");
    } finally { if (alive) busy.set(false); }
  }
  function choose(value: string) {
    if (busy()) return;
    if (value !== "pty" && value !== "hc" && value !== "herdr") return;
    reset();
    requested.set(undefined);
    backend.set(value);
  }

  function refresh() {
    const target = backend();
    if (target === "pty" || sessions.loading() || busy()) return;
    reset();
    if (requested() === target) sessions.refetch();
    else requested.set(target);
  }

  function attach() {
    const row = selected();
    if (row && !busy()) props.onCreate(backend(), row.id, row.label);
  }

  function failure() {
    const error = sessions.error();
    const detail = error instanceof Error ? error.message : typeof error === "string" ? error : "";
    return `${detail || "无法读取终端列表。"}\n请确认 ${name()} 已安装且可用，再刷新列表。`;
  }

  return (
    <DialogContent class="p-3 gap-3" overlayClass="bg-overlay/40" showCloseButton={false}
      style={{ width: Math.min(480, windowSize().width - 16), maxHeight: windowSize().height - 16 }}>
      <DialogHeader><DialogTitle>新建或接入终端</DialogTitle></DialogHeader>
      <Scroll class="min-h-0 shrink" contentClass="gap-3 p-1" testID="backend-options">
        <Field>
          <FieldLabel><Text class="text-sm font-medium text-foreground">终端后端</Text></FieldLabel>
          <RadioGroup class="flex-row flex-wrap gap-3" accessibilityLabel="终端后端" size={narrow() ? "lg" : "md"}
            value={backend()} onChange={({ value }) => choose(value)}>
            <RadioGroupItem class={control()} value="pty">系统 Shell</RadioGroupItem>
            <RadioGroupItem class={control()} value="hc">hc</RadioGroupItem>
            <RadioGroupItem class={control()} value="herdr">Herdr</RadioGroupItem>
          </RadioGroup>
          <FieldDescription>{description[backend()]}</FieldDescription>
        </Field>
        <If when={backend() !== "pty"}>
          <View class="gap-2 border-t border-border pt-3">
            <View class="flex-row flex-wrap items-center justify-between gap-2">
              <Text class="text-sm font-medium text-foreground">已有终端</Text>
              <Button class={control()} variant="outline" accessibilityLabel="刷新列表" disabled={sessions.loading() || busy()} onPress={refresh}>
                <Icon icon={RefreshCw} /><Text>刷新列表</Text>
              </Button>
            </View>
            <If when={sessions.loading()}>
              <Text role="status" class="text-sm text-muted-foreground">{`正在读取 ${name()} 终端列表…`}</Text>
            </If>
            <If when={requested() === backend() && sessions.state() === "errored"}>
              <Text role="alert" class="text-sm text-destructive">{failure()}</Text>
            </If>
            <If when={rows()?.length === 0}>
              <Text role="status" class="text-sm text-muted-foreground">{`没有可接入的 ${name()} 终端。`}</Text>
            </If>
            <If when={busy() || !!message()}>
              <Text role="status" class="text-sm text-muted-foreground">{busy() ? "正在更新 Herdr…" : "Herdr 已确认修改。"}</Text>
            </If>
            <If when={!!error()}><Text role="alert" class="text-sm text-destructive">{error()}</Text></If>
            <If when={workspaces().length > 0}>
              <Text class="text-sm text-muted-foreground">工作区 / 标签 / 窗格</Text>
              <Select class="w-full" triggerClass="w-full" triggerTestID="herdr-workspace" accessibilityLabel="工作区"
                disabled={busy()} items={workspaces()} value={workspace()} searchable={workspaces().length > 5}
                onChange={({ value }) => { reset(); group.set(value ?? ""); }} />
              <Select class="w-full" triggerClass="w-full" triggerTestID="herdr-tab" accessibilityLabel="Herdr 标签"
                disabled={busy()} items={tabs()} value={currentTab()} searchable={tabs().length > 5}
                onChange={({ value }) => { group.set(workspace() ?? ""); tab.set(value ?? ""); selectedId.set(null); }} />
            </If>
            <If when={items().length > 0}>
              <Select class="w-full" triggerClass={narrow() ? "w-full min-h-12 text-base" : "w-full"}
                size={narrow() ? "lg" : "md"}
                triggerTestID="backend-session" accessibilityLabel="已有终端" placeholder="选择已有终端"
                disabled={busy()} items={items()} value={selected()?.id ?? null} onChange={({ value }) => selectedId.set(value)}
                searchable={items().length > 5} searchTestID="backend-search" searchPlaceholder="搜索终端"
                empty={<Text>没有匹配的终端</Text>} />
            </If>
            <If when={backend() === "herdr" && !!props.edit && !!selected()?.revision}>
              <HerdrActions row={selected()!} rows={rows()!} busy={busy()} onApply={edit} />
            </If>
          </View>
          <If when={!!props.layouts && backend() === "hc"}>
            <SavedWorkspaces backend="hc" port={props.layouts!} list={props.list} onClose={props.onClose} />
          </If>
          <If when={!!props.layouts && backend() === "herdr" && !busy()}>
            <SavedWorkspaces backend="herdr" port={props.layouts!} list={props.list} onClose={props.onClose} />
          </If>
        </If>
      </Scroll>
      <View class="flex-row flex-wrap items-center justify-end gap-2">
        <DialogClose class={control()} variant="ghost">取消</DialogClose>
        <Button class={control()} variant={selected() ? "outline" : "default"} accessibilityLabel="新建终端" disabled={busy()}
          onPress={() => props.onCreate(backend())}>
          <Icon icon={Plus} /><Text>新建</Text>
        </Button>
        <If when={backend() !== "pty"}>
          <Button class={control()} variant={selected() ? "default" : "outline"} disabled={busy() || !selected()} onPress={attach}>接入</Button>
        </If>
      </View>
    </DialogContent>
  );
}
