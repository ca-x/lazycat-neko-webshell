# 小橘终端 · NSH 原生端

**桌面启动即进入本机 Shell。** 不需要网络、账号、鸣台或 LightOS。Linux、Windows、macOS 共用 NSH TSX 工作区，使用 `nsh-ghostty`，不使用 WebView。普通 Shell 和 SSH 每个窗格独占一个系统 PTY（Windows 为 ConPTY）和 Ghostty VT；hc 和 Herdr 的终端由各自的服务托管。切换标签、最大化或移至新标签不会重建进程。

本目录是与 `../client/` 并存的独立应用，ID 为 `com.lazycat.neko.terminal`，不迁移旧版配对数据。Linux 可选鸣台交接和远程终端。Android 目前只有「未连接」页，不提供本机 Shell。已实现和待迁移的 Web 功能见 [PARITY.md](PARITY.md)。

## 桌面操作

| 操作 | Linux / Windows | macOS |
| --- | --- | --- |
| 新建标签 / 关闭当前窗格 | Ctrl+Shift+T / W | Cmd+T / W |
| 上一个 / 下一个标签 | Ctrl+PageUp / PageDown | Ctrl+PageUp / PageDown |
| 向右 / 向下分屏 | Ctrl+Shift+D / E | Cmd+D / E |
| 下一个窗格 / 最大化或还原 | Ctrl+Shift+J / M | Cmd+Shift+J / M |
| 移至新标签 / 重命名标签 | Ctrl+Shift+P / R | Cmd+Shift+P / R |
| 查找当前窗格 | Ctrl+Shift+F | Cmd+F |
| 复制选区 / 粘贴 | Ctrl+Shift+C / V | Cmd+C / V |
| 放大 / 缩小 / 还原 | Ctrl+= / − / 0 | Cmd+= / − / 0 |
| 设置 | Ctrl+, | Cmd+, |

- **窗格**：右上角「终端操作」支持四向分屏、调整大小、全选、滚动至首尾和清除回滚历史。每个标签最多 16 个窗格。拖动分隔线后松手调整，双击均分。空间不足时只显示当前窗格，放宽后恢复布局。窄于 760 pt 时从左上角打开侧栏。
- **标签**：双击改名，滚轮切换。Agent 报告显示在标签和侧栏，不抢焦点；点击可跳到该标签中优先级最高的报告窗格。`Ctrl+C` 留给正在运行的程序。关闭普通窗格会结束本机 Shell 或 SSH 客户端；关闭托管窗格只断开。关闭含多个窗格的标签、退出仍有运行中终端的窗口需要确认。
- **SSH**：从「SSH 主机」保存显示名、单个目标（如 `dev` 或 `user@host`）和可选端口。点击「连接」才启动系统 OpenSSH，主机验证、密钥与密码提示交给它处理。SSH 窗格分屏会向相同目标建立新连接；新建标签仍是本机 Shell。启动失败不会退回本机提示符。
- **设置**：支持搜索设置和插件、独立切换界面明暗与终端配色，以及字体、行高、光标和回滚行数。可搜索[共享目录](../themes/catalog.json)中的 483 套主题。「主题 → 创建或编辑配色」支持粘贴 Ghostty 配色（限 64 KiB）、草稿预览、命名保存、编辑与确认删除。只导入颜色，忽略其他指令；草稿不会直接改动终端。默认 Catppuccin Mocha、Hack、14 pt，可切换 Maple Mono，字号 8–40 pt。回滚行数仅对新终端生效。偏好保存在本机，读取失败时使用默认值。

### 新建或接入终端

从标签栏 `+` 旁的下拉按钮选择「系统 Shell」「hc」或「Herdr」。点击「新建」开一个新会话；接回驻留终端时，点「刷新列表」，选中后点「接入」。同一窗口内已打开的会话会直接切回原窗格。`+`、新建快捷键和分屏沿用当前后端，不复用原会话 ID。SSH 只在分屏时沿用目标。

- **Herdr Core（hc）**：需本机 `PATH` 上有 `hc`。小橘使用独立命名空间，只列出本应用记录的终端。先保存 UUID 再创建，结果不明确时请从列表接入「待确认」项，不要重复新建。新建的 hc 会话可跟随窗格调整尺寸，重接时采用已有网格。
- **Herdr**：需本机 `PATH` 上有 `herdr` 且已启动服务（SockAPI 协议 ≥ 14）。可创建工作区或接入现有窗格，按服务端的可见 ANSI 快照显示，不改变 Herdr 的焦点或网格，不执行服务接管。
- **托管输入**：点击画面直接键入，`Shift+Tab` 回到输入框，支持中文、粘贴和编辑草稿。「发送文本」不附加回车，Enter 或「发整行」才提交。查找、选区、回滚操作和 AI 引用选区目前仅支持普通 Shell 和 SSH。

