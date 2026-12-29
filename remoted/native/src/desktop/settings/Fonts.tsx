import { Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Minus, Plus, RotateCcw } from "nsh-icon-lucide";
import { Button, Slider, ToggleGroup, ToggleGroupItem } from "nsh-longbridge";
import { defaultFont, lineHeightRange, maxFont, minFont } from "../preferences";
import { settings } from "./catalog";
import { Row, type SectionProps } from "./Field";
import { Preview } from "./Preview";

export function Fonts(props: SectionProps) {
  return (
    <>
      <Row name="font" title={settings.font.title} target={props.target}>
        <ToggleGroup class="w-full" variant="outline" role="radiogroup" accessibilityLabel="终端字体" value={[props.prefs.face.value()]}
          onChange={({ value: [face] }) => {
            if (face === "hack" || face === "maple") props.prefs.face.change(face);
          }}>
          <ToggleGroupItem class="flex-1 px-1" value="hack">Hack</ToggleGroupItem>
          <ToggleGroupItem class="flex-1 px-1" value="maple" testID="font-maple">Maple Mono</ToggleGroupItem>
        </ToggleGroup>
      </Row>
      <Row name="fontSize" title={settings.fontSize.title} target={props.target}>
        <View class="flex-row flex-wrap items-center gap-2">
          <Button variant="outline" iconOnly disabled={props.prefs.font() === minFont} accessibilityLabel="减小字号"
            onPress={() => props.prefs.decrease()}><Icon icon={Minus} /></Button>
          <Text class="w-14 text-center text-foreground">{`${props.prefs.font()} pt`}</Text>
          <Button variant="outline" iconOnly disabled={props.prefs.font() === maxFont} accessibilityLabel="增大字号"
            onPress={() => props.prefs.increase()}><Icon icon={Plus} /></Button>
          <Button variant="ghost" disabled={props.prefs.font() === defaultFont} onPress={() => props.prefs.reset()}>还原</Button>
        </View>
      </Row>
      <Row name="lineHeight" title={settings.lineHeight.title} target={props.target}>
        <View class="flex-row items-center gap-3">
          <Slider class="flex-1" min={lineHeightRange.min} max={lineHeightRange.max} step={0.01}
            value={props.prefs.lineHeight.value()} testID="line-height" accessibilityLabel="行高"
            formatValue={value => value.toFixed(2)} onChange={({ value }) => {
              if (typeof value === "number") props.prefs.lineHeight.change(Number(value.toFixed(2)));
            }} />
          <Text class="text-sm text-foreground">{props.prefs.lineHeight.value().toFixed(2)}</Text>
          <Button variant="ghost" iconOnly disabled={props.prefs.lineHeight.value() === lineHeightRange.initial}
            accessibilityLabel="还原行高" onPress={() => props.prefs.lineHeight.change(lineHeightRange.initial)}>
            <Icon icon={RotateCcw} />
          </Button>
        </View>
      </Row>
      <Preview prefs={props.prefs} />
    </>
  );
}
