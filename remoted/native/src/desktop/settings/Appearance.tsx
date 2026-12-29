import { Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Monitor, Terminal } from "nsh-icon-lucide";
import { ToggleGroup, ToggleGroupItem } from "nsh-longbridge";
import { settings } from "./catalog";
import { Row, type SectionProps } from "./Field";
import { Preview } from "./Preview";

export function Appearance(props: SectionProps) {
  return (
    <>
      <Row name="appearance" title={settings.appearance.title} target={props.target}>
        <ToggleGroup class="w-full" variant="outline" role="radiogroup" accessibilityLabel="界面外观" value={[props.prefs.appearance.value()]}
          onChange={({ value: [mode] }) => {
            if (mode === "system" || mode === "light" || mode === "dark") props.prefs.appearance.change(mode);
          }}>
          <ToggleGroupItem class="flex-1 px-1" value="system">跟随系统</ToggleGroupItem>
          <ToggleGroupItem class="flex-1 px-1" value="light">浅色</ToggleGroupItem>
          <ToggleGroupItem class="flex-1 px-1" value="dark" testID="appearance-dark">深色</ToggleGroupItem>
        </ToggleGroup>
      </Row>
      <Text class="mt-6 mb-2 text-sm font-medium text-muted-foreground">工作区预览</Text>
      <View testID="appearance-preview" class="flex-row rounded-lg border border-border bg-background overflow-hidden">
        <If when={windowSize().width >= 760}>
          <View class="w-36 bg-card border-r border-border">
            <View class="flex-row items-center gap-2 px-3 min-h-10 border-b border-border">
              <Icon icon={Monitor} class="text-muted-foreground" />
              <Text class="text-sm font-semibold text-foreground">本机</Text>
            </View>
            <Text class="px-3 pt-3 pb-1 text-xs text-muted-foreground">终端会话</Text>
            <Text class="mx-1 px-2 py-2 rounded-md bg-accent text-sm text-foreground truncate">终端 1</Text>
          </View>
        </If>
        <View class="flex-1 min-w-0">
          <View class="flex-row items-center gap-2 px-3 min-h-10 border-b border-border">
            <Icon icon={Terminal} class="text-primary" />
            <Text class="text-sm font-medium text-foreground">终端 1</Text>
          </View>
          <Preview prefs={props.prefs} embedded />
          <Text class="px-3 py-1 text-xs text-muted-foreground truncate">{props.prefs.themes.selected()?.label}</Text>
        </View>
      </View>
    </>
  );
}
