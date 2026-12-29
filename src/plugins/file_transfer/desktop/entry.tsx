import { Text } from "nsh";
import type { DesktopPlugin } from "../../../../remoted/native/src/plugins/host";
import { FilePanel } from "./panel";
import { filesSetting, FilesSettings } from "./settings";

export const plugin: DesktopPlugin = {
  setting: filesSetting,
  Settings: FilesSettings,
  width: 496,
  mount({ host, filePort }) {
    return () => {
      const port = host() && filePort?.();
      return port ? <FilePanel port={port} /> : <Text class="text-sm text-muted-foreground">请先选中一个正在运行的终端。</Text>;
    };
  },
};