## 桌面插件

从侧栏打开「终端工具」，点「管理插件」可直接打开「终端设置 → 插件」。全部停用时仍可从这里重新启用。

- **文件传输**默认开启。本机直接引用路径；SSH 可浏览目录、引用远端路径和双向传输；鸣台直连仅支持单独授权的上传。
- **番茄钟**默认开启。可设置时长和轮数，关闭工具后侧栏继续倒计时，到时在应用内提醒。运行状态仅保留在当前窗口中；停用或退出会结束计时。
- **AI 对话**默认关闭。可直接连接用户配置的模型服务，支持获取模型、测试连接、多轮流式问答、停止、复制与清空。
- **会话诊断**默认关闭。显示本机工作区与运行环境信息。手动复制仅导出数值和空值，不读取终端文本、命令、目录或连接目标。
- **离线听写**默认关闭。桌面端只使用 TinyASR。在本机安装语言包后，可向 AI 对话草稿添加听写文字。

插件的 `desktop/entry.tsx`、`desktop/settings.tsx` 和 `desktop/runtime.rs` 放在各自的 [插件目录](../../src/plugins/)中。注册表从 `plugin.json` 和成对的桌面入口生成。TSX 编译进 NSH bundle，Rust 适配器静态编入桌面扩展，使用 `neko_plugin::Runtime`（Rutis）。不加载 Web 页面、外部脚本或第三方动态插件包。

### 文件传输

选中目标窗格，从「终端工具 → 文件传输」、右上角「终端操作」或拖入文件开始。Linux 鸣台直连在远程终端的输入区用回形针或拖入。选择和拖入都不会自动上传或输入命令。

| 当前终端 | 文件如何处理 | 路径如何使用 |
| --- | --- | --- |
| 本机 Shell | 直接引用，不复制、不上传 | 插入当前终端 |
| 本机 hc / Herdr | 直接引用本机文件 | 加入可编辑的输入框 |
| 从「SSH 主机」连接 | 独立 SFTP 连接，支持选目录上传和下载另存 | 引用已有文件或已确认上传的远端绝对路径 |
| Linux 鸣台直连 | 共享端单独批准，上传至该登录用户的 `~/MingUploads/` | 远端确认保存并核对摘要后，加入远程输入框 |

**SSH 文件操作**需要目标已受信任、支持 SFTP、可用公钥免交互登录（`BatchMode=yes`、`StrictHostKeyChecking=yes`）。不复用终端密码，不支持代理或跳板。留空或相对地址以 SFTP 登录目录为基准，不跟随 Shell 的 `cd`。在本机终端内手输 `ssh` 或二次跳转不会改变文件目标。

- **上传**：选择或拖入本机文件，点「浏览目录 → 使用此目录」或填写已存在的远端目录，核对后点「上传」。也可以先在「浏览远端」中「设为上传目录」，再选本机文件。
- **引用远端文件**：点「浏览远端」，选文件后点「引用路径」。只生成路径预览，不下载文件。超过 64 MiB 的文件也可引用。
- **下载**：选择远端文件，点「下载到本机」，在系统对话框选一个新文件名。先写入同目录临时文件，核对类型、大小和可用的修改时间后再保存。不自动打开，不把本机路径发给远端。
- **目录范围**：支持返回登录目录、上一级、输入地址、刷新和筛选当前列表。每次最多检查 2048 条目录记录，跳过符号链接、特殊文件和不支持的名称。不支持批量、递归或远端编辑。

**鸣台直连**不提供浏览或下载。在 WebShell 共享端批准配对时，除允许操作外，还要勾选上传。查看端须获得当前终端控制权，且共享端确认收件目录可用。目标需非 root 登录用户、Python 3 和 `/proc`。旧版直连仍可按原权限使用终端，但不提供上传；只有操作权限时，回形针仅显示条件说明。

**传输限制**：每次一个不超过 64 MiB 的普通文件，不接受目录或符号链接，不覆盖同名文件。取消、断开或撤权不会自动重传。若已进入最后提交阶段但没有收到确认，请先到目标目录核对。

**使用路径**：可复制原始路径，或选择 Bash / Zsh / sh、Fish、PowerShell、CMD，核对引号预览后再插入。无法安全引用时只能复制。插入不自动按回车，加入输入框不会发送；上传失败不会退回本机路径。

### AI 对话

