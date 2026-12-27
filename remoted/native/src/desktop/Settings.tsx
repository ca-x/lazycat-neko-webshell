import type { Protocol } from "./protocol";
import { ProtocolSettings } from "./ProtocolSettings";
import { Scroll, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { Minus, Plus } from "nsh-icon-lucide";
import { Button, Dialog, DialogContent, DialogHeader, DialogTitle, Select } from "nsh-longbridge";
import { defaultFont, maxFont, minFont, type preferences } from "./preferences";

interface SettingsProps {
  open: boolean;
  protocol?: Protocol;
  prefs: ReturnType<typeof preferences>;
  onClose: () => void;
}

export function Settings(props: SettingsProps) {
  const { appearance, themes, chooseTheme, face, font, increase, decrease, reset } = props.prefs;
  return (
    <Dialog open={props.open} accessibilityLabel="终端设置" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <DialogContent style={{ width: Math.min(396, windowSize().width - 24), maxHeight: windowSize().height - 16 }}
        overlayClass="bg-overlay/40">
        <DialogHeader><DialogTitle>终端设置</DialogTitle></DialogHeader>
        <Scroll class="min-h-0 shrink" contentClass="gap-4 p-1">
          <View class="gap-2">
            <Text class="text-sm font-medium text-foreground">界面外观</Text>
            <View class="flex-row gap-1">
              <Button variant="outline" class="flex-1 px-1" selected={appearance.value() === "system"}
                onPress={() => appearance.change("system")}>跟随系统</Button>
              <Button variant="outline" class="flex-1 px-1" selected={appearance.value() === "light"}
                onPress={() => appearance.change("light")}>浅色</Button>
              <Button variant="outline" class="flex-1 px-1" selected={appearance.value() === "dark"}
                onPress={() => appearance.change("dark")}>深色</Button>
            </View>
          </View>
          <View class="gap-2">
            <Text class="text-sm font-medium text-foreground">终端配色</Text>
            <Select class="w-full" triggerClass="w-full" items={themes.catalog()?.items ?? []} disabled={!themes.catalog()} value={themes.selected()?.id}
              triggerTestID="theme-picker" searchTestID="theme-query" accessibilityLabel="终端配色"
              placeholder={themes.catalog() === null ? "无法读取内置配色" : "正在读取配色…"}
              searchable searchPlaceholder="搜索配色" empty={<Text>没有匹配的配色</Text>}
              onChange={({ value }) => chooseTheme(value)} />
          </View>
          <View class="gap-2">
            <Text class="text-sm font-medium text-foreground">终端字体</Text>
            <View class="flex-row gap-1">
              <Button variant="outline" class="flex-1 px-1" selected={face.value() === "hack"}
                onPress={() => face.change("hack")}>Hack</Button>
              <Button variant="outline" class="flex-1 px-1" selected={face.value() === "maple"}
                onPress={() => face.change("maple")}>Maple Mono</Button>
            </View>
          </View>
          <View class="gap-2">
            <Text class="text-sm font-medium text-foreground">终端字号</Text>
            <View class="flex-row items-center gap-2">
              <Button variant="outline" iconOnly disabled={font() === minFont} accessibilityLabel="减小字号" onPress={decrease}>
                <Icon icon={Minus} size={16} />
              </Button>
              <Text class="w-14 text-center text-foreground">{`${font()} pt`}</Text>
              <Button variant="outline" iconOnly disabled={font() === maxFont} accessibilityLabel="增大字号" onPress={increase}>
                <Icon icon={Plus} size={16} />
              </Button>
              <Button variant="ghost" disabled={font() === defaultFont} onPress={reset}>还原</Button>
            </View>
          </View>
          <If when={props.protocol && props.protocol.association().state !== "unavailable"}>
            <ProtocolSettings model={props.protocol!} />
          </If>
        </Scroll>
      </DialogContent>
    </Dialog>
  );
}
