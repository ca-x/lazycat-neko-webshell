import { Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { ArrowUp, ChevronLeft, ChevronRight, Download, FileText, Folder, House, RefreshCw } from "nsh-icon-lucide";
import { Button, Input, Tooltip } from "nsh-longbridge";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";
import { DirectoryDetails } from "./directory-details";
import { bytes, directoryBrowser, type RemoteChoice } from "./listing";

interface Props {
  port: FilePort;
  initial: string;
  foldersOnly: boolean;
  onBack: () => void;
  onDirectory: (directory: string) => void;
  onFile: (choice: RemoteChoice) => void;
}

export function RemoteBrowser(props: Props) {
  const dir = directoryBrowser(props.port, props.initial, props.foldersOnly);
  const { listing, busy, path, dirty, selected } = dir;
  const count = () => selected().length;
  const overLimit = () => selected().some(file => (file.size ?? 0) > 64 * 1024 ** 2);
  const previewable = () => count() === 1 && (selected()[0].size ?? 0) <= 32 * 1024;
  const narrow = () => windowSize().width < 520;
  const parent = () => path().slice(0, path().lastIndexOf("/")) || "/";
  function take(action: RemoteChoice["action"]) {
    const file = dir.choice(action);
    if (file) props.onFile(file);
  }
  return (
    <View class="gap-2 min-w-0">
      <If when={!!dir.detail.mode()}>
        <Text class="text-sm text-muted-foreground">{path()}</Text>
        <DirectoryDetails detail={dir.detail} />
      </If>
      <If when={!dir.detail.mode()}>
        <View class="flex-row items-center gap-1">
          <Button variant="ghost" iconOnly accessibilityLabel="登录目录" tooltip={<Tooltip>登录目录</Tooltip>}
            disabled={busy()} onPress={() => dir.open("")}><Icon icon={House} /></Button>
          <Button variant="ghost" iconOnly accessibilityLabel="上一级" tooltip={<Tooltip>上一级</Tooltip>}
            disabled={!listing() || dirty() || path() === "/"} onPress={() => dir.open(parent())}><Icon icon={ArrowUp} /></Button>
          <Input class="flex-1 min-w-0" accessibilityLabel="目录地址" placeholder="SFTP 登录目录" autoCapitalize="none" autoCorrect={false}
            value={path()} disabled={busy()} onChange={({ value }) => dir.edit(value)} onSubmit={() => dir.open(path())} />
          <If when={!!listing() && !dirty()}>
            <Button variant="ghost" iconOnly accessibilityLabel="刷新目录" tooltip={<Tooltip>刷新目录</Tooltip>}
              onPress={() => dir.open(path())}><Icon icon={RefreshCw} /></Button>
          </If>
          <If when={!listing() || dirty()}>
            <Button variant="outline" disabled={busy()} onPress={() => dir.open(path())}>前往</Button>
          </If>
        </View>
        <If when={busy()}><Text role="status" class="py-3 text-sm text-muted-foreground">正在读取远端目录…</Text></If>
        <If when={dir.result().message}><Text role="alert" class="text-sm text-destructive">{dir.result().message}</Text></If>
        <If when={dirty()}><Text class="text-sm text-muted-foreground">点「前往」打开目录。相对路径从 SFTP 登录目录开始。</Text></If>
        <If when={!!listing() && !dirty()}>
          <View class="flex-row items-center gap-2">
            <Input class="flex-1 min-w-0" accessibilityLabel="筛选文件" placeholder={props.foldersOnly ? "筛选子目录" : "筛选当前目录"}
              autoCapitalize="none" autoCorrect={false} value={dir.filter()} onChange={({ value }) => dir.search(value)} />
            <Text class="text-xs text-muted-foreground">{`${dir.items().length} 项`}</Text>
          </View>
          <If when={dir.notice()}><Text role="status" class="text-sm text-muted-foreground">{dir.notice()}</Text></If>
          <View class="border border-border rounded-lg p-1 min-w-0">
            <Each of={dir.visible()} key={row => row.name}>{row => (
              <Button variant="ghost" class={narrow() ? "w-full justify-start px-2 min-h-11" : "w-full justify-start px-2"}
                accessibilityLabel={`${row().folder ? "打开" : "选择"} ${row().name}`}
                selected={!!dir.order(row())} onPress={() => dir.activate(row())}>
                <View class="w-full flex-row gap-2 items-center min-w-0">
                  <Icon icon={row().folder ? Folder : FileText} class={row().folder ? "text-primary" : "text-muted-foreground"} />
                  <View class="flex-1 min-w-0"><Text class="text-sm text-foreground truncate">{row().name}</Text></View>
                  <If when={!!dir.order(row())}><Text class="text-xs font-medium text-primary">{`#${dir.order(row())}`}</Text></If>
                  <If when={row().folder}><Icon icon={ChevronRight} class="text-muted-foreground" size={14} /></If>
                  <If when={!row().folder}><Text class="text-xs text-muted-foreground">{bytes(row().size ?? 0)}</Text></If>
                </View>
              </Button>
            )}</Each>
            <If when={!dir.items().length}>
              <Text role="status" class="p-3 text-sm text-muted-foreground">{dir.filter() ? "没有匹配项" : props.foldersOnly ? "没有可打开的子目录" : "没有可显示的文件或目录"}</Text>
            </If>
          </View>
          <If when={dir.pages() > 1}>
            <View class="flex-row gap-2 items-center justify-end flex-wrap">
              <If when={!props.foldersOnly}>
                <Button size="sm" variant="outline" selected={dir.acrossPages()} onPress={dir.togglePages}>{dir.acrossPages() ? "退出跨页多选" : "跨页多选"}</Button>
              </If>
              <Button variant="ghost" iconOnly accessibilityLabel="上一页" disabled={!dir.page()} onPress={() => dir.go(dir.page() - 1)}><Icon icon={ChevronLeft} /></Button>
              <Text class="text-xs text-muted-foreground">{`${dir.page() + 1} / ${dir.pages()}`}</Text>
              <Button variant="ghost" iconOnly accessibilityLabel="下一页" disabled={dir.page() + 1 >= dir.pages()} onPress={() => dir.go(dir.page() + 1)}><Icon icon={ChevronRight} /></Button>
            </View>
          </If>
          <If when={listing()?.truncated}><Text class="text-xs text-muted-foreground">目录较大，仅显示前 2048 条记录中的可用项。</Text></If>
          <If when={!!listing()?.skipped}><Text class="text-xs text-muted-foreground">{`已略过 ${listing()?.skipped} 个链接或不支持的条目。`}</Text></If>
          <If when={count() > 0}>
            <Text class="text-sm font-medium text-foreground">{count() === 1 ? selected()[0]?.name : `已选 ${count()} 个文件 · 按选择顺序`}</Text>
            <If when={count() > 1}>
              <Text class="text-xs text-muted-foreground">{selected().map((file, index) => `${index + 1}. ${file.name}`).join("   ")}</Text>
            </If>
            <Text class="text-xs text-muted-foreground">{overLimit() ? "超过 64 MiB，只能引用远端路径。"
              : count() > 1 ? "逐个选择本机保存位置，不覆盖已有文件。"
              : previewable() ? "可预览 UTF-8 文本。下载不覆盖本机文件。" : "仅支持预览不超过 32 KiB 的文本。"}</Text>
          </If>
          <If when={!props.foldersOnly && !count()}>
            <Text class="text-xs text-muted-foreground">可按顺序多选文件。预览仅支持 32 KiB 以内的 UTF-8 文本。</Text>
          </If>
        </If>
        <View class="flex-row items-center flex-wrap gap-2 justify-end">
          <Button variant="ghost" onPress={props.onBack}>返回</Button>
          <If when={!!listing() && !dirty() && !count()}>
            <Button variant="outline" onPress={dir.detail.mkdir}>新建目录</Button>
            <If when={!props.foldersOnly}>
              <Button variant="outline" onPress={() => take("useDirectory")}>引用目录</Button>
            </If>
            <Button onPress={() => props.onDirectory(path())}>{props.foldersOnly ? "使用此目录" : "设为上传目录"}</Button>
          </If>
          <If when={count() > 0 && !dirty()}>
            <If when={previewable()}>
              <Button variant="outline" onPress={() => dir.detail.preview(selected()[0].name)}>预览文本</Button>
            </If>
            <Button variant="outline" onPress={() => take("useRemote")}>引用路径</Button>
            <Button disabled={overLimit()} onPress={() => take("download")}><Icon icon={Download} />下载到本机</Button>
          </If>
        </View>
      </If>
    </View>
  );
}
