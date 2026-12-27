# 小橘终端 · NSH 原生端

这里是新版客户端的 **Linux 只读回放验收页**，与 `../client/` 独立。窗口中的命令、`stty size` 结果和中文输出来自固定字节样本，不是 Shell。回放页没有网络、输入、配对、凭据或系统 URI 注册，不作为已安装的控制端向鸣台声明能力。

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

`nsh build` 是应用 bundle 构建，不代表已制作安装包。UI 约定见 [DESIGN.md](DESIGN.md)。

## 验收和边界

- `src/session/replay.ts` 提供 100×30 的主屏和备用屏回放。点击「进入全屏程序」，缩窄窗口，检查右下角标记；选择「返回命令行」后原中文内容应恢复。可用 Tab、Enter 操作按钮。当前小窗口缩放整个网格，字体会变小。
- `SharedScreen` 只观察字节。`begin` 建立新流；只有收到共享布局后才用 `applyLayout` 修改 VT；`observe` 不向外转发引擎事件，`clear` 丢弃画面。窗口大小只控制绘制比例，不产生 PTY resize。禁用剪贴板读写，不启用 Kitty 文件、临时文件或共享内存介质。真实终端的探测响应仍只能在服务端实时输出路径生成。
- 已在无头测试中覆盖明暗主题、窄窗和键盘操作；Linux GTK host 在 Xvfb 下验证了切屏、缩窗、还原和键盘切屏。桌面系统主题切换、IME、读屏、真实会话及安装包仍待实机验收。隧道实验见 [独立探针](../../tests-auto/ming-terminal/README.md)。

## Linux 交接接收端（独立测试）

`ext/neko-terminal-native/src/handoff.rs` 是 Rust 接收模块，未接入 NSH 启动或 TSX。它只接受 `neoko-terminal://open/v1/<UUIDv4>`（Scheme 拼写与鸣台一致），通过一次性 abstract Unix socket 收取目标描述。读前和读后均核对对端 UID、`/proc/<pid>/exe` 与 root 管理的 `/usr/bin/ming` 或 `/opt/ming/ming` 的设备号和 inode。普通用户可写的便携安装不符合条件。

消息上限 2 KiB，连接、读取与验证合计限时 10 秒。检查请求编号、字段、端点和唯一 UP 的 `/24` TUN 后，仅返回临时路由提示 `RoutingHint`。它不是身份、配对凭据或授权。模块不会拨号、打开会话或发送输入。未来传输层仍需重新检查接口、对端、租约及小橘授予的权限。见[隔离交接验收](../../tests-auto/ming-terminal/README.md#linux-桌面交接)。
