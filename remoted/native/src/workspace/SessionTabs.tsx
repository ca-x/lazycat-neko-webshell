import { computed, effect, signal, View, type ViewRef, type WheelEvent } from "nsh";
import { Tabs, TabsClose, TabsList, TabsTrigger, ThemeScope, Tooltip } from "nsh-longbridge";
import { SessionLabel, sessionName } from "./SessionLabel";
import type { WorkspaceProps } from "./Workspace";

interface SessionTabsProps extends Pick<WorkspaceProps, "sessions" | "active" | "onSelect" | "onActivate" | "onClose" | "onRename"> {
  compact: boolean;
  onStep: (delta: number) => void;
}

export function SessionTabs(props: SessionTabsProps) {
  const viewport = signal(0);
  const width = computed(() => {
    const count = Math.max(1, props.sessions.length);
    const minimum = Math.min(viewport() || 200, props.compact ? 160 : 168);
    return Math.min(200, Math.max(minimum, (viewport() - 4 * (count - 1)) / count));
  });
  // A program report must not change the PTY grid just by appearing in a tab.
  const tall = () => props.compact;
  // The native trigger centers an intrinsic-size wrapper around the label and
  // close button. Bound the label so a long title cannot push the button out.
  const labelWidth = () => width() - 18 - (props.onClose ? (tall() ? 56 : 32) : 0);
  let focused = false;
  let accumulated = 0, switchedAt = 0;
  function wheel({ modifiers, delta, deltaMode }: WheelEvent) {
    // Keep horizontal scrolling and modified gestures for the tabs' scroll area.
    if (props.sessions.length < 2 || modifiers.control || modifiers.platform || modifiers.shift ||
        Math.abs(delta.x) > Math.abs(delta.y)) { accumulated = 0; return; }
    const now = Date.now();
    if (now - switchedAt < 180) return;
    accumulated += delta.y * (deltaMode === "lines" ? 16 : 1);
    if (Math.abs(accumulated) < 28) return;
    props.onStep(Math.sign(accumulated));
    accumulated = 0;
    switchedAt = now;
  }

  return (
    <View class="flex-1 min-w-0" onWheel={wheel} onLayout={({ bounds }) => viewport.set(bounds.size.width)}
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
                    onPress={({ clickCount }) => {
                      if (clickCount === 2 && props.onRename) props.onRename(item().id);
                      else props.onActivate?.(item().id);
                    }}
                    onClose={() => props.onClose?.(item().id)}>
                    <SessionLabel session={item()} compact={props.compact} inline={!props.compact} width={labelWidth()} />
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
