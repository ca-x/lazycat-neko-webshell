# 原生桌面与 Web 功能对照

本表描述**源码能力**，不是已发布或三平台实机验收清单。Windows、macOS、Linux 共用桌面工作区和桌面插件。Android 暂时是未连接入口，不包含桌面 PTY 和 Rutis 插件运行时。

## 工作区

| 能力 | 原生桌面现状 |
| --- | --- |
| 本机终端 | 系统 PTY / ConPTY + Ghostty，启动不依赖账号、网络或 LightOS。普通 Shell 随窗口退出。 |
| 托管终端 | 本机 hc（Herdr Core）和 Herdr 为内置后端，可新建、接入、断开后重接。hc 使用应用独立命名空间，Herdr 读取服务端可见 ANSI 快照，不接管原有焦点和布局。 |
| 标签与窗格 | 新建、改名、切换、四向分屏、调整、最大化、提升、关闭确认；切窗格保留 PTY。窄窗只展示活动窗格，不创建另一台设备的视口。 |
| 终端操作 | 普通 Shell / SSH 支持查找、选择、复制、粘贴、滚动、清除回滚和字号快捷键。托管窗格支持实时按键与文本草稿。见[桌面操作](README.md#桌面操作)。 |
| Agent 状态 | 本机 PTY 复用 `neko-program-status`；显示活动、图标与跳转。不是聊天、命令代理或完整 Herdr 后端。自动识别能力取决于本机平台及进程可见性。 |
| SSH | 内置系统 OpenSSH 入口，保存目标与端口，不保存密码。显式连接的主机支持独立免交互 SFTP 浏览和双向传输。 |
| 外观与设置 | 明暗外观、字体、字号、行高、光标、回滚、内置主题与 Ghostty 自定义配色、设置搜索、插件管理。偏好在本机，不同步 Web 账户。 |
| 可选远程 | Linux 可使用鸣台交接与独立配对、观察、授权输入和单独授权的文件上传。仅支持共享的普通 WebShell Agent 窗格，不等于远端 Herdr 管理。Windows/macOS 尚无鸣台交接和直连。不在本机终端里复刻 LightOS 登录、实例发现或管理。 |

## 插件

以 [Web 清单](../../src/plugins/) 为范围。只有同时提供 `desktop/entry.tsx` 和 `desktop/runtime.rs` 的插件才进入[原生注册表](src/plugins/entries.generated.ts)。当前 15 项中 **5 项有桌面适配**，不代表 Web 全部能力已迁移。

| Web 插件 ID | 原生桌面 |
| --- | --- |
| `pomodoro` | 已接入，默认开。复用 Rust 计时引擎，窗口内计时、轮次与提醒；不跨进程续计。 |
| `terminal-diagnostics` | 已接入，默认关。仅工作区计数、网格和本机采样；不模拟 Web 重连/回放指标。 |
| `ai-chat` | 已接入，默认关。OpenAI Chat Completions、Responses、Anthropic Messages；模型列表、测试、流式多轮、手动引用当前窗格选区、可选 TinyASR 听写、停止、复制、清空。未做多配置档、自动终端上下文、MCP、语音回复。 |
| `file-transfer` | 已接入，默认开。本机引用；SSH 浏览和筛选、选目录上传、引用远端文件、下载另存；Linux 鸣台直连仅授权上传。支持进度、取消、复制和按目标 Shell 引用路径。未支持批量、递归和远端编辑。见[文件传输](README.md#文件传输)。 |
| `terminal-transfer` | 未迁移：rz/sz、trz/tsz 文件交接。 |
| `herdr` | 本机内置后端使用 SockAPI 允许列表的一部分，未移植完整 Web 工作区管理插件。 |
| `rex` | 未迁移：连接已有 Rex 服务。 |
| `zellij` | 未迁移：会话管理。 |
| `terminal-mcp` | 未迁移：MCP 工具及授权控制。AI 对话没有此权限。 |
| `tinyasr` | 已接入，默认关。官方语言包下载、本机导入、校验、切换语言与移除。默认麦克风录音，本机 Rust 解码，仅追加到 AI 对话草稿。 |
| `wechat-asr` | 不移植。桌面端仅保留 TinyASR，不包含微信语音模型或运行时。 |
| `white-noise` | 未迁移：本地专注音效。 |
| `public-tunnel` | 未迁移：公网隧道。 |
| `ming-terminal` | 不作为桌面插件移植：共享来源仍在 Web 端，Linux 查看端为可选内置联动。 |
| `lightos-port-forward` | 不移植 LightOS 专用端口转发。 |

## 验证边界

- `nsh test` 的三平台用例验证 NSH 组件、状态、布局与模拟宿主交互，不是三台真实设备。Rust 测试用环回 HTTP 服务验证三种模型协议，不需要真实供应商密钥。
- Linux 真实 GTK + Xvfb 脚本及用户级协议验收见 [README](README.md)。Windows 构建验证见 [WINDOWS.md](WINDOWS.md)，macOS 与 Linux 见 [UNIX.md](UNIX.md)。交叉编译不能验证系统输入法、剪贴板、窗口交互或原生安装体验。
