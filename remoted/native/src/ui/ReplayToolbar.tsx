import { platform, Text, View, windowSize } from "nsh";
import { Button } from "nsh-longbridge";
import { compactWorkspace } from "./TerminalStatusBar";

export type ReplayState = "starting" | "shell" | "fullscreen" | "error";

function Action(props: { label: string; disabled?: boolean; onPress: () => void }) {
  return (
    <Button
      variant="outline"
      class={compactWorkspace() ? "min-h-12 min-w-12" : ""}
      labelClass={compactWorkspace() ? "text-base" : undefined}
      disabled={props.disabled}
      onPress={props.onPress}
    >
      {props.label}
    </Button>
  );
}

export function ReplayToolbar(props: {
  state: ReplayState;
  onPress: () => void;
  canZoom: boolean;
  zoomed: boolean;
  onZoom: () => void;
}) {
  return (
    <View class="flex-row flex-wrap items-center justify-between gap-2 px-2 py-1 border-b border-border">
      <Action
        label={props.state === "starting" ? "加载回放…" : props.state === "error" ? "重新加载"
          : props.state === "fullscreen" ? "返回命令行" : "进入全屏程序"}
        disabled={props.state === "starting"}
        onPress={props.onPress}
      />
      {props.state === "error" && (
        <Text role="alert" class="text-sm text-destructive">无法加载终端回放</Text>
      )}
      {props.canZoom && (props.state === "shell" || props.state === "fullscreen") && (
        <View class="flex-row items-center gap-2">
          {props.zoomed && windowSize().width >= 360 && (
            <Text class="text-sm text-muted-foreground">
              {platform.desktop ? "拖动或用方向键查看" : "拖动查看"}
            </Text>
          )}
          <Action label={props.zoomed ? "还原" : "放大"} onPress={props.onZoom} />
        </View>
      )}
    </View>
  );
}
