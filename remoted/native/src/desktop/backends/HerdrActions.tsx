import { computed, linkedSignal, signal, Text, View } from "nsh";
import { Button, Input, Select } from "nsh-longbridge";
import { cleanTitle } from "../local-workspace";

export interface Session {
  id: string;
  label: string;
  workspace?: string;
  tab?: string;
  revision?: string;
}
export type Edit = (id: string, revision: string, action: string, value: string) => Promise<string>;

const choices = [
  { value: "newTab", title: "新建标签" },
  { value: "right", title: "向右拆分窗格" },
  { value: "down", title: "向下拆分窗格" },
  { value: "nameWorkspace", title: "重命名工作区" },
  { value: "nameTab", title: "重命名标签" },
  { value: "namePane", title: "重命名窗格" },
  { value: "closePane", title: "关闭窗格" },
  { value: "closeTab", title: "关闭标签" },
  { value: "closeWorkspace", title: "关闭工作区" },
];

export function HerdrActions(props: {
  row: Session; rows: Session[]; busy: boolean;
  onApply: (row: Session, action: string, value: string) => void;
}) {
  const action = linkedSignal<string | null>(() => { props.row.id; return null; });
  const name = signal("");
  const destructive = () => !!action()?.startsWith("close");
  const named = () => action() === "newTab" || !!action()?.startsWith("name");
  const target = computed(() => {
    const { workspace, tab, label } = props.row;
    const group = props.rows.filter(s => s.workspace === workspace);
    if (action()?.endsWith("Workspace")) return { label: workspace, count: group.length };
    if (action()?.endsWith("Tab")) return { label: `${workspace} / ${tab}`, count: group.filter(s => s.tab === tab).length };
    return { label: `${workspace} / ${tab} / ${label}`, count: 1 };
  });
  function apply() {
    const operation = action(), title = named() ? cleanTitle(name()) : "";
    if (!operation || props.busy || (named() && !title)) return;
    props.onApply(props.row, operation, title);
  }
  return <View class="gap-2">
    <Select class="w-full" triggerClass="w-full" triggerTestID="herdr-action" accessibilityLabel="管理 Herdr"
      items={choices} placeholder="管理 Herdr…" value={action()} disabled={props.busy}
      onChange={({ value }) => { name.set(""); action.set(value); }} />
    <If when={!!action()}>
      <Text class="text-sm text-muted-foreground">{`Herdr 服务端 · ${target().label}`}</Text>
      <If when={named()}>
        <Input testID="herdr-name" accessibilityLabel="新名称" placeholder="输入新名称" maxLength={64}
          value={name()} onChange={({ value }) => name.set(value)} />
      </If>
      <If when={destructive()}>
        <Text role="alert" class="text-sm text-destructive">{`这会在 Herdr 中结束 ${target().count} 个窗格的任务，影响所有客户端。只想断开请关闭本机标签。`}</Text>
      </If>
      <View class="flex-row flex-wrap gap-2 justify-end">
        <Button variant="ghost" disabled={props.busy} onPress={() => action.set(null)}>放弃修改</Button>
        <Button variant={destructive() ? "destructive" : "default"} disabled={props.busy || (named() && !cleanTitle(name()))}
          onPress={apply}>{destructive() ? "确认在服务端关闭" : "应用修改"}</Button>
      </View>
    </If>
  </View>;
}
