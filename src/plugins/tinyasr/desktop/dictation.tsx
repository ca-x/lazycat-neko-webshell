import { Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Mic, Square } from "nsh-icon-lucide";
import { Button } from "nsh-longbridge";
import type { Dictation, PluginHost } from "../../../../remoted/native/src/plugins/host";
import { operation } from "./operation";

export function bindDictation(host: () => PluginHost | undefined): Dictation {
  return append => {
    const task = operation(host, append);
    const recording = () => task.phase() === "recording";
    function Controls(props: { disabled: boolean }) {
      return (
        <If when={host()}>
          <If when={task.error()}><Text class="text-sm text-destructive" role="alert">{task.error()}</Text></If>
          <View class="flex-row items-center flex-wrap gap-2">
            <If when={task.phase()} else={
              <>
                <Button variant="outline" testID="voice-start" disabled={props.disabled} onPress={() => task.start("record")}>
                  <Icon icon={Mic} size={16} />听写
                </Button>
                <Text class="flex-1 text-xs text-muted-foreground">本机识别，最长 60 秒。文字仅加入草稿。</Text>
              </>
            }>
              <Text class={recording() ? "text-sm text-destructive" : "text-sm text-muted-foreground"}>
                {recording() ? `录音中 · ${task.elapsed()} / 60 秒` : task.phase() === "decoding" ? "正在本机识别…" : "正在打开麦克风…"}
              </Text>
              <If when={recording()}>
                <Button variant="outline" testID="voice-finish" onPress={task.finish}><Icon icon={Square} size={14} />完成</Button>
              </If>
              <Button variant="ghost" testID="voice-cancel" onPress={task.cancel}>取消</Button>
            </If>
          </View>
        </If>
      );
    }
    return { Controls, busy: () => !!task.phase() };
  };
}
