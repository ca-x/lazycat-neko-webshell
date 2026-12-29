import { NumberInput, Select } from "nsh-longbridge";
import { scrollbackRange } from "../preferences";
import { settings } from "./catalog";
import { Row, Toggle, type SectionProps } from "./Field";

const styles = [
  { value: "block", title: "块" },
  { value: "bar", title: "竖线" },
  { value: "underline", title: "下划线" },
];

export function Terminal(props: SectionProps) {
  return (
    <>
      <Row name="cursorStyle" title={settings.cursorStyle.title} target={props.target}>
        <Select items={styles} triggerClass="w-full" class="w-full" value={props.prefs.cursorStyle.value()}
          accessibilityLabel="光标" triggerTestID="cursor-style" onChange={({ value }) => {
            if (value === "block" || value === "bar" || value === "underline") props.prefs.cursorStyle.change(value);
          }} />
      </Row>
      <Toggle name="cursorBlink" title={settings.cursorBlink.title} target={props.target}
        checked={props.prefs.cursorBlink.value()} onChange={checked => props.prefs.cursorBlink.change(checked)} />
      <Row name="scrollback" title={settings.scrollback.title} target={props.target} description="仅对新建终端生效。">
        <NumberInput class="w-44" testID="scrollback" accessibilityLabel="回滚行数"
          min={scrollbackRange.min} max={scrollbackRange.max} step={1000} value={props.prefs.scrollback.value()}
          onChange={({ value }) => { if (value !== null) props.prefs.scrollback.change(value); }} />
      </Row>
    </>
  );
}
