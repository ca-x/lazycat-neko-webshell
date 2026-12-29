import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { Workspace } from "../workspace/Workspace";
import { preferences } from "./preferences";
import { protocol } from "./protocol";
import { Settings } from "./Settings";

// Exercise the real settings without spawning a user's login shell in a test.
mount(() => {
  const prefs = preferences();
  const links = protocol({
    async association() { return { state: "missing", owned: false }; },
    async ming() { return null; },
    async launch() { return "idle"; },
  });
  const dialog = signal<"settings" | "plugins">();
  const open = () => !!dialog();
  const palette = () => JSON.parse(prefs.themes.patch() ?? "{}");
  return (
    <View class="flex-1">
      <Workspace sessions={[{ id: "test", title: "测试" }]} active="test" onSelect={() => {}}
        shortcuts={prefs.zoomKeys} shortcutsBlocked={open}>
        <Button onPress={() => { links.openSettings(); dialog.set("settings"); }}>设置</Button>
        <Button onPress={() => { links.openSettings(); dialog.set("plugins"); }}>管理插件</Button>
        <Text>{`${prefs.appearance.value()} ${prefs.face.value()} ${prefs.font()} pt`}</Text>
        <Text>{`${prefs.themes.selected()?.id} ${palette().background} ${palette().palette?.length}`}</Text>
        <Text>{`${prefs.lineHeight.value()} ${prefs.cursorStyle.value()} ${prefs.cursorBlink.value()} ${prefs.scrollback.value()}`}</Text>
        <Text>{`pomodoro:${prefs.plugins.pomodoro.value()} diagnostics:${prefs.plugins["terminal-diagnostics"].value()}`}</Text>
      </Workspace>
      <Settings open={open()} prefs={prefs} protocol={links} onClose={() => dialog.set(undefined)}
        initialCategory={dialog() === "plugins" ? "plugins" : "appearance"} />
    </View>
  );
});
