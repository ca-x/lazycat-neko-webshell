import { computed, linkedSignal, resource, signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Download, FolderOpen, Trash2 } from "nsh-icon-lucide";
import { Button, Field, FieldDescription, FieldLabel, Select } from "nsh-longbridge";
import type { PluginHost } from "../../../../remoted/native/src/plugins/host";
import { language } from "./languages";
import { operation } from "./operation";

type Pack = { id: string; compressedBytes: number; bytes: number; languages: string[] };
type Catalog = { models: Pack[]; active: { modelId: string; language: string } | null };
const size = (bytes: number) => `${(bytes / 1048576).toFixed(1)} MiB`;
const phases: Record<string, string> = {
  downloading: "正在下载官方语言包…", installing: "正在校验并试加载模型…", removing: "正在移除语言包…",
  picking: "请选择 .tzf.gz 或 .tzf 文件。", starting: "正在准备…",
};

export function ModelPanel(props: { host: () => PluginHost | undefined }) {
  const status = resource(props.host, async owner => JSON.parse(await owner.invoke("status")) as Catalog);
  const task = operation(props.host, () => status.refetch());
  const models = computed(() => status()?.models ?? []);
  const items = computed(() => models().map(pack => ({ value: pack.id, title: `${pack.languages.map(language).join("、")} · ${pack.id}` })));
  const active = () => status()?.active;
  const installed = computed(() => models().find(pack => pack.id === active()?.modelId));
  const chosen = linkedSignal(() => installed()?.id ?? models()[0]?.id);
  const target = computed(() => models().find(pack => pack.id === chosen()));
  const removing = signal(false);
  const busy = () => !!task.phase() || status.state() !== "ready";
  const replace = () => !!installed() && installed()?.id !== chosen();
  return (
    <View class="flex-none min-w-0 gap-3">
      <Text class="text-sm font-medium text-foreground">TinyASR · {active() ? `当前使用${language(active()!.language)}` : "尚未安装语言包"}</Text>
      <Text class="text-sm text-muted-foreground">在 AI 对话中点击「听写」才会使用麦克风。录音不上传、不保存，无需 API 密钥。</Text>
      <If when={status.state() === "errored"}>
        <Text role="alert" class="text-sm text-destructive">无法读取本机语言包。</Text>
        <Button variant="outline" onPress={() => status.refetch()}>重试</Button>
      </If>
      <If when={status()}>
        <If when={installed()}>{pack => (
          <View class="gap-2">
            <If when={pack().languages.length > 1}>
              <Field>
                <FieldLabel><Text>听写语言</Text></FieldLabel>
                <Select class="w-full" triggerClass="w-full" accessibilityLabel="听写语言" triggerTestID="voice-language"
                  items={pack().languages.map(value => ({ value, title: language(value) }))} value={active()?.language} disabled={busy() || removing()}
                  onChange={({ value }) => { if (value && value !== active()?.language) task.start("language", { modelId: pack().id, language: value }); }} />
              </Field>
            </If>
            <View class="flex-row items-center flex-wrap gap-1">
              <Text class="text-sm text-muted-foreground">{removing() ? "移除后需重新安装才能听写。" : `${pack().id}.tzf · ${size(pack().bytes)}`}</Text>
              <If when={removing()} else={
                <Button class="ml-auto" size="sm" variant="ghost" disabled={busy()} onPress={() => removing.set(true)}><Icon icon={Trash2} size={14} />移除</Button>
              }>
                <Button variant="outline" onPress={() => removing.set(false)}>取消</Button>
                <Button variant="destructive" onPress={() => { removing.set(false); task.start("remove"); }}>确认移除</Button>
              </If>
            </View>
          </View>
        )}</If>
        <Field>
          <FieldLabel><Text>{installed() ? "更换语言包" : "选择语言包"}</Text></FieldLabel>
          <Select class="w-full" triggerClass="w-full" accessibilityLabel="选择语言包" triggerTestID="voice-pack" searchTestID="voice-search"
            items={items()} value={chosen()} disabled={busy() || removing()} searchable searchPlaceholder="搜索语言或代码" empty={<Text>没有匹配的语言包</Text>}
            onChange={({ value }) => { if (value) chosen.set(value); }} />
          <FieldDescription>只保留一个官方语言包。下载或导入 .tzf.gz / .tzf 文件通过校验后才会替换。</FieldDescription>
        </Field>
        <View class="flex-row flex-wrap gap-2 items-center">
          <Button disabled={busy() || removing() || !target()} onPress={() => task.start("download", { modelId: chosen() })}>
            <Icon icon={Download} size={16} />{`${installed() && !replace() ? "重新下载" : "下载"} ${size(target()?.compressedBytes ?? 0)}`}
          </Button>
          <Button variant="outline" disabled={busy() || removing()} onPress={() => task.start("import")}><Icon icon={FolderOpen} size={16} />从本机导入</Button>
        </View>
      </If>
      <If when={task.phase()}>
        <View class="flex-row items-center gap-2">
          <Text class="text-sm flex-1 text-muted-foreground">{phases[task.phase()]}</Text>
          <If when={task.phase() === "downloading"}><Button variant="ghost" onPress={task.cancel}>取消下载</Button></If>
        </View>
      </If>
      <If when={task.error()}><Text class="text-sm text-destructive" role="alert">{task.error()}</Text></If>
    </View>
  );
}
