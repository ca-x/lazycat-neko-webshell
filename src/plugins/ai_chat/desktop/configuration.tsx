import { fontScale, linkedSignal, signal, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { RefreshCw } from "nsh-icon-lucide";
import { Button, Field, FieldDescription, FieldError, FieldLabel, Input, Select, type InputRef } from "nsh-longbridge";
import type { Chat } from "./controller";
import { providers, validKey, validModel } from "./protocol";

export function Configuration(props: { chat: Chat }) {
  const chat = props.chat;
  const narrow = () => windowSize().width < 540 * fontScale();
  const apiInput = signal<InputRef>();
  const modelInput = signal<InputRef>();
  const invalid = () => !!chat.settings().baseUrl && !chat.address();
  const invalidModel = () => !!chat.settings().model && !validModel(chat.settings().model);
  const canRemember = () => !!chat.address() && validModel(chat.settings().model) && !chat.busy() && !chat.unreadable() && !chat.active();
  const confirm = linkedSignal<"save" | "remove" | undefined>(() => { chat.settings(); chat.apiKey(); return undefined; });
  const name = signal("");
  const placeholder = () => chat.settings().provider === "anthropic" ? "https://api.anthropic.com/v1" : "https://api.openai.com/v1";

  return (
    <View class="gap-3 min-w-0">
      <If when={chat.unreadable()}><Text role="alert" class="text-sm text-destructive">无法读取已保存的配置。仍可临时使用，不会覆盖本机数据。</Text></If>
      <If when={chat.profiles().length}>
        <View class="flex-row gap-2 items-center">
          <Select class="flex-1 min-w-0" triggerClass="w-full" triggerTestID="ai-profiles" accessibilityLabel="切换模型配置"
            placeholder="临时配置" disabled={chat.busy()} value={chat.saved()?.name ?? null}
            items={chat.profiles().map(item => ({ title: item.name, value: item.name }))}
            onChange={({ value }) => { if (value) chat.chooseProfile(value); }} />
          <Button variant="outline" disabled={chat.busy()} onPress={() => chat.chooseProfile("")}>新建配置</Button>
        </View>
      </If>
      <View class={narrow() ? "gap-3" : "flex-row gap-3"}>
        <Field class={narrow() ? "" : "w-48 shrink-0"}>
          <FieldLabel><Text>服务类型</Text></FieldLabel>
          <Select class="w-full" triggerClass="w-full" triggerTestID="ai-provider" accessibilityLabel="服务类型"
            items={providers} value={chat.settings().provider} disabled={chat.busy()} onChange={({ value }) => chat.changeProvider(value)} />
        </Field>
        <Field class={narrow() ? "" : "flex-1 min-w-0"} invalid={invalid()}>
          <FieldLabel><Text>服务地址</Text></FieldLabel>
          <Input testID="ai-url" accessibilityLabel="服务地址" placeholder={placeholder()} value={chat.settings().baseUrl} disabled={chat.busy()}
            autoComplete="off" autoCorrect={false} autoCapitalize="none" returnKeyType="next"
            onChange={({ value }) => chat.changeAddress(value)} onSubmit={() => apiInput()?.focus()} />
          <If when={invalid()}>
            <FieldError>请用 HTTPS 或本机 HTTP 地址，不含账号、密码、查询参数或片段。</FieldError>
          </If>
        </Field>
      </View>
      <Field invalid={!validKey(chat.apiKey())}>
        <FieldLabel><Text>API 密钥</Text></FieldLabel>
        <Input testID="ai-key" ref={apiInput} accessibilityLabel="API 密钥" masked autoComplete="off" disabled={chat.busy()}
          autoCorrect={false} autoCapitalize="none" value={chat.apiKey()} returnKeyType="next"
          placeholder={chat.address()?.local ? "本机服务可留空" : "远程服务必填"}
          onChange={({ value }) => chat.changeKey(value)} onSubmit={() => modelInput()?.focus()} />
        <If when={!validKey(chat.apiKey())}>
          <FieldError>密钥仅支持可见 ASCII 字符，最多 4096 个字符。</FieldError>
        </If>
        <FieldDescription>密钥仅在本窗口使用。切换配置或地址会清除密钥和草稿，停止当前请求。</FieldDescription>
      </Field>
      <Field invalid={invalidModel()}>
        <FieldLabel><Text>模型</Text></FieldLabel>
        <View class="flex-row gap-2 items-center">
          <Input class="flex-1 min-w-0" testID="ai-model" ref={modelInput} accessibilityLabel="模型" placeholder="输入模型名"
            autoComplete="off" autoCorrect={false} autoCapitalize="none" value={chat.settings().model}
            disabled={!!chat.active() || chat.busy()} onChange={({ value }) => chat.changeModel(value)} />
          <Button variant="outline" disabled={!chat.connected() || !!chat.active() || chat.busy()} onPress={() => void chat.start("models")}>
            <Icon icon={RefreshCw} size={16} />获取模型
          </Button>
        </View>
        <If when={invalidModel()}><FieldError>模型名不能为空或含控制字符，最多 256 字节。</FieldError></If>
        <If when={chat.models().length > 0}>
          <Select class="w-full" triggerClass="w-full" triggerTestID="ai-models" searchTestID="ai-query"
            searchable searchPlaceholder="搜索模型" accessibilityLabel="选择模型" disabled={!!chat.active() || chat.busy()}
            items={chat.models().map(value => ({ value, title: value }))} value={chat.models().includes(chat.settings().model) ? chat.settings().model : null}
            placeholder={`从 ${chat.models().length} 个模型中选择`} empty={<Text>没有匹配的模型</Text>}
            onChange={({ value }) => { if (value) chat.changeModel(value); }} />
        </If>
      </Field>
      <If when={confirm()} else={
        <View class="flex-row flex-wrap items-center gap-2">
          <Button variant="outline" disabled={!chat.ready() || !!chat.active() || chat.busy()} onPress={() => void chat.start("test")}>测试连接</Button>
          <If when={chat.saved()} else={
            <Button variant="ghost" disabled={!canRemember()} onPress={() => { name.set(""); confirm.set("save"); }}>记住配置</Button>
          }>
            <Button variant="ghost" disabled={chat.busy() || !!chat.active()} onPress={() => confirm.set("remove")}>忘记配置</Button>
          </If>
          <Button class={narrow() ? "w-full" : "ml-auto"} disabled={!chat.ready() || !!chat.active() || chat.busy()}
            onPress={() => chat.expanded.set(false)}>{chat.turns().length ? "返回对话" : "开始对话"}</Button>
        </View>
      }>
        <View class="gap-2">
          <If when={confirm() === "save"} else={
            <Text class="text-sm text-foreground">移除「{chat.saved()?.name}」及其本机历史副本、窗口会话和草稿？</Text>
          }>
            <Field>
              <FieldLabel><Text>配置名称</Text></FieldLabel>
              <Input testID="ai-profile-name" value={name()} accessibilityLabel="配置名称" placeholder={chat.settings().model}
                autoComplete="off" autoCorrect={false} onChange={({ value }) => name.set(value)} />
              <FieldDescription>在本机保存名称、服务类型、地址和模型。留空用模型名，不保存密钥或对话。</FieldDescription>
            </Field>
          </If>
          <View class="flex-row gap-2 justify-end">
            <Button variant="outline" onPress={() => confirm.set(undefined)}>取消</Button>
            <Button disabled={!canRemember()} variant={confirm() === "save" ? "default" : "destructive"} onPress={() => {
              const keep = confirm() === "save";
              confirm.set(undefined);
              void chat.remember(keep, name());
            }}>{confirm() === "save" ? "确认记住" : "确认移除"}</Button>
          </View>
        </View>
      </If>
    </View>
  );
}
