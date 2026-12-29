import { cleanup, Clipboard, signal, Text, View, windowSize, type ViewRef } from "nsh";
import { Icon } from "nsh-icon";
import { ChevronDown, ChevronUp, Copy, History, Send, Square, SquareTerminal, TextQuote, Trash2 } from "nsh-icon-lucide";
import { Button, Textarea, type TextareaRef } from "nsh-longbridge";
import { bytes, oversized } from "./protocol";
import { SessionHistory } from "./history-view";
import { Configuration } from "./configuration";
import type { Chat } from "./controller";
import type { Turn } from "./protocol";

function Exchange(props: { turn: Turn }) {
  const result = signal("");
  async function copy() {
    const outcome = await Clipboard.writeText(props.turn.assistant).catch(() => "failed");
    result.set(outcome === "written" ? "已复制" : outcome === "requested" ? "请粘贴确认" : "复制失败");
  }
  return (
    <View class="gap-2 min-w-0">
      <View class="bg-muted rounded-lg px-3 py-2 gap-1">
        <Text class="text-xs text-muted-foreground">你</Text>
        <View selectable><Text class="text-sm text-foreground">{props.turn.user}</Text></View>
      </View>
      <View class="flex-row gap-2 items-center min-h-8">
        <Text class="flex-1 text-sm font-medium text-foreground">
          {props.turn.status === "failed" ? "AI · 未完成" : props.turn.status === "stopped" ? "AI · 已停止" : "AI"}
        </Text>
        <If when={props.turn.assistant && props.turn.status !== "running"}>
          <Button variant="ghost" size="sm" accessibilityLabel="复制回复" onPress={copy}>
            <Icon icon={Copy} size={14} />{result() || "复制回复"}
          </Button>
        </If>
      </View>
      <If when={props.turn.assistant}>
        <View selectable><Text class="text-sm text-foreground">{props.turn.assistant}</Text></View>
      </If>
    </View>
  );
}

function Feedback(props: { chat: Chat }) {
  const chat = props.chat;
  const labels = { chat: "正在回复…", models: "正在获取模型…", test: "正在测试连接…" };
  return (
    <>
      <If when={chat.error()}><Text role="alert" class="text-sm text-destructive">{chat.error()}</Text></If>
      <If when={chat.notice()}><Text class="text-sm text-muted-foreground">{chat.notice()}</Text></If>
      <If when={chat.active()}>{job => (
        <View class="flex-row items-center gap-2">
          <Text class="flex-1 min-w-0 text-sm text-muted-foreground">{labels[job().action]}</Text>
          <Button variant="outline" onPress={chat.stop}><Icon icon={Square} size={16} />停止</Button>
        </View>
      )}</If>
    </>
  );
}

