import { computed, Scroll, signal, Text, View } from "nsh";
import { Button, Field, FieldDescription, FieldError, FieldLabel, Input, type InputRef } from "nsh-longbridge";
import { parsePort, validName, validTarget, type SshProfile } from "./profiles";

interface EditorProps {
  initial?: SshProfile;
  profiles: SshProfile[];
  busy: boolean;
  onCancel: () => void;
  onSave: (profile: SshProfile) => void;
}

/** Mounted for one draft. Neither editing nor submitting can start a session. */
export function ProfileEditor(props: EditorProps) {
  const name = signal(props.initial?.name ?? "");
  const target = signal(props.initial?.target ?? "");
  const port = signal(props.initial?.port ? String(props.initial.port) : "");
  const targetInput = signal<InputRef>();
  const portInput = signal<InputRef>();

  const nameError = computed(() => {
    if (!validName(name())) return "请输入 1 到 120 个可见字符。";
    if (props.profiles.some(p => p !== props.initial && p.name === name().trim())) return "此显示名已使用。";
    return "";
  });
  const targetValid = computed(() => validTarget(target()));
  const portNumber = computed(() => parsePort(port()));
  const disabled = () => props.busy || !!nameError() || !targetValid() || portNumber() === undefined;

  function save() {
    const number = portNumber();
    if (disabled() || number === undefined) return;
    props.onSave({ name: name().trim(), target: target(), port: number });
  }

  return (
    <View class="min-h-0 shrink gap-3">
      <Scroll testID="ssh-form" class="min-h-0 shrink" contentClass="gap-3 p-1">
        <Field invalid={!!name() && !!nameError()} disabled={props.busy}>
          <FieldLabel><Text class="text-sm font-medium text-foreground">显示名</Text></FieldLabel>
          <Input testID="ssh-name" accessibilityLabel="显示名" placeholder="开发机" autoFocus
            autoComplete="off" autoCorrect={false} autoCapitalize="none" value={name()}
            onChange={({ value }) => name.set(value)} returnKeyType="next" onSubmit={() => targetInput()?.focus()} />
          <If when={name() && nameError()}><FieldError>{nameError()}</FieldError></If>
        </Field>
        <Field invalid={!!target() && !targetValid()} disabled={props.busy}>
          <FieldLabel><Text class="text-sm font-medium text-foreground">目标</Text></FieldLabel>
          <Input testID="ssh-target" ref={targetInput} accessibilityLabel="目标" placeholder="dev 或 user@host"
            autoComplete="off" autoCorrect={false} autoCapitalize="none" value={target()}
            onChange={({ value }) => target.set(value)} returnKeyType="next" onSubmit={() => portInput()?.focus()} />
          <If when={!!target() && !targetValid()} else={
            <FieldDescription>支持别名、主机名或 IP 地址，可加 user@ 前缀。</FieldDescription>
          }>
            <FieldError>请输入单个目标，不含网址、空格、命令或选项。</FieldError>
          </If>
        </Field>
        <Field invalid={portNumber() === undefined} disabled={props.busy}>
          <FieldLabel><Text class="text-sm font-medium text-foreground">端口（可选）</Text></FieldLabel>
          <Input testID="ssh-port" ref={portInput} accessibilityLabel="端口（可选）" placeholder="使用 OpenSSH 配置"
            autoComplete="off" autoCorrect={false} keyboardType="number-pad" value={port()}
            onChange={({ value }) => port.set(value)} returnKeyType="done" onSubmit={save} />
          <If when={portNumber() === undefined}><FieldError>请输入 1 到 65535 的整数，或留空。</FieldError></If>
        </Field>
      </Scroll>
      <View class="flex-row gap-2 justify-end">
        <Button variant="outline" disabled={props.busy} onPress={props.onCancel}>取消</Button>
        <Button disabled={disabled()} onPress={save}>保存</Button>
      </View>
    </View>
  );
}
