import { Clipboard, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Copy, Folder, FolderOpen, Upload } from "nsh-icon-lucide";
import { Button, Input, Progress, Select } from "nsh-longbridge";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";
import { RemoteBrowser } from "./browser";
import { transfer } from "./controller";
import { FileQueue } from "./queue";
import { bytes } from "./listing";

const shells = [
  { value: "posix", title: "Bash / Zsh / sh" }, { value: "fish", title: "Fish" },
  { value: "powershell", title: "PowerShell" }, { value: "cmd", title: "CMD" },
];

export function FilePanel(props: { port: FilePort }) {
  const port = props.port;
  const work = transfer(port);
  const { state, pending, notice } = work;
  const phase = () => state().phase;
  const local = port.kind === "local";
  const ssh = port.kind === "ssh";
  const downloading = () => phase() === "downloading";
  const transferring = () => phase() === "uploading" || downloading();
  const canPick = () => !transferring() && phase() !== "picking" && phase() !== "saving";
  const multiple = () => (state().paths?.length ?? 0) > 1;
  const progress = () => Math.floor(100 * (state().confirmed ?? 0) / (state().size || 1));
  function progressText() {
    if (state().confirmed === state().size) return downloading() ? "正在核对并保存到本机…" : "正在等待远端确认保存…";
    return `${downloading() ? "已下载" : "远端已接收"} ${bytes(state().confirmed)} · ${progress()}%`;
  }
  async function copy() {
    const source = state();
    const value = multiple() ? source.quoted : source.path;
    if (!value) return;
    const result = await Clipboard.writeText(value).catch(() => "failed");
    if (source === state()) notice.set(result === "written" ? "路径已复制" : result === "requested" ? "请粘贴确认。" : "无法写入剪贴板。");
  }
  return (
    <View class="gap-2 min-w-0">
      <Text class="text-sm font-medium text-foreground">{port.label}</Text>
      <If when={ssh && work.browsing()}>
        <RemoteBrowser port={port} initial={phase() === "selected" ? work.directory() : work.lastDirectory() || work.directory()}
          foldersOnly={phase() === "selected"} onBack={() => work.browsing.set(false)} onFile={work.remote} onDirectory={work.useDirectory} />
      </If>
      <If when={!work.browsing()}>
        <If when={phase() === "idle" || phase() === "selected" || phase() === "error"}>
          <Text class="text-sm text-muted-foreground">{local ? "可多选，直接引用本机路径，不复制文件。"
            : ssh ? "通过 SFTP 浏览、下载或上传。需已信任主机并能免交互登录。最多 32 个文件，单个不超过 64 MiB。"
            : "上传到远端 ~/MingUploads，不覆盖同名文件。最多 32 个文件，单个不超过 64 MiB。"}</Text>
        </If>
        <If when={phase() === "picking"}><Text accessibilityLiveRegion="polite">正在选择文件…</Text></If>
        <If when={phase() === "saving"}><Text accessibilityLiveRegion="polite">请选择本机保存位置…</Text></If>
        <If when={phase() === "saved"}>
          <Text role="status" class="text-sm font-medium text-foreground">{`已保存到本机 · ${state().saved?.join("、") ?? state().name}`}</Text>
        </If>
        <If when={(state().items?.length ?? 0) > 1}>
          <FileQueue state={state()} />
        </If>
        <If when={(phase() === "selected" || transferring()) && (state().items?.length ?? 0) <= 1}>
          <Text class="text-sm text-foreground" testID="file-name">{`${state().name} · ${bytes(state().size)}`}</Text>
        </If>
        <If when={ssh && phase() === "selected"}>
          <View class="flex-row gap-2 items-center">
            <Input class="flex-1 min-w-0" accessibilityLabel="远端目录" placeholder="远端目录（留空使用登录目录）" autoCapitalize="none" autoCorrect={false}
              value={work.directory()} onChange={({ value }) => work.directory.set(value)} />
            <Button variant="outline" disabled={pending()} onPress={() => work.browsing.set(true)}><Icon icon={Folder} />浏览目录</Button>
          </View>
        </If>
        <If when={ssh && canPick() && phase() !== "selected" && !!work.directory()}>
          <Text class="text-sm text-muted-foreground">{`上传目录：${work.directory()}`}</Text>
        </If>
        <If when={transferring()}>
          <Progress value={progress()} accessibilityLabel={downloading() ? "下载进度" : "上传进度"} />
          <Text class="text-sm text-muted-foreground">{progressText()}</Text>
        </If>
        <If when={phase() === "ready"}>
          <Text class="text-sm font-medium" accessibilityLiveRegion="polite">{local ? "本机路径" : "远端路径"}</Text>
          <If when={multiple()}>
            <Text class="text-xs text-muted-foreground">{`${state().paths?.length} 个路径 · 按选择顺序`}</Text>
            <Each of={(state().paths ?? []).map((value, index) => ({ value, index }))} key={path => path.index}>{path => (
              <Text class="text-sm text-foreground">{path().value}</Text>
            )}</Each>
          </If>
          <If when={!multiple()}><Text testID="file-path" class="text-sm">{state().path}</Text></If>
          <View class="flex-row items-center gap-2 flex-wrap">
            <Select accessibilityLabel="目标 Shell" value={state().shell} items={shells} disabled={pending()}
              onChange={({ value }) => { if (value) work.dialect(value); }} />
            <Button variant="ghost" size="sm" disabled={multiple() && !state().quoted} onPress={copy}><Icon icon={Copy} />{multiple() ? "复制引用" : "复制路径"}</Button>
          </View>
          <Text class={state().quoted ? "text-sm text-muted-foreground" : "text-sm text-destructive"}>
            {state().quoted ? `将插入 ${state().quoted}` : multiple() ? "这些路径过长或无法安全引用，请分批选择。" : "此 Shell 无法安全引用该路径，请复制后手动处理。"}
          </Text>
        </If>
        <If when={phase() === "error"}><Text class="text-sm text-destructive" accessibilityLiveRegion="polite">{state().message}</Text></If>
        <If when={notice()}><Text class="text-sm text-muted-foreground" accessibilityLiveRegion="polite">{notice()}</Text></If>
        <View class="flex-row items-center gap-2 flex-wrap">
          <If when={canPick()}>
            <Button variant={phase() === "ready" || phase() === "selected" ? "outline" : "default"} disabled={pending()} onPress={work.pick}>
              <Icon icon={FolderOpen} />{phase() === "ready" || phase() === "selected" ? "重新选择" : "选择文件"}
            </Button>
          </If>
          <If when={ssh && canPick() && phase() !== "selected"}>
            <Button variant="outline" disabled={pending()} onPress={() => work.browsing.set(true)}><Icon icon={Folder} />浏览远端</Button>
          </If>
          <If when={phase() === "selected"}>
            <Button disabled={pending()} onPress={work.upload}><Icon icon={Upload} />上传</Button>
          </If>
          <If when={phase() === "ready"}>
            <Button disabled={pending() || !state().quoted} onPress={work.insert}>{port.append ? "加入输入框" : "插入路径"}</Button>
          </If>
          <If when={transferring() || phase() === "selected" || phase() === "picking" || phase() === "saving"}>
            <Button variant="outline" onPress={work.cancel}>{downloading() ? "取消下载" : phase() === "uploading" ? "取消上传" : "取消"}</Button>
          </If>
        </View>
      </If>
    </View>
  );
}
