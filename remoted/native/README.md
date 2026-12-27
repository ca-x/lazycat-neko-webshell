# 小橘终端 · NSH 原生端

**桌面启动即进入本机 Shell。** Linux、Windows、macOS 共用 TSX 工作区。本机终端不要求安装鸣台、联网、登录、配对或选择 LightOS。每个标签独占一个系统 PTY（Windows 为 ConPTY）和 Ghostty VT，切换标签保留进程、目录和滚动历史。程序退出保留末屏和退出码；关闭标签会结束对应的本机终端。关闭窗口时若仍有运行中的终端，需要确认。

这是与 `../client/` 并存的[独立原生版](https://github.com/ca-x/lazycat-neko-webshell/releases/tag/neko-terminal-v0.1.0)，应用 ID 为 `com.lazycat.neko.terminal`，不会迁移旧版配对数据。Linux 已接入可选的鸣台交接与远程面板，**不是完整的远程交互终端**。Windows、macOS 暂为本机 Native PTY，hc、Herdr 未迁移；Android 目前只有「未连接」页，不提供本机 Shell。

## 桌面操作

| 操作 | Linux / Windows | macOS |
| --- | --- | --- |
| 新建 / 关闭标签 | Ctrl+Shift+T / W | Cmd+T / W |
| 上一个 / 下一个标签 | Ctrl+PageUp / PageDown | Ctrl+PageUp / PageDown |
| 复制选区 / 粘贴 | Ctrl+Shift+C / V | Cmd+C / V |
| 放大 / 缩小 / 还原 | Ctrl+= / − / 0 | Cmd+= / − / 0 |
| 设置 | Ctrl+, | Cmd+, |

`Ctrl+C` 留给正在运行的程序。窄于 760 pt 时从左上角打开侧栏。设置中可单独调整界面外观（跟随系统、浅色、深色）和终端配色，从[共享目录](../themes/catalog.json)搜索 483 套主题。默认 Catppuccin Mocha、Hack、14 pt，可切换 Maple Mono，字号范围 8–40 pt。偏好保存在本机，不等待网络；读取失败仍可使用默认终端。

## 开发

已验证的组合：NSH CLI / `nsh-core` 0.10.1、`nsh-ui` 0.1.0（TSX 模块名 `nsh-longbridge`）、`nsh-icon` 和 `nsh-icon-lucide` 0.2.6、`nsh-ghostty` 0.10.0。不要直接套用鸣台的 NSH 版本。需要 Rust、Zig（本地使用 0.17.1）以及 NSH 的 Linux 原生构建依赖。首次构建 `ghostty-vt-sys` 时还需要可用的上游源码和依赖缓存或网络。

在本目录执行：

```sh
cd ext/neko-terminal-native
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cd ../..
nsh check
nsh test
nsh build
```

`nsh build` 只生成应用 bundle。桌面运行 `nsh dev` 会启动真实 Shell。UI 约定见 [DESIGN.md](DESIGN.md)。构建验证见 [Windows x64](WINDOWS.md) 和 [Android ARM64](ANDROID.md)。

Linux 可用 Python 3、python-xlib、Pillow、Xvfb 和 XTEST 在**专用虚拟显示器**验收实际 GTK 窗口。以下示例使用 NSH 0.10.1 源码 CLI 生成的 Linux host 清单，最后一个参数为可选截图目录。不要在日常桌面运行输入脚本。

```sh
cargo build --manifest-path .nsh/rust/linux-host/Cargo.toml --target-dir "$PWD/target"
xvfb-run -a -s '-screen 0 1280x900x24' env NEKO_ISOLATED_XVFB=1 python3 tools/linux/smoke.py "$(mktemp -d)"
```

## 验收和边界

- `LocalTerminal` 仅连接自己创建的独立本机 PTY。Ghostty 是这个 PTY 的实时应答端。系统剪贴板必须由用户显式复制/粘贴，禁用 OSC 52 读写。Linux GTK + Xvfb 覆盖双 Shell、目录、后台 DSR、窗口尺寸与字号、配色、剪贴板、焦点、Ctrl+C、退出及取消关窗。Windows 和 macOS 图形交互、中文 IME、读屏、移动端真机仍待验收。
- `Replay.fixture.tsx` 才会加载 `src/session/replay.ts` 中的 100×30 固定样本。回放可切换主屏/备用屏及放大平移，不是真实会话，不是应用首页。
- `SharedScreen` 只观察字节。TSX 的 `begin` / `applyLayout` / `observe` / `clear` 仅操作本地预览；接入授权流后由 Rust 持有订阅，断开或撤权清屏，忽略旧连接回调。共享 VT 只遵循来源布局，窗口缩放不产生 PTY resize。回放和观察端不应答探测、不操作剪贴板、不访问 Kitty 文件或共享内存。真实共享 PTY 的唯一应答端仍是服务端。

## Linux 绿色版：可选的鸣台联动

1. 在自己的非共享可写目录完整解压，保留 `neko-terminal` 旁的 `nsh/`。路径可含中文和空格。不要改名、套 Shell 脚本或使用符号链接。暂不支持把 AppImage 外壳与 FUSE 挂载内的进程当成同一文件，可先解压运行。
2. 首次启动确认注册，或在设置中检查、注册、修复、取消关联。仅写用户的 XDG 目录，默认 `~/.local/share/applications/com.lazycat.neko.terminal-portable.desktop`，通过 GIO 设为 `x-scheme-handler/neoko-terminal` 的默认处理程序。注意程序叫 **neko**，协议是 **neoko**。拒绝或取消不影响本机终端。
3. 绿色版要求鸣台 Linux 桌面 **0.1.46+**、官方 `neko-terminal` V2 插件 **2.0.1+**（需手动安装并启用）。在鸣台注册 `ming://`。两边分别检查对方程序路径和 SHA-256，和可信来源核对后才确认信任。**本机指纹固定不是发行者签名**；仅注册不可信。移动、覆盖或升级后需修复关联并重新核对，可随时撤销。
4. 在已部署的 WebShell 中显式共享一个已有 LightOS 普通窗格，鸣台连接同一网络。点击鸣台相应设备入口后，在小橘打开「远程终端」，输入 WebShell 生成的临时配对码，核对两边指纹、由所有者批准，再主动连接。默认只读。有操作授权时仍须申请控制，当前通过输入栏按行发送。撤销、停止共享或关闭客户端后需按提示重新配对。断开不会关闭来源 PTY。

NSH 单实例把冷启动参数和热启动事件交给 Rust，只接受 `neoko-terminal://open/v1/<UUIDv4>`。通过同 UID 的一次性 abstract Unix socket 交接（10 秒，最多 2 KiB）；校验 `SO_PEERCRED`、进程启动标识、可执行文件及 NSH 清单与 bundle，兼容原系统包。只保留临时路由提示，不携带凭据或命令，不因 URI 自动连接或改变本机标签。Rust 重新绑定唯一 UP 的 `/24` TUN，使用独立配对、设备与发布租约绑定的认证通道；观察端不改变共享网格、不回答终端探测。切网、撤权或断开会清除远程内容和待发输入。

[隔离交接与双节点验收](../../tests-auto/ming-terminal/README.md)不等同于两款正式桌面包联装。已打包目录的普通用户测试可在专用 Xvfb 下运行 `NEKO_ISOLATED_XVFB=1 python3 tools/linux/portable.py /绝对路径/neko-terminal`，需要 `dbus-run-session`、GIO、XTEST；脚本使用独立 HOME，不要在日常桌面运行。
