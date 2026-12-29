import { host, mount, signal, Text, View } from "nsh";
import { scriptedFiles } from "../../../../../src/plugins/file_transfer/desktop/fixture";
import { Tools } from "./Tools";

mount(() => {
  const open = signal(true);
  const event = signal("");
  const port = scriptedFiles(host.params.local ? "local" : "ssh", event.set);
  return (
    <View class="flex-1">
      <Text>{`操作 ${event()}`}</Text>
      <Tools open={open()} enabled={["terminal-diagnostics", "file-transfer"]} showFiles filePort={() => port}
        bridge={{ async configure() {}, async invoke() { throw new Error("unexpected"); } }}
        tabs={1} panes={1} running={1} cols={80} rows={24} theme="" fontSize={14}
        onClose={() => open.set(false)} onManage={() => {}} onBadge={() => {}} />
    </View>
  );
});
