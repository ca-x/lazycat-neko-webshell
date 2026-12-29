import { cleanup, computed, effect, Scroll, untracked, signal, Text, View, windowSize, type KeyEvent, type Signal, type ViewRef } from "nsh";
import { Button, Input, Tooltip, type InputRef } from "nsh-longbridge";
import { Icon } from "nsh-icon";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Delete, Keyboard, Paperclip } from "nsh-icon-lucide";
import { FileDialog } from "../../../../src/plugins/file_transfer/desktop/dialog";
import type { RemoteTerminalRef } from "neko-terminal-native";

const keyLabels = ["Ctrl+C", "Tab", "Escape", "Enter"];
const keyIcons = [
  { key: "ArrowLeft", label: "向左", icon: ArrowLeft },
  { key: "ArrowUp", label: "向上", icon: ArrowUp },
  { key: "ArrowDown", label: "向下", icon: ArrowDown },
  { key: "ArrowRight", label: "向右", icon: ArrowRight },
  { key: "Backspace", label: "退格", icon: Delete },
];
const namedKeys = new Set([
  ...keyLabels, ...keyIcons.map(item => item.key), "Home", "End", "Insert", "Delete", "PageUp", "PageDown",
  ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
]);

export function appendPath(draft: Signal<string>, quoted: string) {
  draft.update(text => text + (text && !/\s$/.test(text) ? " " : "") + quoted);
}

