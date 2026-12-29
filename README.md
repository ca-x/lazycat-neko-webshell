# Neko Webshell / 小橘 WebShell

[English](./README.en.md)

Neko Webshell 是浏览器里的 WebShell 工作台。它默认面向 LazyCat / LightOS 的应用实例，也可以关闭 LightOS 初始化后作为通用 WebShell 使用，并通过 SSH profile 管理远程终端目标。

它更像一个随手可用的远程工作台：桌面端适合长时间开发和排查，手机上也保留了常用按键、上下滚动查看历史输出和标签切换能力。

## 适合做什么

- 临时进入某个应用实例，执行命令、查看日志或排查问题。
- 在浏览器里保留多个终端标签，同时处理几件事。
- 把一个终端标签拆成多个窗格，一边看输出，一边继续输入命令。
- 关闭浏览器或重启 WebShell 后，继续回到原来的标签、窗格和最近输出。
- 在手机上用辅助按键输入 Ctrl、Alt、Tab、方向键、F1-F12 和常用 shell 符号。
- 上传、下载、查看目标实例里的文件，或把剪贴板图片保存到实例里再送进终端。
- 使用 AI Chat 分析最近输出、整理命令思路、生成排查步骤。
- 通过 LightOS 端口转发预览实例内 HTTP 服务。
- 通过 Cloudflare Quick Tunnel 或带认证配置的 Tunnel 服务，把本地 HTTP 预览地址临时公开出去。
- 播放设备本地的白噪音和环境音，声音文件放在 `/lzcapp/var/sounds`。
- 添加 SSH profile，把远程主机作为一等终端目标打开。
- 如果设备里安装了 Herdr，可以在同一个界面里切换 Herdr 的空间和标签。

## 打开和使用

在 LightOS 的 WebShell 入口选择目标应用实例，页面会打开对应终端。

顶部区域用于切换实例、新建标签、调整布局和打开菜单。中间是终端输出和输入区域。底部或菜单里会根据屏幕大小收起常用操作，避免占用终端空间。

原生 WebShell 会话由目标实例内的后台 agent 持有。浏览器刷新、关闭 WebShell 页面，甚至 WebShell 后端重启后，正在运行的 shell 程序也会尽量保留；重新打开页面时会恢复工作区并回放最近输出。目标实例停止或 agent 被杀掉时，对应会话会丢失。

### 电脑和手机同时打开同一终端

普通 WebShell 和持久化 SSH 等共享 PTY 的浏览器会话支持**多端独立视口**。两端共享进程、输出和一个行列网格，不会再启动一个 shell。

- 先在电脑上打开终端，布局就跟随电脑。手机随后接入、横竖屏切换、弹出键盘或调整字号，都不会挤窄电脑上的画面。手机先打开时规则相同。
- 后加入的设备默认按原大跟随光标。点终端边缘的尺寸按钮（如 `160×45`）可以缩放、适应窗口或拖动画面。这些操作只影响本机。
- 要改用另一台设备的行列数，选择「用本机尺寸重排」并确认。单主控模式下需先接管输入权；只接管输入不会重排。
- 控制尺寸的设备断线时保留现有布局，其他设备不会自动接管。所有设备都离开后，下次由先连接的设备决定尺寸。

Herdr、HC、Rex 等自行管理终端的后端，以及远程原生客户端，不使用这套浏览器视口机制。

## 小橘终端原生版与鸣台会话共享

