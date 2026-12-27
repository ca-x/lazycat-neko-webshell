import { Scroll, Text, View, windowSize } from "nsh";
import { Button, Dialog, DialogContent, DialogHeader, DialogTitle } from "nsh-longbridge";
import type { Protocol } from "./protocol";

const labels: Record<string, string> = {
  registered: "本程序已设为默认应用",
  missing: "未注册",
  other: "当前由其他应用打开，注册将替换默认应用",
  repair: "程序已移动或默认应用已改变，修复将重新设为默认",
  external: "已由系统或其他方式关联",
  foreign: "同名桌面文件不属于小橘，未改动",
  error: "关联不可用",
  appimage: "AppImage 暂不能验证运行身份，请使用解压版",
};

export function ProtocolPrompt(props: { model: Protocol; onDismiss: () => void }) {
  const model = props.model;
  function cancel() {
    if (!model.busy()) { model.dismiss(); props.onDismiss(); }
  }
  return (
    <Dialog open={model.prompt()} accessibilityLabel="注册小橘终端协议" onOpenChange={({ open }) => { if (!open) cancel(); }}>
      <DialogContent style={{ width: Math.min(392, windowSize().width - 24), maxHeight: windowSize().height - 16 }}
        overlayClass="bg-overlay/40">
        <DialogHeader><DialogTitle>允许鸣台唤起小橘终端？</DialogTitle></DialogHeader>
        <Scroll class="min-h-0 shrink" contentClass="gap-3 p-1">
          <Text class="text-sm text-muted-foreground">仅为当前用户设置 neoko-terminal:// 默认应用。不会授予终端权限，稍后可在设置中更改。</Text>
          <If when={model.association().state !== "missing"}>
            <Text class="text-sm text-foreground">{labels[model.association().state]}</Text>
          </If>
          <View class="flex-row gap-2 justify-end flex-wrap">
            <Button variant="outline" disabled={model.busy()} onPress={cancel}>暂不注册</Button>
            <Button disabled={model.busy()} onPress={() => { void model.update("register").then(props.onDismiss); }}>设为默认</Button>
          </View>
        </Scroll>
      </DialogContent>
    </Dialog>
  );
}

export function ProtocolSettings(props: { model: Protocol }) {
  const { ming, sender, busy, association, update, error } = props.model;
  const state = () => association().state;
  return (
    <View class="gap-2 border-t border-border pt-3">
      <Text class="text-sm font-medium text-foreground">鸣台联动</Text>
      <Text class="text-sm text-muted-foreground">{`neoko-terminal:// · ${labels[state()] ?? "检查中"}`}</Text>
      <View class="flex-row flex-wrap gap-2">
        <Button variant="outline" disabled={busy()} onPress={() => void update("check")}>检查关联</Button>
        <If when={state() === "missing" || state() === "other"}>
          <Button disabled={busy()} onPress={() => void update("register")}>注册为默认应用</Button>
        </If>
        <If when={association().owned}>
          <Button variant="outline" disabled={busy()} onPress={() => void update("repair")}>修复关联</Button>
          <Button variant="ghost" disabled={busy()} onPress={() => void update("unregister")}>取消注册</Button>
        </If>
      </View>
      <Text class="text-sm text-muted-foreground">关联不代表信任。请在鸣台插件中核对小橘，并在这里核对鸣台。</Text>
      <If when={ming()}>
        <Text class="text-sm text-foreground">{!ming()?.path ? "未找到可核对的 ming:// 应用" : ming()?.trusted ? "鸣台身份已确认" : "仅在来源和指纹均可信时确认"}</Text>
        <If when={ming()?.path}>
          <Text class="text-xs text-muted-foreground" testID="ming-path">{ming()?.path}</Text>
          <Text class="text-xs text-muted-foreground" testID="ming-sha">{`程序 SHA-256\n${ming()?.sha256.match(/.{1,16}/g)?.join(" ")}`}</Text>
        </If>
      </If>
      <View class="flex-row flex-wrap gap-2">
        <Button variant="outline" disabled={busy()} onPress={() => void sender("inspect")}>检查鸣台身份</Button>
        <If when={ming()?.identity && !ming()?.trusted}>
          <Button disabled={busy()} onPress={() => void sender("confirm")}>信任此版本</Button>
        </If>
        <If when={ming()?.pinned}>
          <Button variant="ghost" disabled={busy()} onPress={() => void sender("forget")}>撤销信任</Button>
        </If>
      </View>
      <If when={error()}><Text class="text-sm text-destructive">{error()}</Text></If>
    </View>
  );
}
