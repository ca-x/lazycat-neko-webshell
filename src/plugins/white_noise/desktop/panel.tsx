import { computed, linkedSignal, Text, View, windowSize } from "nsh";
import { Button, Field, FieldLabel, Select, Slider, ToggleGroup, ToggleGroupItem } from "nsh-longbridge";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";
import { kinds, observeNoise } from "./renderer";

const times = [0, 5, 15, 25, 30, 45, 60, 90, 120, 180].map(minutes => ({
  value: String(minutes), title: minutes ? `${minutes} 分钟` : "不定时",
}));

function clock(ms: number) {
  const seconds = Math.ceil(ms / 1000);
  return [Math.floor(seconds / 60), seconds % 60].map(n => String(n).padStart(2, "0")).join(":");
}

export function NoisePanel(props: { host: () => PluginHost | undefined }) {
  const { state, busy, failed, active, refresh, change, start, stop } = observeNoise(props.host);
  const compact = () => windowSize().width <= 760;
  const volume = computed(() => state()?.volume ?? 0);
  // Keep drag feedback local and send one setting on release, not a queue of audio commands.
  const draft = linkedSignal(volume);
  const status = () => {
    const current = state();
    switch (current?.status) {
      case "starting": return "正在打开音频输出…";
      case "playing": return current.minutes ? `播放中 · ${clock(current.remainingMs!)} 后停止` : "播放中 · 不定时";
      case "elapsed": return "已按时停止";
      case "failed": return current.error === "format"
        ? "不支持当前音频格式，请更换默认输出设备。" : "无法播放，请检查本机默认输出设备后重试。";
      default: return "未播放";
    }
  };
  return (
    <View class="gap-3">
      <If when={failed()}>
        <Text class="text-sm text-destructive">无法确认播放状态，请重新读取或停止播放。</Text>
        <View class="flex-row flex-wrap gap-2">
          <Button variant="outline" onPress={refresh}>重新读取</Button>
          <Button variant="outline" onPress={stop}>停止播放</Button>
        </View>
      </If>
      <If when={!state() && !failed()}><Text class="text-sm text-muted-foreground">正在读取播放状态…</Text></If>
      <If when={state() && !failed()}>
        <Field disabled={busy()}>
          <FieldLabel><Text>噪声类型</Text></FieldLabel>
          <ToggleGroup class="w-full" variant="outline" role="radiogroup" accessibilityLabel="噪声类型"
            value={[state()!.kind]} onChange={({ value: [kind] }) => {
              const option = kinds.find(item => item.value === kind);
              if (option) change({ kind: option.value });
            }}>
            <Each of={kinds} key={item => item.value}>{item => (
              <ToggleGroupItem class={compact() ? "flex-1 min-h-12 px-1" : "flex-1 px-1"}
                value={item().value}>{item().title}</ToggleGroupItem>
            )}</Each>
          </ToggleGroup>
        </Field>
        <Field disabled={busy()}>
          <FieldLabel><Text>音量</Text></FieldLabel>
          <View class="flex-row items-center gap-3">
            <Slider class="flex-1" testID="noise-volume" accessibilityLabel="音量" min={0} max={100} step={1}
              formatValue={value => `${value}%`} value={draft()}
              onChange={({ value }) => { if (typeof value === "number") draft.set(value); }}
              onChangeEnd={({ value }) => { if (typeof value === "number") change({ volume: value }); }} />
            <Text class="w-12 text-right text-sm text-foreground">{`${draft()}%`}</Text>
          </View>
        </Field>
        <Field orientation="horizontal" disabled={busy()}>
          <FieldLabel class="flex-1"><Text>定时停止</Text></FieldLabel>
          <Select class="w-36" triggerClass={compact() ? "w-full min-h-12" : "w-full"}
            triggerTestID="noise-timer" accessibilityLabel="定时停止" items={times} value={String(state()!.minutes)}
            onChange={({ value }) => { if (value) change({ minutes: Number(value) }); }} />
        </Field>
        <View class="gap-1">
          <Text class={state()?.status === "failed" ? "text-sm text-destructive" : "text-sm text-foreground"}>{status()}</Text>
          <Text class="text-sm text-muted-foreground">关闭面板后继续播放。停用插件或关闭窗口会停止播放。</Text>
        </View>
        <Button class={compact() ? "min-h-12" : ""} disabled={busy()} variant={active() ? "outline" : "default"}
          onPress={() => active() ? stop() : start()}>
          {active() ? "停止播放" : "播放"}
        </Button>
      </If>
    </View>
  );
}
