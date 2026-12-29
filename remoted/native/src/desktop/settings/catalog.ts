import { Info, Link2, MonitorCog, Palette, Plug, Terminal, Type } from "nsh-icon-lucide";
import { desktopSettings } from "../../plugins/entries.generated";

export const categories = [
  { value: "appearance", title: "外观", icon: MonitorCog, description: "选择界面外观。终端配色可在「主题」中单独设置。" },
  { value: "terminal", title: "终端", icon: Terminal, description: "调整光标样式和终端保留的历史行数。" },
  { value: "fonts", title: "字体", icon: Type, description: "选择终端字体，调整文字显示效果。" },
  { value: "themes", title: "主题", icon: Palette, description: "自定义终端配色。" },
  { value: "plugins", title: "插件", icon: Plug, description: "启用后可在侧栏的「终端工具」中使用。" },
  { value: "ming", title: "鸣台联动", icon: Link2, description: "可选。允许鸣台通过专用链接打开小橘终端。" },
  { value: "about", title: "关于", icon: Info, description: "小橘终端" },
] as const;

export type Category = typeof categories[number]["value"];

// Only index public labels and aliases, never current values, paths or sender identities.
export const settings = {
  appearance: { category: "appearance", title: "界面外观", keywords: "跟随系统 浅色 深色 明暗 界面风格 appearance system light dark" },
  cursorStyle: { category: "terminal", title: "光标", keywords: "光标样式 光标形状 块 竖线 下划线 terminal cursor style block bar underline" },
  cursorBlink: { category: "terminal", title: "光标闪烁", keywords: "terminal cursor blink" },
  scrollback: { category: "terminal", title: "回滚行数", keywords: "历史 缓冲区 滚动 terminal history scrollback lines" },
  font: { category: "fonts", title: "终端字体", keywords: "内置 Hack Maple Mono font family" },
  fontSize: { category: "fonts", title: "终端字号", keywords: "大小 缩放 font size zoom" },
  lineHeight: { category: "fonts", title: "行高", keywords: "行距 间距 font line height lineheight" },
  theme: { category: "themes", title: "终端主题", keywords: "终端配色 推荐 内置 颜色 theme color palette" },
  customTheme: { category: "themes", title: "创建或编辑配色", keywords: "自定义主题 主题名称 源码 导入 删除 主题库 ghostty custom theme palette" },
  ...desktopSettings,
  ming: { category: "ming", title: "鸣台联动", keywords: "协议 默认应用 关联 注册 信任 身份 指纹 ming neoko-terminal uri" },
  about: { category: "about", title: "关于小橘终端", keywords: "版本 客户端 about version ghostty" },
} as const satisfies Record<string, { category: Category; title: string; keywords: string }>;

export type Setting = keyof typeof settings;

export function searchSettings(query: string, available: readonly typeof categories[number][]) {
  const words = query.toLowerCase().trim().split(/\s+/);
  return (Object.keys(settings) as Setting[]).flatMap(value => {
    const field = settings[value];
    const category = available.find(item => item.value === field.category);
    if (!category) return [];
    const text = `${field.title} ${category.title} ${field.keywords}`.toLowerCase();
    if (!words.every(word => text.includes(word))) return [];
    const label = field.title;
    // The native Combobox also filters by a literal title substring, even for
    // controlled queries. Keep alias/multi-token hits in that second pass.
    const title = label.includes(query) ? label : `${label} · ${query}`;
    const rank = label === query.trim() ? 0 : words.every(word => label.includes(word)) ? 1 : 2;
    return [{ value, title, rank }];
  }).sort((a, b) => a.rank - b.rank);
}
