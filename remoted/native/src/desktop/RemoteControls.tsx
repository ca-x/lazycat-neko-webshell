import { cleanup, Scroll, signal, Text, View } from "nsh";
import { Button, Field, FieldLabel, Input } from "nsh-longbridge";
import type { RemotePhase, RemoteStatus, RemoteTerminalRef } from "neko-terminal-native";

type Actions = Omit<RemoteTerminalRef, "node">;
interface Controls { api: Actions; status: RemoteStatus }

const labels: Record<RemotePhase, string> = {
  missing: "尚未收到设备提示", unpaired: "尚未配对", pairing: "正在配对…",
  verify: "请与主机所有者核对双方指纹", ready: "本机已确认指纹", connecting: "正在连接…",
  replay: "回放中 · 只读", view: "直连 · 只读", available: "直连 · 只读",
  requesting: "正在申请控制…", control: "直连 · 可输入", releasing: "正在释放控制…",
};

function notice(reason: string) {
  if (reason.startsWith("exit:")) return `终端已退出，退出码 ${reason.slice(5)}`;
  const messages: Record<string, string> = {
    code: "配对码应为 43 个字符，请完整粘贴。", pair: "配对失败，请向主机所有者获取新的配对码。",
    route: "无法通过鸣台网络到达设备，请关闭面板后从鸣台重新发起。",
    approval: "连接未获批准或设备已变化，请向主机所有者核实。",
    timeout: "主机未响应，连接已断开。", lost: "连接已中断。", disconnected: "已断开连接。",
    invalid: "收到无效数据，连接已断开。", revoked: "主机已撤销访问。",
  };
  return messages[reason] ?? "";
}

function PairCode(props: { api: Actions }) {
  const code = signal("");
  const valid = () => /^[A-Za-z0-9_-]{43}$/.test(code().trim());
  function pair() {
    if (!valid()) return;
    props.api.pair(code().trim());
    code.set("");
  }
  return (
    <View class="gap-3">
      <Field>
        <FieldLabel><Text class="text-sm text-foreground">配对码</Text></FieldLabel>
        <Input testID="pair-code" accessibilityLabel="配对码" placeholder="粘贴主机提供的 43 位配对码" masked
          autoComplete="off" autoCorrect={false} autoCapitalize="none" value={code()}
          onChange={({ value }) => code.set(value)} onSubmit={pair} />
      </Field>
      <Button disabled={!valid()} onPress={pair}>发起配对</Button>
    </View>
  );
}

export function RemoteSetup(props: Controls) {
  const phase = () => props.status.phase;
  return (
    <Scroll class="min-h-0 shrink" contentClass="gap-3 p-1">
      <If when={props.status.target}><Text class="text-xs text-muted-foreground">{props.status.target}</Text></If>
      <Text class="text-sm font-medium text-foreground">{labels[phase()]}</Text>
      <If when={props.status.notice}>
        <Text class={props.status.notice === "disconnected" ? "text-sm text-muted-foreground" : "text-sm text-destructive"}>
          {notice(props.status.notice)}
        </Text>
      </If>
      <If when={phase() === "missing"}>
        <Text class="text-sm text-muted-foreground">请关闭面板，在鸣台选择远程设备并打开小橘终端，再回到这里配对。</Text>
      </If>
      <If when={phase() === "unpaired"}><PairCode api={props.api} /></If>
      <If when={props.status.host}>
        <Text testID="viewer-key" class="text-sm text-foreground">{`本机指纹\n${props.status.viewer.match(/.{1,16}/g)?.join(" ")}`}</Text>
        <Text testID="host-key" class="text-sm text-foreground">{`主机指纹\n${props.status.host.match(/.{1,16}/g)?.join(" ")}`}</Text>
      </If>
      <If when={phase() === "verify"}>
        <Text class="text-sm text-muted-foreground">请通过其他可信渠道核对全部字符。配对仅保留在本次运行中。</Text>
        <View class="flex-row flex-wrap gap-2 justify-end">
          <Button variant="outline" onPress={() => props.api.forget()}>不匹配</Button>
          <Button onPress={() => props.api.confirm()}>确认双方指纹</Button>
        </View>
      </If>
      <If when={phase() === "ready"}>
        <Text class="text-sm text-muted-foreground">请等主机所有者批准后再连接。连接后默认只读。</Text>
        <View class="flex-row flex-wrap gap-2 justify-end">
          <Button variant="ghost" onPress={() => props.api.forget()}>忘记配对</Button>
          <Button onPress={() => props.api.connect()}>连接终端</Button>
        </View>
      </If>
      <If when={phase() === "pairing" || phase() === "connecting"}>
        <Button variant="outline" onPress={() => props.api.disconnect()}>取消</Button>
      </If>
    </Scroll>
  );
}

export function RemoteBar(props: Controls) {
  return (
    <View class="flex-row items-center flex-wrap gap-1">
      <Text class="flex-1 text-sm text-foreground">{labels[props.status.phase]}</Text>
      <If when={props.status.phase === "available"}>
        <Button variant="outline" onPress={() => props.api.control(true)}>申请控制</Button>
      </If>
      <If when={props.status.phase === "control"}>
        <Button variant="outline" onPress={() => props.api.control(false)}>释放控制</Button>
      </If>
      <Button variant="ghost" onPress={() => props.api.disconnect()}>断开</Button>
    </View>
  );
}

// A new grant gets a fresh input and draft, never a previous lease's text.
export function RemoteInput(props: { api: Actions }) {
  const draft = signal("");
  const error = signal(false);
  let pending = false;
  let closed = false;
  cleanup(() => { closed = true; });
  async function send() {
    if (pending || closed) return;
    pending = true;
    const line = draft();
    try {
      const accepted = await props.api.sendLine(line);
      if (closed) return;
      error.set(!accepted);
      if (accepted && draft() === line) draft.set("");
    } catch {
      if (!closed) error.set(true);
    } finally {
      pending = false;
    }
  }
  return (
    <View class="gap-1">
      <If when={error()}><Text class="text-xs text-destructive">未发送。请确认仍有控制权，并输入不超过 4095 字节的单行文本。</Text></If>
      <View class="flex-row gap-2 items-center">
        <Input testID="remote-input" class="flex-1 min-w-0" accessibilityLabel="远程终端输入" placeholder="按 Enter 发送一行"
          autoComplete="off" autoCorrect={false} autoCapitalize="none" submitBehavior="submit" value={draft()}
          onChange={({ value }) => draft.set(value)} onSubmit={() => void send()} />
        <Button onPress={() => void send()}>发送</Button>
      </View>
    </View>
  );
}