[小橘终端原生版 0.2.0](https://github.com/lazycat-contrib/lazycat-neko-webshell/releases/tag/neko-terminal-v0.2.0)（`neko-terminal`）提供 Linux x64、Windows x64 和 macOS Apple 芯片版。启动即进入本机 Shell，无需 LightOS、鸣台或登录。与下方旧版 Relay 客户端独立，不迁移旧配对。

- **工作区**：可接入本机 hc（Herdr Core）和 Herdr，保存标签和分屏布局，重接仍在运行的会话。Herdr 支持管理工作区、标签和窗格。
- **文件**：本机直接引用路径；从「SSH 主机」连接后可经 SFTP 浏览和新建目录、预览文本、多选引用、批量上传和下载另存。每批最多 32 个文件，单个传输不超过 64 MiB，不覆盖已有文件。
- **插件**：已适配 7 项，包括多模型 AI 对话、会话历史和 TinyASR 离线听写。引用终端选区或可见内容只会加入草稿，不自动发送。详见[桌面操作指南](remoted/native/README.md)和[平台与插件对照](remoted/native/PARITY.md)。

Linux 绿色版可选用鸣台发现设备。部署所有者在 WebShell 启用默认关闭的「鸣台会话共享」，选择一个已有的普通 WebShell Agent 窗格，通过 HTTPS 鸣枢网页授权入网。LPK 内置 `ming-cli`，无需 API Key；部署仍须支持创建 TUN。协议唤起不授予权限，需单独配对、核对指纹并批准。连接默认只读，发送一行输入前还需操作授权和控制权。本地输入可收回控制；停止共享不关闭原进程，重启不会自动共享。详见[绿色版注册与配对](remoted/native/README.md#linux-绿色版可选的鸣台联动)。

**鸣台直连的文件权限与 SSH 不同**：只有支持文件授权的共享端才能接收上传，WebShell 0.16.11 暂不支持。需另行授权并取得当前终端控制权，只可上传至远端登录用户的 `~/MingUploads/`，不能浏览或下载。详见[文件传输](remoted/native/README.md#文件传输)。

## 旧版远程控制与 Relay 客户端

neoko-terminal 是独立的 Rust + NSH 原生客户端，支持 Android、Windows、macOS 和 Linux；WebShell 继续作为浏览器入口，两端操作同一主机上的获授权会话。

在「设置 → 远程控制」配置自己的 Relay 地址并开启总开关。该功能默认关闭，属于独立设置分类。原生客户端也先手动配置相同 Relay，再扫描或输入主机生成的短期设备码；主机用户核对双方指纹，选择已有会话、只读或可操作权限，以及可选的文件根目录后批准。绑定后无需打开懒猫客户端即可通过 Relay 连接。

客户端左侧切换已配对主机，桌面常驻侧栏、手机使用抽屉。Herdr 与普通终端分开导航；Herdr 从授权会话查看工作区、标签与 pane，普通终端进入已有终端。支持流式文件传输、原生终端输入和中文输入框。重启客户端会自动连接上次选中的主机，临时断网会有限重试并恢复当前运行中的附加会话，手动断开会停止自动连接；不会自动重放命令、传输或取得控制权。

可操作设备仍需明确取得终端控制权；只读不能输入、调整终端尺寸或上传。设置页分别显示主机到 Relay 的 RTT 和设备到主机的端到端 RTT，并支持管理多个设备、断开与永久移除。关闭总开关会断开设备和取消邀请，保留绑定记录。已提交但结果未确认的操作不会被当成成功或被移除设备动作隐藏。

当前要求平台可验证的部署所有者身份，支持自有 LightOS 与明确配置的 SSH 已有会话。依赖短期平台票据的物理客户端和 MicroVM 不进入长期授权；远程桌面尚未提供。Android 首发支持 API 28+ arm64，使用 NSH 原生界面及系统相机、Keystore 和文件选择器。部署与构建说明见 [Remoted](remoted/README.md)、[原生桌面说明](remoted/docs/native-desktop.md)、[Android 说明](remoted/docs/android.md) 和 [Cloudflare 指南](remoted/docs/deploy-cloudflare.md)。

## 可选 HC 后端

HC 是可选的持久终端后端，当前仅支持 LightOS 目标实例。请先自行在目标实例安装 **hc 0.1.14 或更新版本**，可执行文件必须位于目标登录用户的 `$HOME/.local/bin`、`$HOME/bin`、`/usr/local/bin` 或 `/usr/bin`；WebShell 按这个固定顺序查找，不搜索任意 PATH 目录。WebShell 不会安装或更新 hc，启用 HC 也不会替换原生 Agent 或改变其版本。

在「设置 → 终端 → 会话后端」中，将新建入口后端选为「HC（持久终端）」，再通过新建标签入口创建会话。HC 只在后端为当前目标提供该选项时显示；SSH、远程客户端和 MicroVM 暂不支持。默认仍为原生 `webshell`。后端选择只影响新会话，已有标签和窗格保留原后端，分屏继承原窗格的后端。HC 缺失或不兼容时会显示错误，不会将 HC 会话自动改成原生会话。

同一设置组中的「HC 历史行数」控制每次连接时请求的回滚历史，范围为 **0 至 10000**，默认 **1000**；0 表示不请求回滚历史。修改后在下次连接或重连时生效，不会立即重连或重启进程。已有 HC 窗格时，即使当前目标暂时不再提供 HC 新建选项，仍可调整历史行数。HC 自己持有终端、屏幕和回滚历史；重新连接会刷新当前画面，浏览器断开只分离连接。显式关闭窗格会结束对应终端。

创建 HC 会话时，「Provider 重启后自动恢复会话」（`autoRestartSessions`）会保存为该会话的 `restartable` 元数据，并映射到 hc 的 `keep`。开启保留后，`holder_lost`、`stopped_by_restart`、`server_stop`、`host_shutdown` 或 `signaled` 可触发恢复与重连；hc 重新启动的是 shell，不会重新执行原来的命令。真实退出码（包括 0）和显式结束终端始终表示最终退出；没有开启 `keep` 时，被信号终止且没有退出码也属于最终退出。

hc 保留已结束终端的最终屏幕。重新打开这类会话时，WebShell 通过 `terminal.read` 读取纯文本屏幕快照和历史，不保留原来的 ANSI 颜色或样式，也不会重新运行已结束的程序。

HC 的 Agent 状态仅使用程序主动发送的 OSC 7501 上报，不执行原生 WebShell 的前台进程或屏幕推断。原生 WebShell 的自动识别保持原有行为。HC 不接入原生 Agent 的历史记录、历史导出或恢复接口，也暂不提供终端 MCP 会话访问；HC 历史行数只用于连接时的回滚显示。HC 不支持原生的单控制者模式。

## 通用 WebShell 和 SSH 后端

默认运行模式是 `lightos`，会加载 LightOS 终端初始化，并显示 LightOS Home、Herdr、LightOS 端口转发等入口。通用部署可以设置：

```bash
NEKO_WEBSHELL_TTY_INIT=generic cargo run
```

`generic` 模式不会加载 `/run/catlink/shell-env.sh`，也会隐藏 LightOS 专属菜单和接口。未设置时默认仍是 `lightos`，保持 LazyCat / LightOS 包内行为。

SSH 后端通过设置里的 SSH profiles 管理目标，当前支持两类：

- `Managed key`：WebShell 为 profile 生成并保存 ed25519 密钥，公钥由用户部署到目标主机。
- `OpenSSH`：直接调用设备上的 `ssh <target>`，可以使用设备已有的 `~/.ssh/config`、ssh-agent 和系统 OpenSSH 行为。

如果设备用户目录下存在 `~/.ssh/config`，设置页会读取其中可直接选择的 `Host` alias，并可一键填入 OpenSSH profile。连接时仍由设备上的 OpenSSH 解析完整配置，包括 `IdentityFile`、`CertificateFile`、`ProxyJump`、ssh-agent 等证书和密钥认证行为；WebShell 不复制这些 OpenSSH 语义，也不会把证书或私钥内容保存到自己的数据库。

托管密钥默认保存在 `/lzcapp/var/ssh/keys`，也可以用 `NEKO_WEBSHELL_SSH_KEY_DIR` 覆盖。OpenSSH config 默认读取当前进程用户的 `~/.ssh/config`，也可以用 `NEKO_WEBSHELL_SSH_CONFIG_FILE` 指向其他 config 文件。

也可以通过 URL 参数快速创建或复用 OpenSSH profile，并自动打开 SSH WebShell：

```text
https://<webshell-domain>/?sshTarget=cert-box
https://<webshell-domain>/?sshTarget=deploy@example.com&sshName=prod&sshPort=2222
```

参数说明：

- `sshTarget`：必填，传给设备 OpenSSH 的目标，等价于执行 `ssh <target>`；可以是 `~/.ssh/config` 里的 `Host` alias，也可以是 `user@host`。
- `sshName`：可选，profile 显示名称；未设置时使用 `sshTarget`。
- `sshHost`：可选，只作为界面显示用的主机名；实际连接仍由 `sshTarget` 决定。
- `sshUser`：可选，只作为界面显示和工作区元数据用的用户名；实际连接仍由 `sshTarget` 决定。
- `sshPort`：可选，保存为 profile 端口并在连接时传给 `ssh -p`。如果 `sshTarget` 是 `~/.ssh/config` 的 `Host` alias，通常不要传这个参数，避免覆盖 OpenSSH config 里的端口。
- `sshStrictHostKeyChecking`：可选，支持 `accept-new`、`yes`、`no`，默认 `accept-new`。

页面消费这些参数后，会把地址栏替换成普通工作区地址 `?name=<profile-id>@ssh`，避免刷新时重复创建。已经存在相同 `sshTarget` 和端口的 OpenSSH profile 时会复用；证书、私钥、ProxyJump、agent 等认证配置仍只由设备 OpenSSH 读取和处理。

## 终端体验

Neko Webshell 支持多标签和分屏。每个标签可以有自己的终端窗格，你可以重命名标签、关闭不需要的会话，也可以把当前窗格提升为新标签。

历史输出可以向上滚动查看。桌面端支持鼠标滚轮；移动端支持手指上下滑动。进入全屏编辑器或其他会接管鼠标的程序时，终端会优先把鼠标和滚动交给程序本身。

你也可以调整终端主题、字体、字号、行高、光标样式、背景图、透明度和模糊效果。软件界面的配色和终端配色分开设置，深色和浅色使用习惯都可以照顾到。

内置 [墨观 Inkstone](https://github.com/Konata9/inkstone) v0.3.4 的六套 Ghostty 配色：玄墨、玄墨 Dimmed、宣纸、宣纸 Dimmed、沧海和青瓷。在主题设置的推荐列表中选择对应的 `Inkstone` 主题即可使用，无需下载或导入。Inkstone 采用 MIT 许可，应用内附带其版权与许可声明（`licenses/inkstone-0.3.4-LICENSE.txt`）。

## 普通 WebShell 的 Agent 状态

原生 WebShell 会自动识别当前前台运行的 Codex、Claude Code、OpenCode、Gemini 等 Agent，包括 Node/npx 等包装启动方式。标签复用 Herdr 的 Agent 图标、状态颜色和符号，点击标签可跳到对应窗格；标签提示显示进度、等待原因和摘要。

原生 OSC 7501 和 `w1 codex` 等命令的上报优先于屏幕推断，支持工作、等待授权/回答/登录、完成、错误与清除状态。程序退出回到 shell 后清理对应状态；重连时恢复当前状态，不重新执行历史中的能力探测。屏幕规则可能受 Agent CLI 版本影响，原生上报更准确。

实现封装在独立的 `crates/program-status` crate，依赖 `w1 = "0.3"`。目标 agent 实现版本为 22，兼容下限仍为 11；现有兼容的旧 agent 可继续运行，通过升级入口准备新版后，在下次 agent 启动时启用新版实现。

Claude Code / Codex 可手动接入[可选状态 hook](docs/agent-status-hooks.md)，增强授权等待与回合结束识别；默认不启用，不修改已有 Agent 配置。原生上报仍优先。

Herdr 的“跳转到”列表仅在 Agent 有待处理事项时显示提醒图标，没有待办或状态已失效时不显示、不占位。桌面悬停可看已有摘要，手机点击图标弹出详情遮罩层，并可从中跳转到终端；点击原标签仍直接跳转。

## 移动端操作

手机上复用命令时，点 ↑ / ↓ 翻找 Shell 历史，用 ← / → 移动光标，退格删改后点回车执行。这六个键始终可见，不用横滑、展开面板或唤起系统输入法。方向键和退格支持长按连发，滑开手指即停止；长按回车只在松手时发送一次。

Esc、Tab、Ctrl 等辅助键可横向滑动。点右侧折叠箭头展开后，直接选择常用、导航、Fn、符号、ABC 或操作。点键盘图标使用系统输入法；操作页提供草稿输入和机密文件。Pad 上底栏随终端区域铺开，竖排标签时避开侧栏，按键区居中并限制宽度。

展开后提供以下分类，其中 ABC 为固定字母键盘，其余分类可以定制：

- `Main` 默认放 Esc、Tab、Shift+Tab、Return、复制粘贴和常用 Shell 组合键；Ctrl+A 行首、Ctrl+E 行尾、Ctrl+R 历史搜索等附有用途提示。
- `Ops` 放标签、分屏、字号等界面操作。
- `Nav` 放 Home、End、PageUp、PageDown、Delete 和 Backspace。
- `Fn` 放 F1-F12。
- `Sym` 放常用 shell 符号。

设置 → 移动端 → 快捷键布局中可开启“Agent 动态键盘”（默认关闭）。识别到当前终端的 Claude Code、Codex CLI、OpenCode 或 Pi 后，常用页按发送与排队、问题与控制、Agent 与模式、编辑与查看分组；每组按键可横向滑动，页面可纵向滚动。除了异步提问和消息队列组合键，还提供各 Agent 的模式、会话、编辑和查看快捷键；OpenCode 按 v2 默认键位提供。每个分类会按本设备的按键使用次数自动排序，只在离开并返回常用页或视图重绘时调整，统计不会发送到服务端。普通 WebShell 和 Herdr 均可使用；关闭选项或无法可靠识别时恢复原预设／自定义布局，不改写已保存键位。快捷键按 Agent 默认绑定提供，可能因版本或自定义设置而不同。

你可以点底栏的 Ctrl，再按系统键盘上的字母，输入 Ctrl+C、Ctrl+A、Ctrl+E 这类组合键；也可以在展开后的快捷键页点 Ctrl，再切换到系统键盘。双击终端区域可以唤起系统键盘，左右滑动可以切换标签。

设置中的默认预设面向日常终端使用，也可选择运维、编辑器、Vim / Neovim 或 Emacs。Vim 预设侧重 Esc、hjkl、搜索和模式切换；Emacs 预设提供 Ctrl / Alt 组合及 C-x C-s 等前缀序列。预设只调整辅助键布局，不改变 Shell 或编辑器的绑定模式。

需要定制时展开“自定义键位”，点选预览中的一个按键，再调整宽度、显示状态或顺序；长按可拖动排序，也可以使用前后按钮。添加、编辑和删除自定义键后自动保存，支持撤销最近一次修改。原有自定义布局继续保留。

## 文件、图片和上传进度

内置文件面板会尽量跟随当前终端的工作目录。你可以在文件面板里进入目录、返回上级目录、刷新列表、上传本地文件、下载远端文件，也可以直接查看文本文件内容和文件信息。

桌面端可以把本地文件拖到原生 WebShell 终端窗格；状态栏会显示上传进度，完成后文件路径会输入该窗格，但不会自动执行命令。分屏时按松开文件的位置选择目标窗格。Herdr 窗格仍可通过上传菜单选择文件。

粘贴图片时，Neko Webshell 会先把图片保存到目标实例，再把保存后的路径输入到终端。这样你可以把截图、剪贴板图片或手机里的图片交给正在运行的命令或工具处理。

上传图片时，WebShell 顶部会显示一条细进度条。上传完成后进度条会自动隐藏；在 Herdr 场景下，也会尽量通过 Herdr 通知提示上传开始和完成。

## AI Chat

AI Chat 是内置的聊天面板，用来辅助理解和整理终端工作。它不会自动控制你的终端。

你可以配置多个 AI 服务商配置，并在聊天界面里切换使用。当前支持 OpenAI-compatible、OpenAI Responses 和 Anthropic Claude 这几类接口格式。回复会以流式方式逐步显示，Markdown 内容会按格式渲染，代码块可以直接复制。

是否携带最近终端上下文由你决定。开启后，聊天会带上最近终端输出，并在 AI 头像旁边用一个小终端预览当前上下文；关闭后，聊天请求不会附带终端内容。

AI Chat 也支持连接远程 MCP 服务，让聊天可以使用外部工具。当前支持 Streamable HTTP 和 SSE 类型的远程 MCP 服务；本地 stdio 类型 MCP 暂不支持。

## Rex 支持

在 LightOS 实例中以登录用户启动 Rex（控制 API 31–37），并安装 `socat` 或 `python3`。WebShell 只连接已有服务，按顺序检查 `/run/user/<uid>/rex/server.sock`、当前实例和登录用户的 HC 专属运行目录下的 `rex/server.sock`、`/run/rex/server.sock` 和 `/var/run/rex/server.sock`。启用 Rex 插件后，刷新目标的终端列表，从新建菜单选择 **Rex**。

工具栏可切换会话和窗口中的终端窗格，或新建会话、窗口。向右或向下分屏会在 Rex 中拆分当前窗格，WebShell 显示新窗格，可通过下拉框切换。关闭标签只断开连接。重连按原窗格恢复；如果窗格已删除，需手动重新选择。只读连接不能输入、调整远端尺寸或新建会话、窗口和分屏。

打开工具栏的 **Rex 工作区**，搜索会话和当前会话的窗格，或从布局图跳转。工作区显示当前程序、工作目录、终端尺寸和客户端数量，可在有控制权时重命名、交换窗格、聚焦或缩放。清空历史和关闭窗格、窗口、会话都需要确认，关闭会结束对应程序。其他客户端改变布局后，列表自动更新。Rex 报告的 Agent 活动显示在标签上。

WebShell 每次显示一个窗格的 VT 画面。工作区的 **终端历史** 可按行筛选纯文本快照（上限 4 MiB），不提供原生 Kitty 图形传输。

## Herdr 支持

如果目标设备安装了 Herdr，Neko Webshell 会在新建标签和设置里显示 Herdr 入口。你可以在 WebShell 界面里切换 Herdr 空间、查看当前空间下的标签、创建新标签、创建新空间或刷新状态。

Herdr 会话由 Herdr 自己持有。关闭 WebShell 软件再重新打开时，Neko Webshell 会重新连接 Herdr，并尽量恢复最近看到的位置和输出。

终端设置里可以开启 Herdr 懒猫通知。当前页面订阅对应 Herdr 终端期间，Agent 完成任务或等待输入时会通过懒猫通知提醒当前设备。

WebShell 只调用内置白名单里的 Herdr SockAPI 方法，并接受不低于最低兼容版本的更新协议；协议号变大不会单独阻止连接。若已安装的 Herdr 客户端协议高于正在运行的服务端，且服务端支持 live handoff，界面会在用户确认后提供无损切换按钮。客户端较旧、协议未知或服务端不支持 handoff 时不会自动替换。

支持 machine 管理的 Herdr 版本会在「更多 → 管理机器」中提供连接管理窗口。可以从目标登录用户 `~/.ssh/config` 的 Host 中选择，也可以手动填写 SSH 目标，并在添加前测试连接。测试只检查 SSH；点击添加后才会打开终端完成登录、安装确认和 Herdr 初始化。

连接列表使用 label 作为显示名称，支持重命名、启用、停用和移除。移除只删除 Herdr 的连接记录，远端会话继续运行。机器管理通过目标用户的 Herdr CLI 完成；机器和工作区导航继续使用 Herdr 自带的界面，WebShell 不另建常驻机器树。

没有安装 Herdr 时，这些入口不会打扰普通 WebShell 使用。

## 端口转发和 Public Tunnel

LightOS 端口转发可以把目标实例内的 HTTP 端口转到 WebShell 后端本地地址，适合预览实例里的服务。例如把实例内的 `127.0.0.1:3000` 转成 WebShell 后端可访问的本地 URL。

Public Tunnel 可以把这个本地 HTTP URL 临时发布出去：

- Cloudflare Quick Tunnel 无需认证配置，选择后可以直接启动。
- 需要 token 的 Tunnel 服务商，需要先在工具设置里添加 Tunnel 认证配置。
- 当前实现支持 Cloudflare Quick Tunnel 和 ngrok。
- Tunnel 和端口转发会话会在 WebShell 后端运行期间保持，后端进程退出后需要重新启动。

Tunnel 认证配置保存在 WebShell 后端数据库里。工具面板只选择已配置的认证配置，不直接输入 token。

这些能力是 WebShell 内置工具，不是独立分发的第三方插件。当前不支持外部插件市场、插件包安装或热加载。

## 离线语音输入

在「设置 → 插件」中启用并展开以下任一插件，或在设置顶部直接搜索插件名称。启用插件、打开设置或录音都不会自动下载模型。

- **TinyASR**：选择语言包后点击「下载模型」，或从配置中的 GitHub 链接手动下载，再点「上传本地模型」。支持[指定官方版本](https://github.com/dkaraush/tinyasr/tree/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models)的 38 个 `.tzf.gz` 包及其解压后的 `.tzf`，不接受任意权重。应用根据文件内容识别语言包，校验大小、SHA-256 并试加载，成功后才替换旧模型。一次保留一个语言包；中文包可在简体和繁体之间切换，多语言包可切换识别语言。桌面和手机共用服务器上的选择。
- **微信离线语音识别**：点击「下载模型」从微信输入法官方服务器获取约 98 MiB 的模型。推理使用固定版本的 [WowType voice](https://github.com/Gloridust/WowType)，保留其来源与授权声明。

安装成功后到「设置 → 语音 → 添加语音服务」选择对应插件，保存并选中它，启用语音输入。无需 API Key 或启用 AI Chat。桌面端通过「+ → 语音输入」录音，点击结束，Esc 取消；移动端可按住说话。浏览器需要麦克风权限和 HTTPS 或 localhost。录音最长 60 秒，在小橘服务端识别，不发往云端 ASR；手机仍需连接小橘。识别结果填入终端，不自动追加回车。停用插件保留模型，已保存的语音配置显示不可用，不会自动切换到云端。可在插件设置中确认移除模型。

服务端默认直连官方源，单次下载中断可自动重试。需要代理时，部署者可显式设置 `NEKO_WEBSHELL_ASR_MODEL_PROXY` 为 HTTP 代理 URL，仅用于下载官方模型，不代理录音。LPK 包含独立的 [neko-tinyasr 命令行程序](crates/tinyasr-cli/README.md)（GPL-3.0-or-later）及 Silero VAD，不含语言包。自行开发时先执行 `cargo build --locked -p neko-tinyasr`，使其与服务端程序位于同一目录。

## 白噪音和本地声音

白噪音工具不会把音频文件打包进前端。后端会从 `/lzcapp/var/sounds` 读取音频，第一层目录会作为分类显示。默认资源包：

```text
https://share.pushcat.eu.org/sounds.zip
```

压缩包顶层需要包含 `sounds/` 目录，例如：

```text
sounds/
  rain/
    light-rain.mp3
  noise/
    white-noise.wav
  custom/
    my-focus-sound.ogg
```

在设备上解压：

```bash
curl -L -o /tmp/sounds.zip https://share.pushcat.eu.org/sounds.zip
unzip -o /tmp/sounds.zip -d /lzcapp/var
```

最终文件路径应该类似 `/lzcapp/var/sounds/noise/white-noise.wav`。支持 `.mp3`、`.wav`、`.ogg`、`.flac`、`.m4a`、`.webm`。自定义音频只要按目录放进 `sounds/` 下，再在工具里刷新即可。

## 移动端输入与导航

展开键盘的操作页可以打开多行草稿框，适合输入中文、长命令和 AI 编程提示词。草稿按终端分别保留在当前页面内，Herdr 会区分实际窗格；关闭后可以继续编辑，刷新页面后清除。回车只在草稿里换行，点击“插入终端”不额外发送回车，点击“发送并回车”才提交。发送失败会保留草稿，发送中重新打开不会重复提交。对于没有启用多行粘贴的原生终端，以及无法确认内部粘贴模式的 Herdr 窗格，多行“插入”会提示改用明确的发送操作。

底栏固定四个方向键、退格和回车；横滑辅助键区可找到 Ctrl+C/V/Z，滑动时不会误发送按键。常用、导航、Fn、符号、ABC 和操作页直接切换；导航分类包括 Home、End、翻页和删除等按键。

操作页中的“短语与按键”打开可搜索面板，提供最近使用、全部短语和按键三个分页。短语沿用移动端设置里的内容和“自动回车”选项，面板会明确标出是否回车。操作页中的会话总览显示窗格数量、连接状态和当前选中项。

## 机密文件

需要给 AI 或 agent 提供密钥文件时，PC 按 `Ctrl+Alt+V`（Mac 按 `⌘⌥V`），或在终端右键菜单中选择“机密文件”。手机展开键盘后，在操作页点击“机密文件”。PC 快捷键可在机密文件面板中改成 `Ctrl+Alt+K`（Mac 为 `⌘⌥K`），也可以关闭。

机密文件是内置功能，无需打开工具面板或启用文件传输插件。WebShell 会读取剪贴板文本，在当前终端目标实例的 `/tmp` 下创建随机命名的私有目录和文件。文件权限为 `600`，目录权限为 `700`。读取为空、被拒绝或等待超过 3 秒时，会直接显示输入框供手动粘贴；内容保留原有换行和空格，最大 1 MiB。

生成后的小弹窗会分别显示随机文件名与完整路径，可以插入终端或复制路径，插入时不会自动回车。密钥正文不会发送到终端历史；AI 或 agent 如果读取文件，内容仍可能进入其上下文。面板在当前页面保留已生成的路径，可重新打开、选择和删除；刷新页面会清除这份路径列表，目标文件仍然存在。用完请删除，关闭面板不会删除文件，系统清理时间不固定。

## 外观和设置

设置里可以调整：

- 界面语言和界面风格。
- 默认新建终端类型：原生 WebShell、HC、Herdr、Rex、zellij 或 SSH（按目标提供的选项显示）。
- HC 连接时的历史行数（0 至 10000，默认 1000）。
- 终端主题、字体、字号、行高、光标。
- 编程连字、字体微调和终端特效。
- 终端背景图、透明度和模糊效果。
- 历史输出保留数量。
- 移动端触控选择方式。
- 内置工具启用状态。
- AI 服务商、MCP 服务和终端上下文选项。
- Tunnel 认证配置。

设置菜单里也提供“关于”页面，用于查看软件版本和基本信息。

## 同步和排查

在支持只读快照的目标上，多个页面会自动同步标签和窗格的新增、改名与删除，同时保留各自正在查看的位置。同步不会重建未变化的终端，也不会主动恢复已停止的会话。兼容的旧 agent 可以继续使用，暂不启用这项后台同步。

开启设置里的调试模式后，可以复制或下载终端诊断记录，用于查看连接、回放、尺寸变化和重连阶段。记录不包含命令、终端输出或认证信息；关闭调试模式会清除记录。

开发者可以运行 `npm run test:browser` 执行浏览器回归，环境要求和覆盖范围见 [浏览器测试](tests-auto/README.md)。

## 技术说明

这一节给开发者和打包维护者看，普通使用不需要理解这些内容。

- 前端：TypeScript、Vite、Restty。
- 后端：Rust、Axum、Tokio。
- 终端渲染：Restty，使用原生插件和 Shader stage 扩展上下文收集、输入光效、扫描线和暗角效果。
- 原生 WebShell 会话：目标实例内 agent daemon 管理 workspace、tab、pane、PTY 和 bounded history。
- 终端协议：WebSocket 数据面，ConnectRPC 控制面，agent 内部协议使用 protobuf frame。
- 数据保存：SQLite，保存工作区、会话元数据、最近输出、Herdr 回放位置、内置工具设置、SSH profiles 和 Tunnel 认证配置。
- 文件能力：通过当前会话的目标实例执行文件读写和上传。
- 网络能力：LightOS 端口转发、Cloudflare Quick Tunnel、ngrok。
- LazyCat Rust SDK：[GitHub 源码](https://github.com/lib-x/lzc-sdk-rs)、[crates.io](https://crates.io/crates/lzc-sdk)、[API 文档](https://docs.rs/lzc-sdk)。
- 可选集成：SSH backend、Herdr、Rex 和 zellij 后端插件。
- 打包目标：LazyCat LPK，导出 LightOS WebShell provider。

本地构建：

```bash
npm install
npm run build
cargo test
cargo run
```

通用 WebShell 部署时使用 `NEKO_WEBSHELL_TTY_INIT=generic`。可选值包括 `lightos` 和 `generic`；未设置时默认 `lightos`。白噪音目录可以通过 `NEKO_WEBSHELL_SOUNDS_DIR` 覆盖。SSH 托管密钥目录可以通过 `NEKO_WEBSHELL_SSH_KEY_DIR` 覆盖，OpenSSH config 文件可以通过 `NEKO_WEBSHELL_SSH_CONFIG_FILE` 覆盖。

开发前端界面：

```bash
npm run dev
```

默认打开 `http://127.0.0.1:5173`。Vite 会把接口请求转发到本地后端。

构建 LazyCat LPK：

```bash
lzc-cli project release
```

安装后，LightOS 会通过 WebShell 入口打开：

```text
https://<provider-domain>/?name=<name>@<owner_deploy_id>
```

目标实例里的命令执行由 LightOS 和目标实例内 agent 配合完成；SSH 目标由本机 OpenSSH 进程连接。Neko Webshell 负责界面、工作区恢复、输入输出转发、内置工具能力和移动端体验。

## WebShell LPK 发布

在本源码仓库 `ca-x/lazycat-neko-webshell` 更新应用版本并推送 `vX.Y.Z` 标签。发布仓库 `lazycat-contrib/lazycat-neko-webshell` 的 `Publish Neko LPK` 定时选取最新稳定标签，按提交构建、校验 amd64 LPK，创建 GitHub Release 并提交喵喵商店和懒猫官方商店。立即发布或重试时，在发布仓库手动运行该工作流，指定 `source-tag` 并取消勾选 `dry-run`。

本仓库的 `Build Neko LPK` 可手动运行，用于验证打包。构建 Artifact 保留 3 天。
