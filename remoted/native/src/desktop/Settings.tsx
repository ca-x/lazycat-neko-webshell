import { computed, linkedSignal, Scroll, Text, View, windowSize, type JSX } from "nsh";
import { Icon } from "nsh-icon";
import { X } from "nsh-icon-lucide";
import { Button, Dialog, DialogContent, DialogTitle, Tabs, TabsContent, ThemeScope } from "nsh-longbridge";
import { desktopPlugins } from "../plugins/entries.generated";
import type { Preferences } from "./preferences";
import type { Protocol } from "./protocol";
import { ProtocolSettings } from "./ProtocolSettings";
import { About } from "./settings/About";
import { Appearance } from "./settings/Appearance";
import { categories, settings, type Category, type Setting } from "./settings/catalog";
import { Fonts } from "./settings/Fonts";
import { CategorySelect, SettingsSearch, Sidebar } from "./settings/Navigation";
import { Terminal } from "./settings/Terminal";
import { Themes } from "./settings/Themes";

interface SettingsProps {
  open: boolean;
  initialCategory?: Category;
  protocol?: Protocol;
  prefs: Preferences;
  onClose: () => void;
}

const compact = () => windowSize().width <= 760;

function Panel(props: { value: Category; children: JSX.Element }) {
  const info = () => categories.find(item => item.value === props.value)!;
  return (
    <TabsContent class="flex-1 min-w-0 min-h-0" value={props.value} accessibilityLabel={info().title}>
      <Scroll class="flex-1 min-h-0" testID={`settings-panel-${props.value}`}
        contentClass={compact() ? "p-4" : "p-6"}>
        <View class="gap-1 mb-3">
          <Text role="header" class="text-xl font-semibold text-foreground">{info().title}</Text>
          <Text class="text-sm text-muted-foreground">{info().description}</Text>
        </View>
        {props.children}
      </Scroll>
    </TabsContent>
  );
}

export function Settings(props: SettingsProps) {
  const page = linkedSignal<{ category: Category; target?: Setting } | null>(() =>
    props.open ? { category: props.initialCategory ?? "appearance" } : null);
  const hasMing = computed(() => !!props.protocol && props.protocol.association().state !== "unavailable");
  const available = computed(() => categories.filter(item => item.value !== "ming" || hasMing()));
  const selected = computed(() => available().find(item => item.value === page()?.category)?.value ?? "appearance");
  const target = () => page()?.target;
  const preview = () => ["appearance", "fonts", "themes"].includes(selected());
  function select(value: string | null, setting?: Setting) {
    const group = available().find(item => item.value === value);
    if (group) page.set({ category: group.value, target: setting });
  }
  return (
    <ThemeScope tokens={{ "dialog-padding": "0px", "dialog-gap": "0px", "dialog-max-width": "940px" }}>
      <Dialog open={props.open} accessibilityLabel="终端设置" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
        <DialogContent placement={compact() ? "fullScreen" : "center"} showCloseButton={false}
          style={compact() ? {} : { width: Math.min(940, windowSize().width - 40), height: Math.min(720, windowSize().height - 48) }}
          overlayClass={preview() ? "bg-transparent" : "bg-overlay/40"}>
          <View class="shrink-0 min-h-16 flex-row items-center gap-3 px-4 border-b border-border">
            <View class={compact() ? "shrink-0" : "flex-1"}>
              <DialogTitle>{compact() ? "设置" : "终端设置"}</DialogTitle>
            </View>
            <SettingsSearch available={available()} compact={compact()} onChoose={setting => select(settings[setting].category, setting)} />
            <Button iconOnly variant="ghost" class={compact() ? "min-w-12 min-h-12" : ""} accessibilityLabel="关闭设置" onPress={() => props.onClose()}>
              <Icon icon={X} size={18} />
            </Button>
          </View>
          <If when={compact()}>
            <CategorySelect available={available()} selected={selected()} onSelect={select} />
          </If>
          <Tabs class="flex-1 min-h-0 min-w-0 gap-0" orientation="vertical" value={selected()}
            onChange={({ value }) => select(value)}>
            <If when={!compact()}><Sidebar available={available()} /></If>
            <Panel value="appearance"><Appearance prefs={props.prefs} target={target()} /></Panel>
            <Panel value="terminal"><Terminal prefs={props.prefs} target={target()} /></Panel>
            <Panel value="fonts"><Fonts prefs={props.prefs} target={target()} /></Panel>
            <Panel value="themes"><Themes prefs={props.prefs} target={target()} /></Panel>
            <Panel value="plugins">
              <Each of={desktopPlugins} key={plugin => plugin.id}>
                {item => {
                  const { id, Settings: PluginSettings } = item();
                  const preference = props.prefs.plugins[id];
                  return <PluginSettings enabled={preference.value()} onChange={preference.change} target={target()} />;
                }}
              </Each>
            </Panel>
            <If when={hasMing()}><Panel value="ming"><ProtocolSettings model={props.protocol!} /></Panel></If>
            <Panel value="about"><About prefs={props.prefs} /></Panel>
          </Tabs>
        </DialogContent>
      </Dialog>
    </ThemeScope>
  );
}
