import { computed, linkedSignal, openUrl, Scroll, signal, Text, View, windowSize } from "nsh";
import { Icon } from "nsh-icon";
import { ExternalLink, Plus, Save, Trash } from "nsh-icon-lucide";
import {
  Accordion, AccordionItem, AccordionPanel, AccordionTrigger, AlertDialog, AlertDialogAction, AlertDialogCancel,
  AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle,
  Button, Field, FieldDescription, FieldError, FieldLabel, Input, Textarea, type TextareaRef,
} from "nsh-longbridge";
import { parseThemeSource } from "../theme-source";
import { settings } from "./catalog";
import type { SectionProps } from "./Field";
import { Preview } from "./Preview";

const gallery = "https://ghostty-style.vercel.app";

export function ThemeEditor(props: SectionProps) {
  const themes = props.prefs.themes;
  const expanded = linkedSignal(() => props.target === "customTheme");
  // A committed selection replaces a draft. A rejected write, a collapse or a
  // light/dark change must not replace it or send the preview to a terminal.
  const draft = linkedSignal(() => ({
    id: themes.custom()?.id, label: themes.custom()?.label ?? "", source: themes.selected()?.ghostty_source ?? "",
  }));
  const parsed = computed(() => expanded() ? parseThemeSource(draft().source, themes.catalog()!.base) : undefined);
  const preview = () => draft().source !== themes.selected()?.ghostty_source ? parsed()?.colors : undefined;
  const nameError = computed(() => themes.nameError(draft().label, draft().id));
  const disabled = () => themes.busy() || !!themes.warning();
  const input = signal<TextareaRef>();
  const linkFailed = signal(false);
  async function showGallery() {
    const result = await openUrl(gallery).catch(() => ({ opened: false }));
    linkFailed.set(!result.opened);
  }

  return (
    <>
      <Accordion value={expanded() ? ["editor"] : []} onChange={({ value }) => expanded.set(value.includes("editor"))}>
        <AccordionItem value="editor">
          <AccordionTrigger testID="theme-editor" class="min-h-12">{settings.customTheme.title}</AccordionTrigger>
          <AccordionPanel class="gap-3 pb-1">
            <Field disabled={disabled()} invalid={!!draft().label && !!nameError()}>
              <FieldLabel><Text>主题名称</Text></FieldLabel>
              <Input testID="theme-name" value={draft().label} placeholder="为自定义主题命名" accessibilityLabel="主题名称"
                autoCorrect={false} autoComplete="off" autoCapitalize="none" returnKeyType="next" onSubmit={() => input()?.focus()}
                onChange={({ value }) => draft.update(d => ({ ...d, label: value }))} />
              <If when={draft().label && nameError()}><FieldError>{nameError()}</FieldError></If>
            </Field>
            <Field disabled={disabled()} invalid={!!draft().source && !!parsed()?.error}>
              <FieldLabel><Text>Ghostty 主题</Text></FieldLabel>
              <Textarea testID="theme-source" class="h-32 font-mono" ref={input} value={draft().source}
                autoCapitalize="none" autoCorrect={false} accessibilityLabel="Ghostty 主题源码" placeholder="粘贴 Ghostty 主题源码"
                onChange={({ value }) => draft.update(d => ({ ...d, source: value }))} />
              <If when={draft().source && parsed()?.error} else={
                <FieldDescription>只导入颜色，忽略其他指令。保存后应用到终端。</FieldDescription>
              }><FieldError>{parsed()?.error}</FieldError></If>
            </Field>
            <View class="flex-row flex-wrap items-center gap-2">
              <Button testID="theme-save" disabled={disabled() || !!nameError() || !parsed()?.colors}
                onPress={() => themes.save(draft().label, draft().source, draft().id)}>
                <Icon icon={Save} /><Text>保存自定义主题</Text>
              </Button>
              <Button testID="theme-new" variant="outline" disabled={disabled()}
                onPress={() => draft.set({ id: undefined, label: "", source: "" })}>
                <Icon icon={Plus} /><Text>新建</Text>
              </Button>
              <If when={draft().id}>
                {id => <DeleteTheme label={themes.custom()?.label ?? ""} disabled={disabled()} onDelete={() => themes.remove(id())} />}
              </If>
              <Button variant="link" role="link" accessibilityLabel="在浏览器中打开 Ghostty 主题库" onPress={() => void showGallery()}>
                <Icon icon={ExternalLink} /><Text>Ghostty 主题库</Text>
              </Button>
            </View>
            <If when={linkFailed()}>
              <Text role="alert" class="text-sm text-destructive">{`无法打开浏览器，请手动访问 ${gallery}`}</Text>
            </If>
          </AccordionPanel>
        </AccordionItem>
      </Accordion>
      <If when={themes.failure()}><Text class="mt-2 text-sm text-destructive" role="alert">{themes.failure()}</Text></If>
      <If when={expanded()}>
        <Text class="mt-3 text-sm text-muted-foreground">{preview() ? "草稿预览" : "当前配色"}</Text>
      </If>
      <Preview prefs={props.prefs} colors={preview()} details />
    </>
  );
}

function DeleteTheme(props: { label: string; disabled: boolean; onDelete: () => void }) {
  return (
    <AlertDialog trigger={
      <Button variant="ghost" testID="theme-remove" accessibilityLabel="删除自定义主题" disabled={props.disabled}>
        <Icon icon={Trash} class="text-destructive" /><Text class="text-destructive">删除</Text>
      </Button>
    }>
      <AlertDialogContent size="sm" class="p-4 gap-3" overlayClass="bg-overlay/40"
        style={{ width: Math.min(360, windowSize().width - 24), maxHeight: windowSize().height - 16 }}>
        <Scroll class="min-h-0 shrink">
          <AlertDialogHeader>
            <AlertDialogTitle>删除自定义主题？</AlertDialogTitle>
            <AlertDialogDescription>{`将删除「${props.label}」并切换到默认主题。此操作无法撤销。`}</AlertDialogDescription>
          </AlertDialogHeader>
        </Scroll>
        <AlertDialogFooter>
          <AlertDialogCancel>取消</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onPress={props.onDelete}>确认删除</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
