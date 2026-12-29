import { appInfo, platform } from "nsh";
import { DescriptionDetails, DescriptionItem, DescriptionList, DescriptionTerm } from "nsh-longbridge";
import type { Preferences } from "../preferences";

export function About(props: { prefs: Preferences }) {
  const info = appInfo();
  return (
    <DescriptionList accessibilityLabel="关于小橘终端">
      <DescriptionItem>
        <DescriptionTerm>客户端版本</DescriptionTerm>
        <DescriptionDetails>{info.version ? `${info.version}${info.build == null ? "" : ` (${info.build})`}` : "未获取"}</DescriptionDetails>
      </DescriptionItem>
      <DescriptionItem>
        <DescriptionTerm>运行平台</DescriptionTerm>
        <DescriptionDetails>{platform.os}</DescriptionDetails>
      </DescriptionItem>
      <DescriptionItem>
        <DescriptionTerm>终端引擎</DescriptionTerm>
        <DescriptionDetails>Ghostty</DescriptionDetails>
      </DescriptionItem>
      <DescriptionItem>
        <DescriptionTerm>内置主题</DescriptionTerm>
        <DescriptionDetails>{props.prefs.themes.catalog()?.items.length ?? "未获取"}</DescriptionDetails>
      </DescriptionItem>
    </DescriptionList>
  );
}
