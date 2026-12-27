import { Scroll, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Unplug } from "nsh-icon-lucide";
import { safeAreaPadding } from "./workspace";

// No mobile transport yet. This entry has no dependency on the desktop PTY
// or the read-only replay fixture.
export function MobileHome() {
  return (
    <View class="flex-1 bg-background" style={safeAreaPadding()}>
      <View class="min-h-12 justify-center px-4 py-2 border-b border-border">
        <Text role="header" class="text-base font-semibold text-foreground">小橘终端</Text>
      </View>
      <Scroll class="flex-1 min-h-0" contentClass="grow justify-center items-center gap-2 px-4 py-4">
        <Icon icon={Unplug} size={32} class="text-muted-foreground" />
        <Text role="status" class="text-lg font-medium text-foreground">未连接</Text>
        <Text class="text-center text-base text-muted-foreground">移动端暂不支持直连终端。</Text>
      </Scroll>
    </View>
  );
}
