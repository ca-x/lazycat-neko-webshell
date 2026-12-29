import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh-longbridge";
import { SshProfiles } from "./SshProfiles";

// No terminal, process or transport: the fixture records the parent's callbacks.
mount(() => {
  const open = signal(false);
  const closes = signal(0);
  const connections = signal<string[]>([]);
  return (
    <View class="flex-1">
      <Button onPress={() => open.set(true)}>打开 SSH</Button>
      <Text>{`连接 ${connections().length} 关闭 ${closes()}`}</Text>
      <Text>{connections().join("\n")}</Text>
      <SshProfiles open={open()} onClose={() => { closes.set(closes() + 1); open.set(false); }}
        onConnect={profile => {
          connections.set([...connections(), JSON.stringify(profile)]);
          open.set(false);
        }} />
    </View>
  );
});
