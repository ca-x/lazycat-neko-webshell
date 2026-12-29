import { Toggle } from "../../../../remoted/native/src/desktop/settings/Field";
import type { PluginSettingsProps } from "../../../../remoted/native/src/plugins/host";

export const filesSetting = {
  category: "plugins", title: "文件传输", keywords: "工具 本地 路径 引用 远程 浏览 目录 下载 上传 拖放 SSH SFTP 直连 files file-transfer",
} as const;

export function FilesSettings(props: PluginSettingsProps) {
  return (
    <Toggle name="file-transfer" title={filesSetting.title} target={props.target}
      description="本机引用路径，SSH 浏览和传输文件，直连终端仅支持已授权的上传。"
      checked={props.enabled} onChange={props.onChange} />
  );
}
