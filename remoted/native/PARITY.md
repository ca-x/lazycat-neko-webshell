# 原生桌面与 Web 功能对照

本表描述**源码能力**，不是已发布或三平台实机验收清单。Windows、macOS、Linux 共用桌面工作区和桌面插件。Android 暂时是未连接入口，不包含桌面 PTY 和 Rutis 插件运行时。

## 工作区

| 能力 | 原生桌面现状 |
| --- | --- |
| 本机终端 | 系统 PTY / ConPTY + Ghostty，启动不依赖账号、网络或 LightOS。普通 Shell 随窗口退出。 |
| 托管终端 | 本机 hc（Herdr Core）和 Herdr 为内置后端，可新建、接入、断开后重接。hc 使用应用独立命名空间，Herdr 读取服务端可见 ANSI 快照，接入不接管原有焦点和布局。 |
| 布局恢复 | hc 和 Herdr 分别可保存 8 套本机标签、分屏、活动窗格和驻留会话标识。显式重接仍在运行的会话，不重放命令或创建替代进程。 |
| 标签与窗格 | 新建、改名、切换、四向分屏、调整、最大化、提升、关闭确认；切窗格保留 PTY。窄窗只展示活动窗格，不创建另一台设备的视口。 |
| 终端操作 | 普通 Shell / SSH 支持查找、选择、复制、粘贴、滚动、清除回滚和字号快捷键。托管窗格支持实时按键与文本草稿。见[桌面操作](README.md#桌面操作)。 |
| Agent 状态 | 本机 PTY 复用 `neko-program-status`；显示活动、图标与跳转。不是聊天、命令代理或完整 Herdr 后端。自动识别能力取决于本机平台及进程可见性。 |
| SSH | 内置系统 OpenSSH 入口，保存目标与端口，不保存密码。显式连接的主机支持独立免交互 SFTP 浏览和双向传输。 |
| 外观与设置 | 明暗外观、字体、字号、行高、光标、回滚、内置主题与 Ghostty 自定义配色、设置搜索、插件管理。偏好在本机，不同步 Web 账户。 |
| 可选远程 | Linux 可使用鸣台交接与独立配对、观察、授权输入和单独授权的文件上传。仅支持共享的普通 WebShell Agent 窗格，不等于远端 Herdr 管理。Windows/macOS 尚无鸣台交接和直连。不在本机终端里复刻 LightOS 登录、实例发现或管理。 |

## 插件

以 [Web 清单](../../src/plugins/) 为范围。只有同时提供 `desktop/entry.tsx` 和 `desktop/runtime.rs` 的插件才进入[原生注册表](src/plugins/entries.generated.ts)。当前 15 项中 **7 项有桌面适配**，不代表 Web 全部能力已迁移。

| Web 插件 ID | 原生桌面 |
| --- | --- |
| `pomodoro` | 已接入，默认开。复用 Rust 计时引擎，窗口内计时、轮次与提醒；不跨进程续计。 |
| `terminal-diagnostics` | 已接入，默认关。仅工作区计数、网格和本机采样；不模拟 Web 重连/回放指标。 |
| `ai-chat` | 已接入，默认关。OpenAI Chat Completions、Responses、Anthropic Messages；16 个命名配置、流式多轮、会话历史与可选本机明文副本、手动引用选区或可见上下文、TinyASR 听写。没有自动引用、MCP、语音回复。 |
| `file-transfer` | 已接入，默认开。本机多选引用；SSH 浏览和筛选、新建目录、UTF-8 文本预览、批量上传、下载另存；Linux 鸣台直连仅授权上传。支持进度、取消、按目标 Shell 引用。不支持递归、远端编辑。见[文件传输](README.md#文件传输)。 |
| `terminal-transfer` | 未迁移：rz/sz、trz/tsz 文件交接。 |
| `herdr` | 作为本机内置后端，按 SockAPI 允许列表管理工作区、标签和窗格。支持创建、改名、关闭、右 / 下拆分。无服务接管，不等于完整 Web 插件。 |
| `rex` | 未迁移：连接已有 Rex 服务。 |
| `zellij` | 已接入，默认开。在 Linux / macOS 本机手动列举、新建或接入运行中的会话，需预装 Zellij；Windows 不支持。 |
| `terminal-mcp` | 未迁移：MCP 工具及授权控制。AI 对话没有此权限。 |
| `tinyasr` | 已接入，默认关。官方语言包下载、本机导入、校验、切换语言与移除。默认麦克风录音，本机 Rust 解码，仅追加到 AI 对话草稿。 |
| `wechat-asr` | 不移植。桌面端仅保留 TinyASR，不包含微信语音模型或运行时。 |
| `white-noise` | 已接入，默认开。本机白噪声、粉红噪声、棕噪声，手动播放、音量与定时停止。 |
| `public-tunnel` | 未迁移：公网隧道。 |
| `ming-terminal` | 不作为桌面插件移植：共享来源仍在 Web 端，Linux 查看端为可选内置联动。 |
| `lightos-port-forward` | 不移植 LightOS 专用端口转发。 |

## 验证边界

- `nsh test` 的三平台用例验证 NSH 组件、状态、布局与模拟宿主交互，不是三台真实设备。Rust 测试用环回 HTTP 服务验证三种模型协议，不需要真实供应商密钥。
- Linux 真实 GTK + Xvfb 脚本及用户级协议验收见 [README](README.md)。Windows 构建验证见 [WINDOWS.md](WINDOWS.md)，macOS 与 Linux 见 [UNIX.md](UNIX.md)。交叉编译不能验证系统输入法、剪贴板、窗口交互或原生安装体验。
