import { Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { Icon } from "nsh-icon";
import { Terminal } from "nsh-icon-lucide";

export type ReplayState = "starting" | "shell" | "fullscreen" | "error";

export function ReplayToolbar(props: { state: ReplayState; onPress: () => void }) {
  return (
    <View class="flex-row flex-wrap items-center justify-between gap-2 px-3 py-2 border-b border-border">
      <View class="flex-row items-center gap-2">
        <Icon icon={Terminal} class="text-foreground" />
        <Text class="text-sm text-foreground">本地回放 · 只读</Text>
      </View>
      <Button variant="outline" disabled={props.state === "starting"} onPress={props.onPress}>
        {props.state === "starting" ? "加载回放…" : props.state === "error" ? "重新加载"
          : props.state === "fullscreen" ? "返回命令行" : "进入全屏程序"}
      </Button>
    </View>
  );
}