1. 在「终端设置 → 插件」启用 **AI 对话**，打开「终端工具 → AI 对话」。选择 OpenAI 兼容（Chat Completions）、OpenAI Responses 或 Anthropic（Messages）。
2. 填写可信的服务基础地址（含所需版本前缀，如 `/v1`）。远端须使用 HTTPS 并填写 API 密钥。本机 `localhost`、`127.0.0.1`、`[::1]` 可使用 HTTP 和空密钥。例：已在本机运行的兼容服务 `http://127.0.0.1:11434/v1`。不接受 URL 内的账号密码、查询参数或片段，不跟随重定向，不读取代理环境变量。
3. 输入或获取模型。**测试连接**会向所选模型发送一条简短测试请求，可能产生费用。也可直接开始对话。仅点击获取、测试或发送才发出模型请求。Enter 发送，Shift+Enter 换行。
4. 「记住配置」经确认后只保存类型、地址和模型。勿在地址或模型字段填写密钥。API 密钥和对话只在当前窗口使用；更改服务或地址、禁用插件、退出窗口会清除它们。关闭工具不等于停止生成；手动停止会取消本地请求，不保证供应商停止计费。

**引用终端报错**：在当前窗格选中文字，打开 AI 对话，点「引用选区」。选区只会加到可编辑的草稿里，不会自动发送。无选区或超过长度限制时保留原草稿，不会改读整屏或剪贴板。请先检查敏感信息再发送，自动脱敏只能覆盖部分常见格式。

聊天发送本次消息和最近最多 6 轮完整问答，包括已发送的引用（单条问题限 16 KiB，桥接请求限 96 KiB，回复文本限 64 KiB）。不自动读取或附带终端内容，不向 PTY 写入模型输出，不调用工具。服务端的数据处理取决于所选供应商。

### 离线听写（TinyASR）

1. 在「终端设置 → 插件」开启 **离线听写** 和 **AI 对话**。仅启用不会下载模型或打开麦克风。
2. 打开「终端工具 → 离线听写」，搜索语言并下载，或从本机导入[官方清单](../../src/plugins/tinyasr/models.json)中的 `.tzf.gz` / `.tzf`。共 38 个语言包，按需安装一个。替换前先校验文件大小、SHA-256 和实际可加载的语言，失败保留原包。中文简繁等同包语言可直接切换。
3. 配置好 AI 对话后，在消息框下点「听写」。使用系统默认麦克风，最长 60 秒。点「完成」或录满后在本机识别，文字追加到可编辑草稿，**不会自动发送或执行**。点「取消」、切出对话或关闭工具会放弃本次听写。

听写本身不需要 API 密钥。音频只在内存和本地解码进程的管道中传递，不写入文件，不上传；**主动发送**的草稿文字会交给所配置的 AI 服务。模型保存在应用数据目录 `asr/tinyasr/`，停用插件不会删除模型，需在听写工具中确认移除。

## 开发

已验证的组合：NSH CLI / `nsh-core` 0.10.1、`nsh-ui` 0.1.0（TSX 模块名 `nsh-longbridge`）、`nsh-icon` 和 `nsh-icon-lucide` 0.2.6、`nsh-ghostty` 0.10.0。不要直接套用鸣台的 NSH 版本。需要 Rust、Zig（本地使用 0.17.1）以及 NSH 的 Linux 原生构建依赖。首次构建 `ghostty-vt-sys` 时还需要可用的上游源码和依赖缓存或网络。

在仓库根目录检查注册表，再构建原生端：

```sh
# 新增、删除桌面入口或修改清单后，先运行 npm run plugins:generate
npm run plugins:check
node --test scripts/plugin-catalog.test.mjs
cd remoted/native
cd ext/neko-terminal-native
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cd ../..
nsh check
nsh test
nsh build
```

`nsh build` 只生成应用 bundle。桌面运行 `nsh dev` 会启动真实 Shell。UI 约定见 [DESIGN.md](DESIGN.md)。构建验证见 [Linux / macOS](UNIX.md)、[Windows x64](WINDOWS.md) 和 [Android ARM64](ANDROID.md)。

Linux 编译还需 ALSA 开发包（如 `libasound2-dev`）。听写复用独立的 [Rust 解码器](../../crates/tinyasr-cli/)，不调用系统 PATH 中的工具。调试时在仓库根目录运行 `cargo build --locked --release -p neko-tinyasr`，把 `target/release/neko-tinyasr[.exe]` 放在实际运行的桌面宿主旁。仅执行 `nsh package` 不会带上解码器：上述桌面验证脚本已包含补包步骤，手动打包时在 `remoted/native` 执行 `python3 tools/tinyasr.py --target linux --out out`（按平台换成 `windows` 或 `macos`）。请在签名前完成，随包保留解码器和许可，语言包不预装。

Linux 可用 Python 3、python-xlib、Pillow、Xvfb 和 XTEST 在**专用虚拟显示器**验收实际 GTK 窗口。以下示例使用 NSH 0.10.1 源码 CLI 生成的 Linux host 清单，最后一个参数为可选截图目录。不要在日常桌面运行输入脚本。

