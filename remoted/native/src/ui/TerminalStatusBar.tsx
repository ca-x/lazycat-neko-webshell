import { platform, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Terminal } from "nsh-icon-lucide";
import type { Grid } from "./terminal-geometry";

export function compactWorkspace() {
  return !platform.desktop || windowSize().width < 760;
}

export function TerminalStatusBar(props: { status: string; grid: Grid }) {
  return (
    <View
      testID="terminal-status-bar"
      class="min-h-6 flex-row flex-wrap items-center justify-between gap-2 px-2 py-1 border-t border-border bg-background"
    >
      <View class="flex-row items-center gap-2">
        <Icon icon={Terminal} class="text-muted-foreground" />
        <Text class={compactWorkspace() ? "text-sm text-foreground" : "text-xs text-foreground"}>
          {props.status}
        </Text>
      </View>
      <Text class={compactWorkspace() ? "text-sm text-muted-foreground" : "text-xs text-muted-foreground"}>
        {`${props.grid.cols} 列 · ${props.grid.rows} 行`}
      </Text>
    </View>
  );
}
