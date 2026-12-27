import { computed, effect, signal, View, type ViewRef } from "nsh";
import { Tabs, TabsClose, TabsList, TabsTrigger, ThemeScope, Tooltip } from "nsh-longbridge";
import { SessionLabel, sessionName } from "./SessionLabel";
import type { WorkspaceProps } from "./Workspace";

interface SessionTabsProps extends Pick<WorkspaceProps, "sessions" | "active" | "onSelect" | "onActivate" | "onClose"> {
  compact: boolean;
}

export function SessionTabs(props: SessionTabsProps) {
  const viewport = signal(0);
  const width = computed(() => {
    const count = Math.max(1, props.sessions.length);
    return Math.min(200, Math.max(140, (viewport() - 4 * (count - 1)) / count));
  });
  const tall = computed(() => props.compact || props.sessions.some(session => session.agent));
  let focused = false;

  return (
    <View class="flex-1 min-w-0" onLayout={({ bounds }) => viewport.set(bounds.size.width)}
      onFocusIn={() => { focused = true; }} onFocusOut={() => { focused = false; }}>
      {/* TabsList's inner scroll view sizes itself from the token, not its outer class. */}
      <ThemeScope tokens={{ "tabs-list-height-md": tall() ? "56px" : "40px" }}>
        <Tabs value={props.active ?? ""} onChange={({ value }) => props.onSelect(value)}>
          <TabsList testID="session-tabs" variant="line" overflow="scroll" accessibilityLabel="终端标签"
            class={tall() ? "h-14 gap-1" : "h-10 gap-1"}>
            <Each of={props.sessions} key={item => item.id}>
              {(item, index) => {
                const tab = signal<ViewRef>();
                // A newly appended tab has no geometry in the first reactive
                // effect. Also reveal it after the first committed layout.
                const reveal = () => {
                  if (props.active === item().id) tab()?.reveal({ horizontal: "nearest", animated: false });
                };
                // A controlled change (sidebar, resize or Ctrl+PageUp/Down) doesn't trigger TabsList's press reveal.
                effect(() => {
                  if (props.active !== item().id || !viewport()) return;
                  index();
                  width();
                  reveal();
                  if (focused) tab()?.focus();
                });
                return (
                  <TabsTrigger ref={tab} onLayout={reveal} value={item().id} testID={`session-tab-${item().id}`}
                    accessibilityLabel={sessionName(item())} tooltip={<Tooltip>{sessionName(item())}</Tooltip>}
                    class={tall() ? "flex-none h-12 px-2" : "flex-none h-9 px-2"} style={{ width: width() }}
                    onPress={() => props.onActivate?.()}
                    onClose={() => props.onClose?.(item().id)}>
                    <SessionLabel session={item()} compact={props.compact} />
                    <If when={props.onClose}>
                      <TabsClose accessibilityLabel={`关闭 ${item().title}`}
                        class={props.compact ? "h-12 w-12" : "h-6 w-6"} />
                    </If>
                  </TabsTrigger>
                );
              }}
            </Each>
          </TabsList>
        </Tabs>
      </ThemeScope>
    </View>
  );
}
