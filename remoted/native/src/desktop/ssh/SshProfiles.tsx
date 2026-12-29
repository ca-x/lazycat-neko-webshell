import { cleanup, computed, Scroll, signal, Storage, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Pencil, Plus, Trash } from "nsh-icon-lucide";
import {
  AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription,
  AlertDialogFooter, AlertDialogHeader, AlertDialogTitle, Button, Dialog, DialogContent, DialogHeader,
  DialogTitle, Field, FieldLabel, Select, Tooltip,
} from "nsh-longbridge";
import { ProfileEditor } from "./ProfileEditor";
import { readProfiles, storageKey, type SshProfile } from "./profiles";

export type { SshProfile } from "./profiles";

interface SshProfilesProps {
  open: boolean;
  onClose: () => void;
  onConnect: (profile: SshProfile) => void;
}

/** The workspace owns dismissal, including after an explicit connection request. */
export function SshProfiles(props: SshProfilesProps) {
  return (
    <Dialog open={props.open} accessibilityLabel="SSH 主机" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <If when={props.open}><ProfileManager onConnect={props.onConnect} /></If>
    </Dialog>
  );
}

function ProfileManager(props: Pick<SshProfilesProps, "onConnect">) {
  const mode = signal<"loading" | "unavailable" | "browse" | "new" | "edit">("loading");
  const profiles = signal<SshProfile[]>([]);
  const selected = signal<SshProfile>();
  const items = computed(() => profiles().map(({ name }) => ({ title: name, value: name })));
  const skipped = signal(false);
  const busy = signal(false);
  const failed = signal(false);
  let closed = false;
  cleanup(() => { closed = true; });

  async function load() {
    try {
      const saved = readProfiles(await Storage.getItem(storageKey));
      if (closed) return;
      profiles.set(saved.profiles);
      skipped.set(saved.skipped);
      mode.set("browse");
    } catch {
      if (!closed) mode.set("unavailable");
    }
  }
  void load();

  function show(next: "browse" | "new" | "edit") {
    failed.set(false);
    mode.set(next);
  }

  async function persist(next: SshProfile[], selection?: SshProfile) {
    if (busy()) return;
    busy.set(true);
    failed.set(false);
    try {
      await Storage.setItem(storageKey, JSON.stringify(next));
      if (closed) return;
      profiles.set(next);
      selected.set(selection);
      skipped.set(false);
      show("browse");
    } catch {
      if (!closed) failed.set(true);
    } finally {
      if (!closed) busy.set(false);
    }
  }

  function save(profile: SshProfile) {
    const next = mode() === "edit" ? profiles().map(p => p === selected() ? profile : p) : [...profiles(), profile];
    void persist(next, profile);
  }

  function connect() {
    const profile = selected();
    if (profile && !busy() && mode() === "browse") props.onConnect({ ...profile });
  }

  return (
    <DialogContent class="p-3 gap-3" overlayClass="bg-overlay/40"
      style={{ width: Math.min(416, windowSize().width - 16), maxHeight: windowSize().height - 16 }}>
      <DialogHeader>
        <DialogTitle>{mode() === "new" ? "新建 SSH 配置" : mode() === "edit" ? "编辑 SSH 配置" : "SSH 主机"}</DialogTitle>
      </DialogHeader>
      <If when={mode() === "loading"}><Text role="status" class="text-sm text-muted-foreground">正在读取配置…</Text></If>
      <If when={mode() === "unavailable"}>
        <Text role="alert" class="text-sm text-destructive">无法读取本机 SSH 配置。</Text>
        <Button variant="outline" onPress={() => { mode.set("loading"); void load(); }}>重新读取</Button>
      </If>
      <If when={mode() === "browse"}>
        <Scroll class="min-h-0 shrink" contentClass="gap-3 p-1" testID="ssh-details">
          <If when={profiles().length > 0} else={<Text class="text-sm text-foreground">还没有 SSH 配置</Text>}>
            <Field disabled={busy()}>
              <FieldLabel><Text class="text-sm font-medium text-foreground">本机配置</Text></FieldLabel>
              <Select class="w-full" triggerClass="w-full" triggerTestID="ssh-picker" accessibilityLabel="本机配置"
                items={items()} value={selected()?.name ?? null} placeholder="选择配置"
                searchable={profiles().length > 5} searchTestID="ssh-search" searchPlaceholder="搜索显示名"
                empty={<Text>没有匹配的配置</Text>}
                onChange={({ value }) => selected.set(profiles().find(p => p.name === value))} />
            </Field>
          </If>
          <If when={selected()}>
            {profile => (
              <View class="gap-1">
                <Text testID="ssh-destination" class="text-sm font-medium text-foreground">{profile().target}</Text>
                <Text class="text-sm text-muted-foreground">{profile().port ? `端口 ${profile().port}` : "端口跟随 OpenSSH 配置"}</Text>
              </View>
            )}
          </If>
          <Text class="text-xs text-muted-foreground">配置仅保存在本机。主机验证和身份认证由系统 OpenSSH 处理。</Text>
          <If when={skipped()}>
            <Text role="alert" class="text-xs text-destructive">已跳过无效或重名的配置，下次保存时将移除。</Text>
          </If>
        </Scroll>
        <View class="flex-row items-center gap-2">
          <Button variant="outline" accessibilityLabel="新建配置" disabled={busy()} onPress={() => show("new")}>
            <Icon icon={Plus} /><Text>新建</Text>
          </Button>
          <If when={selected()}>
            {profile => (
              <View class="flex-row gap-2">
                <Button variant="ghost" iconOnly accessibilityLabel="编辑配置" tooltip={<Tooltip>编辑配置</Tooltip>}
                  disabled={busy()} onPress={() => show("edit")}><Icon icon={Pencil} /></Button>
                <DeleteProfile profile={profile()} busy={busy()}
                  onDelete={() => void persist(profiles().filter(p => p !== profile()))} />
              </View>
            )}
          </If>
          <View class="flex-1" />
          <Button disabled={!selected() || busy()} onPress={connect}>连接</Button>
        </View>
      </If>
      <If when={mode() === "new" || mode() === "edit"}>
        <ProfileEditor initial={mode() === "edit" ? selected() : undefined} profiles={profiles()} busy={busy()}
          onSave={save} onCancel={() => show("browse")} />
      </If>
      <If when={failed()}>
        <Text role="alert" class="text-sm text-destructive">未能保存更改，请检查本机存储后重试。</Text>
      </If>
    </DialogContent>
  );
}

function DeleteProfile(props: { profile: SshProfile; busy: boolean; onDelete: () => void }) {
  return (
    <AlertDialog trigger={
      <Button variant="ghost" iconOnly accessibilityLabel="删除配置" disabled={props.busy} tooltip={<Tooltip>删除配置</Tooltip>}>
        <Icon icon={Trash} />
      </Button>
    }>
      <AlertDialogContent size="sm" class="p-3 gap-3" overlayClass="bg-overlay/40"
        style={{ width: Math.min(360, windowSize().width - 24), maxHeight: windowSize().height - 16 }}>
        <Scroll class="min-h-0 shrink">
          <AlertDialogHeader>
            <AlertDialogTitle>删除本机配置？</AlertDialogTitle>
            <AlertDialogDescription>{`将移除「${props.profile.name}」，不会更改系统 OpenSSH 配置。`}</AlertDialogDescription>
          </AlertDialogHeader>
        </Scroll>
        <AlertDialogFooter>
          <AlertDialogCancel>取消</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onPress={props.onDelete}>删除</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
