# 小橘终端 · NSH 原生端

**桌面启动即进入本机 Shell。** Linux、Windows、macOS 共用 TSX 工作区。本机终端不要求安装鸣台、联网、登录、配对或选择 LightOS。每个标签独占一个系统 PTY（Windows 为 ConPTY）和 Ghostty VT，切换标签保留进程、目录和滚动历史。程序退出保留末屏和退出码；关闭标签会结束对应的本机终端。关闭窗口时若仍有运行中的终端，需要确认。

这是与 `../client/` 并存的开发版本，只实现了本机 Native PTY，尚未迁移 hc、Herdr 或连接真实远程会话。Android 仍是远程客户端，当前打开显示「未连接」，不提供本机 Shell。开发应用使用独立 ID `com.lazycat.neko.terminal`，不注册 URI，不替换旧版和配对数据。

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

`nsh build` 只生成应用 bundle。桌面运行 `nsh dev` 会启动真实 Shell。UI 约定见 [DESIGN.md](DESIGN.md)。非发布验包见 [Windows x64](WINDOWS.md) 和 [Android ARM64](ANDROID.md)。

Linux 可用 Python 3、python-xlib、Pillow、Xvfb 和 XTEST 在**专用虚拟显示器**验收实际 GTK 窗口。以下示例使用 NSH 0.10.1 源码 CLI 生成的 Linux host 清单，最后一个参数为可选截图目录。不要在日常桌面运行输入脚本。

```sh
cargo build --manifest-path .nsh/rust/linux-host/Cargo.toml --target-dir "$PWD/target"
xvfb-run -a -s '-screen 0 1280x900x24' env NEKO_ISOLATED_XVFB=1 python3 tools/linux/smoke.py "$(mktemp -d)"
```

## 验收和边界

- `LocalTerminal` 仅连接自己创建的独立本机 PTY。Ghostty 是这个 PTY 的实时应答端。系统剪贴板必须由用户显式复制/粘贴，禁用 OSC 52 读写。Linux GTK + Xvfb 覆盖双 Shell、目录、后台 DSR、窗口尺寸与字号、配色、剪贴板、焦点、Ctrl+C、退出及取消关窗。Windows 和 macOS 图形交互、中文 IME、读屏、移动端真机仍待验收。
- `Replay.fixture.tsx` 才会加载 `src/session/replay.ts` 中的 100×30 固定样本。回放可切换主屏/备用屏及放大平移，不是真实会话，不是应用首页。
- `SharedScreen` 只观察字节。TSX 的 `begin` / `applyLayout` / `observe` / `clear` 仅操作本地预览；接入授权流后由 Rust 持有订阅，断开或撤权清屏，忽略旧连接回调。共享 VT 只遵循来源布局，窗口缩放不产生 PTY resize。回放和观察端不应答探测、不操作剪贴板、不访问 Kitty 文件或共享内存。真实共享 PTY 的唯一应答端仍是服务端。

## Linux 交接接收端（独立测试）

鸣台协议**只用于自动发现 LightOS 控制入口**，不传终端数据，不授予控制权，不改变本机标签、焦点或尺寸。`ext/neko-terminal-native/src/handoff.rs` 是 Rust 接收模块，未接入 NSH 启动或 TSX。它只接受 `neoko-terminal://open/v1/<UUIDv4>`（Scheme 拼写与鸣台一致），通过一次性 abstract Unix socket 收取目标描述。读前和读后均核对对端 UID、`/proc/<pid>/exe` 与 root 管理的 `/usr/bin/ming` 或 `/opt/ming/ming` 的设备号和 inode。普通用户可写的便携安装不符合条件。

消息上限 2 KiB，连接、读取与验证合计限时 10 秒。检查请求编号、字段、端点和唯一 UP 的 `/24` TUN 后，仅返回临时路由提示 `RoutingHint`。它不是身份、配对凭据或授权。模块不会拨号、打开会话或发送输入。未来传输层仍需重新检查接口、对端、租约及小橘授予的权限。见[隔离交接验收](../../tests-auto/ming-terminal/README.md#linux-桌面交接)。
