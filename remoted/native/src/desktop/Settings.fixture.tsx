import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { Workspace } from "../workspace/Workspace";
import { preferences } from "./preferences";
import { Settings } from "./Settings";

// Exercise the real settings without spawning a user's login shell in a test.
mount(() => {
  const prefs = preferences();
  const open = signal(false);
  const palette = () => JSON.parse(prefs.themes.patch() ?? "{}");
  return (
    <View class="flex-1">
      <Workspace sessions={[{ id: "test", title: "测试" }]} active="test" onSelect={() => {}}
        shortcuts={prefs.zoomKeys} shortcutsBlocked={open}>
        <Button onPress={() => open.set(true)}>设置</Button>
        <Text>{`${prefs.appearance.value()} ${prefs.face.value()} ${prefs.font()} pt`}</Text>
        <Text>{`${prefs.themes.selected()?.id} ${palette().background} ${palette().palette?.length}`}</Text>
      </Workspace>
      <Settings open={open()} prefs={prefs} onClose={() => open.set(false)} />
    </View>
  );
});
