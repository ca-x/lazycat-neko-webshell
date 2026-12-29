import { platform, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Terminal } from "nsh-icon-lucide";
import type { Grid } from "./terminal-geometry";

export function compactWorkspace() {
  return !platform.desktop || windowSize().width < 760;
}

export function TerminalStatusBar(props: { status: string; grid: Grid; active?: boolean; shortGrid?: boolean }) {
  const grid = () => `${props.grid.cols} 列 · ${props.grid.rows} 行`;
  return (
    <View
      testID="terminal-status-bar"
      class={"min-h-6 flex-row items-center justify-between gap-2 px-2 py-1 border-t bg-background " + (props.active ? "border-primary" : "border-border")}
    >
      <View class="flex-1 min-w-0 flex-row items-center gap-2">
        <Icon icon={Terminal} class={props.active ? "text-primary" : "text-muted-foreground"} />
        <Text class={compactWorkspace() ? "flex-1 truncate text-sm text-foreground" : "flex-1 truncate text-xs text-foreground"}>
          {props.status}
        </Text>
      </View>
      <Text accessibilityLabel={grid()} class={compactWorkspace() ? "text-sm text-muted-foreground" : "text-xs text-muted-foreground"}>
        {props.shortGrid ? `${props.grid.cols} × ${props.grid.rows}` : grid()}
      </Text>
    </View>
  );
}