function Conversation(props: { chat: Chat }) {
  const chat = props.chat;
  const composer = signal<ViewRef>();
  const input = signal<TextareaRef>();
  const compact = () => windowSize().width < 440;
  const reading = signal(false);
  const clearing = signal(false);
  let edits = 0;
  let visible = true;
  cleanup(() => { visible = false; });
  const speech = chat.dictation?.(text => {
    if (!visible || !text.trim()) return;
    const next = chat.draft() ? `${chat.draft()}\n${text}` : text;
    chat.error.set("");
    chat.notice.set("听写已加入草稿，检查后再发送。");
    chat.draft.set(next);
    input()?.focus();
    input()?.setSelection(next.length, next.length);
  });
  const pending = () => clearing() || reading() || !!speech?.busy();
  const send = () => { if (!pending()) void chat.start("chat"); };
  async function quote(context: boolean) {
    if (!chat.quoteSelection || pending() || chat.active()) return;
    const previous = chat.draft();
    const at = edits;
    const revision = chat.threads.revision();
    const current = () => visible && at === edits && previous === chat.draft() && revision === chat.threads.revision();
    reading.set(true);
    chat.error.set("");
    chat.notice.set("");
    try {
      const selection = await chat.quoteSelection(context ? "context" : "selection");
      if (!current()) return;
      if (selection === null || (context && (bytes(selection) > 8192 || selection.split("\n").length > 24))) {
        return chat.error.set(context ? "上下文过长，请改用选区。" : "选区超过 16 KiB，请缩小选区。");
      }
      if (!selection.trim()) return chat.notice.set(context ? "当前窗格没有可引用的内容。" : "请先在当前终端选中文字，再回来引用。");
      const next = (previous ? `${previous}\n` : "") + selection.split("\n").map(line => `> ${line}`).join("\n") + "\n";
      if (oversized(next)) return chat.error.set(context ? "引用后消息超过 16 KiB，请缩短草稿或改用选区。" : "引用后消息超过 16 KiB，请缩小选区或缩短草稿。");
      chat.draft.set(next);
      chat.notice.set("已加入草稿，请先检查是否包含敏感信息。");
      if (!context) {
        input()?.focus();
        input()?.setSelection(next.length, next.length);
      }
    } catch {
      if (current()) chat.error.set(context ? "无法读取当前窗格，请重试。" : "无法读取选区，请重新选择。");
    } finally {
      if (visible) reading.set(false);
    }
  }
  return (
    <View class="gap-3 min-w-0">
      <If when={!chat.turns().length}>
        <Text class="text-sm text-muted-foreground">仅发送消息和最近 6 轮完整对话。不会自动读取终端或执行命令。</Text>
      </If>
      <Each of={chat.turns()} key={turn => turn.id}>{turn => <Exchange turn={turn()} />}</Each>
      <View ref={composer} class="gap-2" onLayout={() => {
        if (chat.active()?.action === "chat") composer()?.reveal({ vertical: "nearest", animated: false });
      }}>
        <Feedback chat={chat} />
        <Textarea ref={input} testID="ai-message" accessibilityLabel="消息" class="max-h-32" value={chat.draft()} autoFocus
          placeholder="输入消息" autoCorrect={false} autoCapitalize="none" submitBehavior="submit"
          invalid={chat.tooLong()} onChange={({ value }) => {
            edits++;
            clearing.set(false);
            chat.draft.set(value);
            if (!value) chat.notice.set("");
          }} onSubmit={send} />
        <If when={chat.tooLong()}><Text class="text-sm text-destructive">单条消息不能超过 16 KiB，请缩短后再发送。</Text></If>
        <If when={chat.full()}><Text class="text-sm text-muted-foreground">此会话已达 32 轮，请新建会话。</Text></If>
        {speech ? <speech.Controls disabled={clearing() || reading() || !!chat.active()} /> : null}
        <If when={clearing()} else={
          <View class="flex-row items-center flex-wrap gap-1">
            <If when={chat.quoteSelection}>
              <Button variant="ghost" disabled={pending() || !!chat.active()} onPress={() => void quote(false)}>
                <If when={!compact()}><Icon icon={TextQuote} size={16} /></If>引用选区
              </Button>
              <Button variant="ghost" disabled={pending() || !!chat.active()} onPress={() => void quote(true)}>
                <If when={!compact()}><Icon icon={SquareTerminal} size={16} /></If>引用上下文
              </Button>
            </If>
            <Button variant="ghost" disabled={pending() || (!chat.turns().length && !chat.draft())} onPress={() => clearing.set(true)}>
              <If when={!compact()}><Icon icon={Trash2} size={16} /></If>清空对话
            </Button>
            <Button class="ml-auto" disabled={pending() || !chat.canSend()} onPress={send}><If when={!compact()}><Icon icon={Send} size={16} /></If>发送</Button>
          </View>
        }>
          <Text class="text-sm text-foreground">清空当前会话和草稿？不会删除本机副本。</Text>
          <View class="flex-row justify-end gap-2">
            <Button variant="outline" onPress={() => clearing.set(false)}>取消</Button>
            <Button variant="destructive" onPress={() => { clearing.set(false); chat.clear(); }}>确认清空</Button>
          </View>
        </If>
        <If when={chat.quoteSelection}><Text class="text-xs text-muted-foreground">上下文仅取当前窗格可见区域末尾 24 行，最多 8 KiB。发送前请检查草稿。</Text></If>
        <Text class="text-xs text-muted-foreground">Enter 发送，Shift + Enter 换行</Text>
      </View>
    </View>
  );
}

export function ChatPanel(props: { chat: Chat }) {
  const chat = props.chat;
  return (
    <If when={chat.loaded()} else={<Text class="text-muted-foreground">正在读取配置…</Text>}>
      <View class="flex-none min-w-0 gap-3">
        <View class="flex-row items-center gap-2">
          <View class="flex-1 min-w-0">
            <Text class="text-sm text-foreground font-medium truncate">{chat.expanded() ? "模型配置" : chat.settings().model || "未配置模型"}</Text>
            <If when={!chat.expanded() && chat.address()}>
              <Text class="text-xs text-muted-foreground truncate">{chat.saved() ? `${chat.saved()?.name} · ` : ""}{chat.address()?.origin}</Text>
            </If>
          </View>
          <Button variant="ghost" testID="ai-config" expandable expanded={chat.expanded()} disabled={chat.busy()}
            onPress={() => { chat.historyOpen.set(false); chat.expanded.update(value => !value); }}>
            <Icon icon={chat.expanded() ? ChevronUp : ChevronDown} size={16} />{chat.expanded() ? "收起配置" : "展开配置"}
          </Button>
        </View>
        <If when={chat.expanded()} else={
          <If when={chat.ready()} else={
            <View class="gap-2">
              <Text class="text-sm text-muted-foreground">请展开配置，填写服务地址、密钥和模型。</Text>
              <Feedback chat={chat} />
            </View>
          }>
            <If when={chat.historyOpen()} else={
              <>
                <View class="flex-row items-center gap-2">
                  <Text class="flex-1 min-w-0 text-sm font-medium truncate text-foreground">{chat.threads.name()}</Text>
                  <Button size="sm" variant="ghost" onPress={() => chat.historyOpen.set(true)}><Icon icon={History} size={14} />会话历史</Button>
                </View>
                <Conversation chat={chat} />
              </>
            }>
              <SessionHistory chat={chat} />
              <Feedback chat={chat} />
            </If>
          </If>
        }>
          <Configuration chat={chat} />
          <Feedback chat={chat} />
        </If>
      </View>
    </If>
  );
}
