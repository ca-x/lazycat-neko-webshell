import { effect, fontScale, signal, Text, View, windowSize, type JSX, type ViewRef } from "nsh";
import { Field, FieldContent, FieldDescription, FieldLabel, Switch } from "nsh-longbridge";
import type { Preferences } from "../preferences";
import type { Setting } from "./catalog";

export interface SectionProps {
  prefs: Preferences;
  target?: string;
}

interface RowProps {
  name: Setting;
  title: string;
  target?: string;
  children: JSX.Element;
  toggle?: boolean;
  description?: string;
}

export function Row(props: RowProps) {
  const field = signal<ViewRef>();
  const stacked = () => !props.toggle && windowSize().width < 560 * fontScale();
  const matched = () => props.target === props.name;
  // A search can jump to a row in a new panel or in the already mounted panel.
  function reveal() {
    if (matched()) field()?.reveal({ vertical: "nearest", animated: false });
  }
  effect(reveal);
  return (
    <Field ref={field} onLayout={reveal} testID={`setting-${props.name}`}
      orientation={stacked() ? "vertical" : "horizontal"}
      class="min-h-16 py-3 border-b border-border" classList={{ "bg-accent": matched() }}>
      <If when={props.toggle} else={
        <FieldLabel class={stacked() ? "" : "w-[156px] flex-none"}><Text>{props.title}</Text></FieldLabel>
      }>
        <FieldContent>
          <FieldLabel><Text>{props.title}</Text></FieldLabel>
          <If when={props.description}><FieldDescription>{props.description}</FieldDescription></If>
        </FieldContent>
      </If>
      <View class={props.toggle ? "shrink-0" : stacked() ? "gap-2" : "gap-2 flex-1 min-w-0"}>
        {props.children}
        <If when={!props.toggle && props.description}><FieldDescription>{props.description}</FieldDescription></If>
      </View>
    </Field>
  );
}

export function Toggle(props: Pick<RowProps, "name" | "title" | "description" | "target"> & {
  checked: boolean; onChange: (checked: boolean) => void;
}) {
  return (
    <Row name={props.name} title={props.title} target={props.target} toggle description={props.description}>
      <Switch testID={`switch-${props.name}`} accessibilityLabel={props.title}
        checked={props.checked} onChange={({ checked }) => props.onChange(checked)} />
    </Row>
  );
}