```sh
cargo build --manifest-path .nsh/rust/linux-host/Cargo.toml --target-dir "$PWD/target"
xvfb-run -a -s '-screen 0 1280x900x24' env NEKO_ISOLATED_XVFB=1 python3 tools/linux/smoke.py "$(mktemp -d)"
# 另起一个隔离窗口，使用环回模拟服务验证连接测试、流式对话和手动引用，无需真实密钥。
xvfb-run -a -s '-screen 0 1280x900x24' env NEKO_ISOLATED_XVFB=1 python3 tools/linux/smoke.py --chat "$(mktemp -d)"
```

## 验收和边界

- `LocalTerminal` 只连接自己创建的 PTY。Ghostty 是该 PTY 的唯一实时应答端。剪贴板必须由用户显式复制/粘贴，禁用 OSC 52 读写。Linux GTK + Xvfb 覆盖双 Shell、目录、后台 DSR、窗口尺寸与字号、配色、剪贴板、分屏与提升、查找、OSC 7501 跳转、插件管理与计时、焦点、Ctrl+C、退出及取消关窗。Windows 和 macOS 图形交互、中文 IME、读屏、移动端真机仍待验收。
- `Replay.fixture.tsx` 才会加载 `src/session/replay.ts` 中的 100×30 固定样本。回放可切换主屏/备用屏及放大平移，不是真实会话，不是应用首页。
- `SharedScreen` 只观察字节。TSX 的 `begin` / `applyLayout` / `observe` / `clear` 仅操作本地预览；接入授权流后由 Rust 持有订阅，断开或撤权清屏，忽略旧连接回调。共享 VT 只遵循来源布局，窗口缩放不产生 PTY resize。回放和观察端不应答探测、不操作剪贴板、不访问 Kitty 文件或共享内存。真实共享 PTY 的唯一应答端仍是服务端。

## Linux 绿色版：可选的鸣台联动

1. 在自己的非共享可写目录完整解压，保留 `neko-terminal` 旁的 `nsh/`。路径可含中文和空格。不要改名、套 Shell 脚本或使用符号链接。暂不支持把 AppImage 外壳与 FUSE 挂载内的进程当成同一文件，可先解压运行。
2. 普通启动不提示或自动注册。需要联动时，在「终端设置 → 鸣台联动」检查、注册、修复或取消关联。仅写用户的 XDG 目录，默认 `~/.local/share/applications/com.lazycat.neko.terminal-portable.desktop`，通过 GIO 设为 `x-scheme-handler/neoko-terminal` 的默认处理程序。注意程序叫 **neko**，协议是 **neoko**。取消关联不影响本机终端。
3. 绿色版要求鸣台 Linux 桌面 **0.1.46+**、官方 `neko-terminal` V2 插件 **2.0.1+**（需手动安装并启用）。在鸣台注册 `ming://`。两边分别检查对方程序路径和 SHA-256，和可信来源核对后才确认信任。**本机指纹固定不是发行者签名**；仅注册不可信。移动、覆盖或升级后需修复关联并重新核对，可随时撤销。
4. 在已部署的 WebShell 中显式共享一个受支持的普通窗格，鸣台连接同一网络。点击鸣台相应设备入口，交接验证通过后小橘才会显示「远程终端」。打开面板输入 WebShell 生成的临时配对码，核对两边指纹、由所有者批准，再主动连接。默认只读；断开不会关闭来源 PTY。
5. 即使已获操作授权，仍须单独「申请控制」。获得当前终端控制权后，可用快捷键、发送文本或发整行，或显式开启「实时输入」。`Shift+Tab` 或失焦退出实时输入，中文输入法和粘贴请用文本框。撤销、停止共享或关闭客户端后需按提示重新配对。

NSH 单实例把冷启动参数和热启动事件交给 Rust，只接受 `neoko-terminal://open/v1/<UUIDv4>`。通过同 UID 的一次性 abstract Unix socket 交接（10 秒，最多 2 KiB）；校验 `SO_PEERCRED`、进程启动标识、可执行文件及 NSH 清单与 bundle，兼容原系统包。只保留临时路由提示，不携带凭据或命令，不因 URI 自动连接或改变本机标签。Rust 重新绑定唯一 UP 的 `/24` TUN，使用独立配对、设备与发布租约绑定的认证通道；观察端不改变共享网格、不回答终端探测。切网、撤权或断开会清除远程内容和待发输入。

[隔离交接与双节点验收](../../tests-auto/ming-terminal/README.md)不等同于两款正式桌面包联装。已打包目录的普通用户测试可在专用 Xvfb 下运行 `NEKO_ISOLATED_XVFB=1 python3 tools/linux/portable.py /绝对路径/neko-terminal`，需要 `dbus-run-session`、GIO、XTEST；脚本使用独立 HOME，不要在日常桌面运行。
