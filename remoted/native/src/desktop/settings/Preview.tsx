import { Text, View } from "nsh";
import type { Preferences } from "../preferences";
import { rgb, type ThemeColors } from "../theme-source";

// Same bundled families and fallback order as the native terminal renderer.
const families = {
  hack: "Hack Nerd Font Mono, Symbols Nerd Font Mono, Maple Mono NF CN, monospace",
  maple: "Maple Mono NF CN, Symbols Nerd Font Mono, Hack Nerd Font Mono, monospace",
};

export function Preview(props: { prefs: Preferences; embedded?: boolean; colors?: ThemeColors; details?: boolean }) {
  const theme = () => props.colors ?? props.prefs.themes.selected();
  const text = () => ({
    fontFamily: families[props.prefs.face.value()],
    fontSize: props.prefs.font(),
    lineHeight: props.prefs.font() * props.prefs.lineHeight.value(),
  });
  return (
    <View testID="terminal-preview" class="p-4 bg-muted overflow-hidden"
      classList={{ "flex-1 min-h-[152px]": props.embedded, "mt-4 rounded-lg": !props.embedded }}
      style={theme() && { backgroundColor: rgb(theme()!.background) }}>
      <Text class="text-foreground truncate" style={[text(), theme() && { color: rgb(theme()!.foreground) }]}>小橘终端</Text>
      <Text class="text-foreground truncate" style={[text(), theme() && { color: rgb(theme()!.foreground) }]}>
        <Text style={theme() && { color: rgb(theme()!.palette[2]) }}>λ </Text>
        <Text style={theme() && { color: rgb(theme()!.palette[4]) }}>~/app </Text>
        $ ls -la --color=auto 0123456789
      </Text>
      <If when={props.details ? theme() : undefined}>
        {colors => (
          <>
            <View class="flex-row items-center mt-1">
              <View testID="preview-selection" style={{ backgroundColor: rgb(colors().selection_background) }}>
                <Text style={[text(), { color: rgb(colors().selection_foreground) }]}>选区</Text>
              </View>
              <View testID="preview-cursor" style={{ backgroundColor: rgb(colors().cursor) }}>
                <Text style={[text(), { color: rgb(colors().cursor_text) }]}>A</Text>
              </View>
            </View>
            <View class="flex-row mt-3 rounded-sm overflow-hidden">
              <Each of={colors().palette.slice(0, 16)} key="index">
                {color => <View class="flex-1 h-3" style={{ backgroundColor: rgb(color()) }} />}
              </Each>
            </View>
          </>
        )}
      </If>
    </View>
  );
}
