import { Text, View } from "nsh";
import type { Snapshot } from "./controller";
import { bytes } from "./listing";

export function FileQueue(props: { state: Snapshot }) {
  const phase = () => props.state.phase;
  const index = () => props.state.index ?? 0;
  const rows = () => (props.state.items ?? []).map((item, i) => {
    const status = i < index() ? "已保存" : phase() === "error" ? i === index() ? "失败" : "已停止"
      : i > index() || phase() === "selected" ? "等待" : phase() === "saving" ? "待另存" : phase() === "downloading" ? "下载中" : "上传中";
    return { i, status, label: item.path ?? item.saved ?? `${item.name} · ${bytes(item.size)}` };
  });
  return (
    <View class="gap-1 min-w-0">
      <Text class="text-sm font-medium text-foreground" accessibilityLiveRegion="polite">
        {phase() === "selected" ? `已选 ${rows().length} 个文件 · 按顺序上传` : phase() === "error" ? `队列已停止 · 已保存 ${index()} 个文件` : `第 ${index() + 1} / ${rows().length} 个文件`}
      </Text>
      <Each of={rows()} key={row => row.i}>{row => (
        <View class="flex-row items-center gap-2 min-w-0">
          <Text class={row().status === "失败" ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>{`${row().i + 1} · ${row().status}`}</Text>
          <View class="flex-1 min-w-0"><Text class="text-sm text-foreground">{row().label}</Text></View>
        </View>
      )}</Each>
    </View>
  );
}
