import { appInfo, Clipboard, platform, resource, signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Copy, RefreshCw } from "nsh-icon-lucide";
import { Button, DescriptionDetails, DescriptionItem, DescriptionList, DescriptionTerm } from "nsh-longbridge";
import { arch } from "os";
import type { DesktopPlugin, PluginHost, SessionMetrics } from "../../../../remoted/native/src/plugins/host";
import { diagnosticsSetting, DiagnosticsSettings } from "./settings";

export const plugin: DesktopPlugin = {
  setting: diagnosticsSetting,
  Settings: DiagnosticsSettings,
  mount({ host, session }) {
    return () => <If when={host()}>{current => <Diagnostics host={current()} session={session} />}</If>;
  },
};

function Metric(props: { label: string; value: string }) {
  return (
    <DescriptionItem>
      <DescriptionTerm>{props.label}</DescriptionTerm>
      <DescriptionDetails>{props.value}</DescriptionDetails>
    </DescriptionItem>
  );
}

// Project only the numeric fields the local diagnostics plugin documents. Never
// pass workspace details to the plugin or dump arbitrary reply fields to the clipboard.
function sample(json: string) {
  const data = JSON.parse(json);
  const sampledAtMs: number = data.trace?.sampledAtMs;
  const availableParallelism: number = data.performance?.availableParallelism;
  if (data.version !== 1 || !Number.isSafeInteger(sampledAtMs) || sampledAtMs <= 0 ||
      !Number.isSafeInteger(availableParallelism) || availableParallelism < 0) throw new Error("Unexpected diagnostics");
  return { version: 1, trace: { sampledAtMs }, performance: { availableParallelism } };
}

function counters(source: SessionMetrics) {
  const { tabs, panes, running, cols, rows, fontSize } = source;
  const grid = panes > 0 && cols > 0 && rows > 0;
  return { tabs, panes, running, cols: grid ? cols : null, rows: grid ? rows : null, fontSize: fontSize > 0 ? fontSize : null };
}

function Diagnostics(props: { host: PluginHost; session: SessionMetrics }) {
  const { version, build } = appInfo();
  const reading = resource(() => props.host, async host => sample(await host.invoke("state")));
  const snapshot = () => reading.state() === "ready" ? reading() : undefined;
  const copying = signal(false);
  const result = signal("");
  const session = () => counters(props.session);

  function refresh() {
    result.set("");
    reading.refetch();
  }

  async function copy() {
    const data = snapshot();
    if (!data) return;
    copying.set(true);
    const json = JSON.stringify({ ...data, session: session() }, null, 2);
    const outcome = await Clipboard.writeText(json).catch(() => "failed");
    copying.set(false);
    if (snapshot() !== data) return;
    result.set(outcome === "written" ? "已复制诊断信息" : outcome === "requested"
      ? "已请求写入剪贴板，请粘贴确认。" : "无法写入剪贴板，请重试。");
  }
  return (
    <View class="gap-3">
      <DescriptionList accessibilityLabel="本机会话">
        <Metric label="标签页" value={String(session().tabs)} />
        <Metric label="窗格" value={String(session().panes)} />
        <Metric label="运行中" value={String(session().running)} />
        <Metric label="当前网格" value={session().cols ? `${session().cols} 列 × ${session().rows} 行` : "暂无"} />
        <Metric label="终端字号" value={session().fontSize ? `${session().fontSize} pt` : "未获取"} />
        <Metric label="终端配色" value={props.session.theme.trim() || "未获取"} />
        <Metric label="运行平台" value={`${platform.os} · ${arch()}`} />
        <Metric label="客户端版本" value={version ? `${version}${build == null ? "" : ` (${build})`}` : "未获取"} />
        <If when={snapshot()}>
          <Metric label="可用并行度" value={String(snapshot()?.performance.availableParallelism || "未获取")} />
          <Metric label="采样时间" value={new Date(snapshot()!.trace.sampledAtMs).toLocaleTimeString()} />
        </If>
      </DescriptionList>
      <If when={reading.state() === "errored"}><Text class="text-sm text-destructive">无法读取诊断采样，请刷新重试。</Text></If>
      <If when={reading.loading()}><Text class="text-muted-foreground">正在采样…</Text></If>
      <Text class="text-xs text-muted-foreground">仅复制本机数值，不含终端输入、输出或路径。</Text>
      <View class="flex-row gap-2">
        <Button variant="outline" disabled={reading.loading()} onPress={refresh}>
          <Icon icon={RefreshCw} size={16} />刷新
        </Button>
        <Button class="flex-1" onPress={copy} disabled={!snapshot() || copying()}><Icon icon={Copy} size={16} />复制诊断信息</Button>
      </View>
      <If when={result()}><Text class="text-sm text-foreground">{result()}</Text></If>
    </View>
  );
}