// Mounted for one control grant only. The draft is a native editor (including
// IME and paste); hardware capture lives on a separate, explicitly armed stop.
export function RemoteInput(props: {
  api: Pick<RemoteTerminalRef, "sendText" | "sendLine" | "sendKey" | "file">;
  filesEnabled?: boolean;
  filesReady?: boolean;
  target?: string;
  dropped?: number;
  managed?: { draft: Signal<string>; width: number; active: boolean; focus: number };
}) {
  // Keep a usable slice of the screen even in the minimum-height window.
  const short = () => !!props.managed || windowSize().height < 320;
  const narrow = () => windowSize().width < 760 && !short();
  const buttonClass = () => narrow() ? "min-h-12 min-w-12 text-base" : "";
  const draft = props.managed?.draft ?? signal("");
  const files = signal(false);
  const filesHint = signal(false);
  const editor = signal<InputRef>();
  const keyboard = signal<ViewRef>();
  const live = signal(false);
  const error = signal("");
  let closed = false;
  let submitting = false;
  cleanup(() => { closed = true; });

  let lastDrop = props.dropped;
  effect(() => {
    if (props.dropped === lastDrop) return;
    lastDrop = props.dropped;
    if (props.filesEnabled && props.filesReady) files.set(true);
  });
  // Managed sessions are local and follow explicit pane focus. Direct
  // sessions never arm hardware input until the user presses the button.
  if (props.managed) {
    const focus = computed(() => props.managed?.active ? props.managed.focus : undefined);
    effect(() => {
      if (focus() === undefined) { live.set(false); return; }
      if (untracked(draft)) { live.set(false); editor()?.focus(); }
      else { live.set(true); keyboard()?.focus(); }
    });
  }

  // Dispatch immediately, including auto-repeat. Only the Rust inbox queues
  // input; a Promise resolving after release can never schedule another send.
  async function send(kind: "key" | "text" | "line", value: string, fromEditor = false) {
    if (closed || files() || props.managed?.active === false || (fromEditor && submitting)) return;
    if (fromEditor) submitting = true;
    let accepted = false;
    try {
      if (kind === "key") accepted = await props.api.sendKey(value);
      else if (kind === "text") accepted = await props.api.sendText(value);
      else accepted = await props.api.sendLine(value);
    } catch {
      // A retiring native ref can reject an outstanding request.
    } finally {
      if (fromEditor) submitting = false;
    }
    if (closed) return;
    if (!accepted) {
      live.set(false);
      error.set(fromEditor
        ? `未发送。请确认控制权，单行文本最多 ${kind === "line" ? 4095 : 4096} 字节，不能含控制字符。`
        : "按键未发送。请确认控制权，稍后重试。");
    } else if (fromEditor) {
      error.set("");
      if (draft() === value) draft.set("");
    }
  }

  function toggle() {
    live.set(!live());
    if (live()) {
      error.set("");
      keyboard()?.focus();
    }
  }

  function keyDown(event: KeyEvent) {
    if (!live() || !event.defaultPrevented || event.isComposing) return;
    const { key, modifiers: mod } = event;
    if (mod.platform || mod.alt) return;
    if (mod.control) {
      if (!mod.shift && /^[a-z]$/i.test(key)) void send("key", `Ctrl+${key.toUpperCase()}`);
    } else if (key === "Tab" && mod.shift) {
      live.set(false);
      editor()?.focus();
    } else if ([...key].length === 1) {
      void send("text", key);
    } else if (!mod.shift && namedKeys.has(key)) {
      void send("key", key);
    }
  }

  return (
    <View class="gap-1">
      <If when={error()}><Text class="text-xs text-destructive" accessibilityLiveRegion="polite">{error()}</Text></If>
      <If when={props.filesEnabled && !props.filesReady && filesHint()}>
        <Text class="text-xs text-muted-foreground" accessibilityLiveRegion="polite">控制权不包含文件上传。请在共享端单独允许上传，并确认版本和登录用户支持此功能。</Text>
      </If>
      <If when={!props.managed}>
      <Scroll horizontal={short()} class={short() ? "flex-none h-9" : "flex-none"}
        contentClass={short() ? "flex-row items-center gap-1" : "flex-row items-center flex-wrap gap-1"}>
        <View captureKeys={live() ? "all" : "none"} onKeyDown={keyDown}>
          <Button ref={keyboard} testID="remote-live" variant="outline" size="sm" class={buttonClass()} selected={live()}
            accessibilityHint="直接发送按键。按 Shift+Tab 返回文本编辑。"
            onPress={toggle} onBlur={() => live.set(false)}>
            <Icon icon={Keyboard} />
            {live() ? "实时输入 · Shift+Tab 退出" : "实时输入"}
          </Button>
        </View>
        <If when={props.filesEnabled}>
          <Button variant="outline" size="sm" iconOnly class={buttonClass()}
            accessibilityLabel={props.filesReady ? "上传文件" : "查看上传条件"}
            tooltip={<Tooltip>{props.filesReady ? "上传文件" : "共享端未开放上传"}</Tooltip>}
            onPress={() => {
              live.set(false);
              if (props.filesReady) files.set(true);
              else filesHint.update(shown => !shown);
            }}>
            <Icon icon={Paperclip} />
          </Button>
        </If>
        <Each of={keyLabels}>
          {key => <Button variant="outline" size="sm" class={buttonClass()} onPress={() => void send("key", key())}>
            {key() === "Escape" ? "Esc" : key()}
          </Button>}
        </Each>
        <Each of={keyIcons}>
          {item => <Button variant="outline" size="sm" class={buttonClass()} iconOnly accessibilityLabel={item().label}
            tooltip={<Tooltip>{item().label}</Tooltip>} onPress={() => void send("key", item().key)}>
            <Icon icon={item().icon} />
          </Button>}
        </Each>
      </Scroll>
      </If>
      <View class="flex-row gap-1 items-center">
        <If when={props.managed}>
          <View captureKeys={live() ? "all" : "none"} onKeyDown={keyDown}>
            <Button ref={keyboard} variant="outline" size="sm" iconOnly selected={live()} accessibilityLabel="实时输入"
              tooltip={<Tooltip>实时输入 · Shift+Tab 编辑文本</Tooltip>} onPress={toggle} onBlur={() => live.set(false)}>
              <Icon icon={Keyboard} />
            </Button>
          </View>
        </If>
        <Input ref={editor} testID="remote-input"
          class={narrow() ? "flex-1 min-w-0 min-h-12 text-base" : "flex-1 min-w-0"}
          accessibilityLabel={props.managed ? "终端输入" : "远程终端输入"} placeholder="Enter 发整行"
          autoComplete="off" autoCorrect={false} autoCapitalize="none" submitBehavior="submit" value={draft()}
          onChange={({ value }) => draft.set(value)} onSubmit={() => void send("line", draft(), true)} />
        <Button variant="outline" size="sm" class={buttonClass()} disabled={!draft()}
          accessibilityHint="不附加回车" tooltip={<Tooltip>只发送文本，不附加回车</Tooltip>}
          onPress={() => void send("text", draft(), true)}>{props.managed && props.managed.width < 360 ? "发送" : "发送文本"}</Button>
        <If when={!props.managed || props.managed.width >= 360}>
        <Button size="sm" class={buttonClass()} tooltip={<Tooltip>发送文本并回车</Tooltip>}
          onPress={() => void send("line", draft(), true)}>发整行</Button>
        </If>
      </View>
      <If when={props.filesEnabled && props.filesReady && files()}>
        <FileDialog port={{ kind: "direct", label: props.target || "鸣台直连", file: (action, arg) => props.api.file(action, arg),
          append: quoted => appendPath(draft, quoted), onInserted: () => { files.set(false); editor()?.focus(); } }}
          onClose={() => files.set(false)} />
      </If>
    </View>
  );
}
