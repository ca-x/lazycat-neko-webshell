import { computed, Scroll, signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Search } from "nsh-icon-lucide";
import { Combobox, Select, TabsList, TabsTrigger } from "nsh-longbridge";
import { categories, searchSettings, settings, type Category, type Setting } from "./catalog";

type Available = (typeof categories[number])[];

export function SettingsSearch(props: { available: Available; compact: boolean; onChoose: (setting: Setting) => void }) {
  const query = signal("");
  const matches = computed(() => searchSettings(query(), props.available));
  return (
    <View class="flex-row flex-1 min-w-0 items-center gap-2" classList={{ "max-w-[340px]": !props.compact }}>
      <Icon icon={Search} class="text-muted-foreground" />
      <Combobox class="flex-1 min-w-0" showTrigger={false} value={[]} items={matches()} query={query()}
        inputTestID="settings-search" placeholder="搜索设置和插件" accessibilityLabel="搜索设置和插件"
        empty={<Text class="text-sm text-muted-foreground">没有找到匹配项，试试其他设置或插件名称。</Text>}
        onQueryChange={event => query.set(event.query)} onOpenChange={({ open }) => { if (!open) query.set(""); }}
        renderItem={entry => {
          // Outgoing native list rows can still render after the query changed.
          const field = settings[entry.value as Setting];
          const category = categories.find(item => item.value === field.category)!;
          return (
            <View class="flex-row items-center flex-1 gap-2 min-w-0" testID={`result-${entry.value}`}>
              <Icon icon={category.icon} class="text-muted-foreground" />
              <Text class="flex-1 min-w-0 text-sm text-foreground truncate">{field.title}</Text>
              <If when={category.title !== field.title}>
                <Text class="text-xs text-muted-foreground">{category.title}</Text>
              </If>
            </View>
          );
        }}
        onChange={({ value }) => {
          const match = matches().find(item => item.value === value[0]);
          if (match) props.onChoose(match.value);
        }} />
    </View>
  );
}

export function CategorySelect(props: { available: Available; selected: Category; onSelect: (value: string | null) => void }) {
  return (
    <View class="px-4 py-2 gap-3 border-b border-border flex-row items-center shrink-0">
      <Text class="text-sm text-muted-foreground">设置分类</Text>
      <Select class="flex-1 min-w-0" triggerClass="w-full" items={props.available} value={props.selected}
        accessibilityLabel="设置分类" triggerTestID="settings-category" onChange={({ value }) => props.onSelect(value)} />
    </View>
  );
}

export function Sidebar(props: { available: Available }) {
  return (
    <Scroll class="w-[188px] shrink-0 min-h-0 border-r border-border bg-card" contentClass="py-4 px-3">
      <TabsList variant="line" accessibilityLabel="设置分类" class="w-full gap-1">
        <Each of={props.available} key={item => item.value}>
          {item => (
            <TabsTrigger class="w-full h-11 flex-none justify-start px-3 gap-3" value={item().value}
              classList={{ "mt-3": item().value === "fonts" || item().value === "plugins" }}
              accessibilityLabel={item().title} textValue={item().title} testID={`settings-tab-${item().value}`}>
              <Icon icon={item().icon} size={18} />
              <Text class="text-sm font-medium">{item().title}</Text>
            </TabsTrigger>
          )}
        </Each>
      </TabsList>
    </Scroll>
  );
}
