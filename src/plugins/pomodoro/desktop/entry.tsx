import { Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Check, Play, Square } from "nsh-icon-lucide";
import { Button, Field, FieldLabel, NumberInput, Progress } from "nsh-longbridge";
import { clock, mountPomodoro } from "./renderer";
import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { pomodoroSetting, PomodoroSettings } from "./settings";

export const plugin: DesktopPlugin = {
  setting: pomodoroSetting,
  Settings: PomodoroSettings,
  mount({ host, badge }) {
    const timer = mountPomodoro(host, badge);
    return () => <PomodoroPanel renderer={timer} />;
  },
};

type Renderer = ReturnType<typeof mountPomodoro>;
const valid = (n: number | null, max: number) => n !== null && Number.isInteger(n) && n >= 1 && n <= max;

function PomodoroPanel(props: { renderer: Renderer }) {
  const task = () => props.renderer.state();
  const idle = () => task()?.status === "idle";
  const running = () => task()?.status === "running";
  const editable = () => idle() && !props.renderer.busy();
  const validMinutes = () => valid(props.renderer.minutes(), 180);
  const validRounds = () => valid(props.renderer.rounds(), 8);
  const time = () => {
    if (running()) return clock(props.renderer.remaining());
    if (!idle()) return "00:00";
    return validMinutes() ? clock(props.renderer.minutes()! * 60_000) : "--:--";
  };
  const progress = () => {
    const state = task();
    if (!state || idle()) return 0;
    if (!running()) return 100;
    return 100 * (1 - props.renderer.remaining() / (state.deadlineMs - state.startedAtMs));
  };

  return (
    <View class="gap-3">
      <If when={props.renderer.failed()}>
        <Text class="text-sm text-destructive">无法确认番茄钟状态，请重新读取。</Text>
        <Button variant="outline" disabled={props.renderer.busy()} onPress={props.renderer.refresh}>重新读取</Button>
      </If>
      <If when={!task() && !props.renderer.failed()}><Text class="text-muted-foreground">正在读取番茄钟…</Text></If>
      <If when={task() && !props.renderer.failed()}>
        <View class="gap-1">
          <Text class="text-center text-4xl font-semibold text-foreground">{time()}</Text>
          <Text class="text-center text-sm text-muted-foreground">
            {idle() ? "准备专注" : `${running() ? "专注中" : "专注已结束"} · 第 ${task()?.currentRound} / ${task()?.totalRounds} 轮`}
          </Text>
        </View>
        <Progress value={progress()} accessibilityLabel="本轮进度" />
        <If when={idle()}>
          <View class="flex-row gap-2">
            <Each of={[25, 15, 5]} key={n => n}>
              {n => <Button class="flex-1 px-1" variant="outline" selected={props.renderer.minutes() === n()}
                disabled={!editable()} onPress={() => props.renderer.minutes.set(n())}>{`${n()} 分钟`}</Button>}
            </Each>
          </View>
          <Field orientation="horizontal" disabled={!editable()} invalid={!validMinutes()}>
            <FieldLabel class="flex-1"><Text>专注（分钟）</Text></FieldLabel>
            <NumberInput class="w-32" min={1} max={180} value={props.renderer.minutes()} accessibilityLabel="专注时长"
              onChange={({ value }) => props.renderer.minutes.set(value)} />
          </Field>
          <Field orientation="horizontal" disabled={!editable()} invalid={!validRounds()}>
            <FieldLabel class="flex-1"><Text>专注轮数</Text></FieldLabel>
            <NumberInput class="w-32" min={1} max={8} value={props.renderer.rounds()} accessibilityLabel="专注轮数"
              onChange={({ value }) => props.renderer.rounds.set(value)} />
          </Field>
          <If when={!validMinutes() || !validRounds()}>
            <Text class="text-sm text-destructive">请输入整数：时长 1–180 分钟，轮数 1–8。</Text>
          </If>
          <Button disabled={!editable() || !validMinutes() || !validRounds()} onPress={props.renderer.start}>
            <Icon icon={Play} size={16} />开始专注
          </Button>
        </If>
        <If when={running()}>
          <Text class="text-center text-sm text-muted-foreground">关闭面板后继续计时，到时在终端内提醒。</Text>
          <Button variant="outline" disabled={props.renderer.busy()} onPress={props.renderer.stop}>
            <Icon icon={Square} size={16} />停止计时
          </Button>
        </If>
        <If when={task()?.status === "completed"}>
          <View class="flex-row gap-2">
            <Button variant="outline" disabled={props.renderer.busy()} onPress={props.renderer.dismiss}>
              <Icon icon={Check} size={16} />完成
            </Button>
            <Button class="flex-1" disabled={props.renderer.busy()} onPress={props.renderer.start}>
              <Icon icon={Play} size={16} />{task()!.currentRound < task()!.totalRounds ? "开始下一轮" : "再来一组"}
            </Button>
          </View>
        </If>
      </If>
    </View>
  );
}
