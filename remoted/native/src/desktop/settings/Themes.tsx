import { Text, View } from "nsh";
import { Button, Select } from "nsh-longbridge";
import { settings } from "./catalog";
import { Row, type SectionProps } from "./Field";
import { ThemeEditor } from "./ThemeEditor";

export function Themes(props: SectionProps) {
  const themes = props.prefs.themes;
  return (
    <>
      <Row name="theme" title={settings.theme.title} target={props.target}>
        <Select class="w-full" triggerClass="w-full" items={themes.items()}
          disabled={!themes.catalog() || themes.busy()} value={themes.selected()?.id}
          triggerTestID="theme-picker" searchTestID="theme-query" accessibilityLabel="终端配色"
          placeholder={themes.catalog() === null ? "无法读取内置配色" : "正在读取配色…"}
          searchable searchPlaceholder="搜索配色" empty={<Text>没有匹配的配色</Text>}
          onChange={({ value }) => props.prefs.chooseTheme(value)} />
      </Row>
      <If when={themes.warning()}>
        <View class="mt-3 gap-2 items-start">
          <Text role="alert" class="text-sm text-destructive">{`${themes.warning()} 仅临时切换，不会保存更改。`}</Text>
          <Button variant="outline" disabled={themes.busy()} onPress={() => void themes.load()}>重新读取</Button>
        </View>
      </If>
      <If when={themes.catalog()}><ThemeEditor prefs={props.prefs} target={props.target} /></If>
    </>
  );
}
