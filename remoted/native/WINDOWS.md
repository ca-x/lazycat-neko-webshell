# 小橘终端 · Windows x64 构建验证

在 GitHub Actions 手动运行 **Verify Neko native Windows x64**（仅 `workflow_dispatch`）。
工作流在 `windows-2025` 上完整检出仓库，只有 `contents: read`，不保留 Git 凭据。
它构建应用自己的 `x86_64-pc-windows-msvc` runner，不签名、不自动发版。
默认验证使用较低优化级别、关闭 runner 的 LTO，不上传产物。勾选 `package`（本地：追加
`--release`）则保留 NSH runner 的发布优化，工作流只上传通过验证的 ZIP，保留 3 天。

本机 Shell 使用 ConPTY。使用 SSH 和 SFTP 需安装系统 OpenSSH 客户端（`System32\OpenSSH\ssh.exe`）。
本机引用保留 Windows 路径；SSH 窗格通过独立的 SFTP 连接[浏览和新建目录、预览文本、批量上传和下载](README.md#文件传输)，需要受信任的目标和免交互公钥登录。引用已有文件或上传结果时使用远端绝对路径，按目标 Shell 选择引号。下载通过系统另存对话框保存新文件，不将本机盘符路径贴到远端。
hc 与 Herdr 是可选的本机后端，分别需要 `PATH` 上的 `hc.exe` 或 `herdr.exe`，后者需已有运行中的服务。可分别保存和恢复驻留会话布局。Windows 尚不提供 Zellij 或 Linux 鸣台直连。

## 在 Windows 上复现

准备 Python 3.11+、Rust 1.101.0 MSVC、Visual Studio 的 x64 C++ 工具和 Windows SDK。
使用 [NSH v0.10.1](https://github.com/longbridge/nsh/releases/tag/v0.10.1) 的
`nsh-windows-x86_64.zip`，按[工作流](../../.github/workflows/neko-native-windows.yml)
校验 SHA-256，只需其中的 `nsh/bin/nsh.exe`。在 x64 Developer PowerShell 中从仓库根目录执行：

```powershell
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-msvc'
python remoted/native/tools/windows/verify.py --nsh (Get-Command nsh.exe).Source
```

`--nsh` 也可以直接指定解压后的可执行文件。首次需要下载 Cargo 依赖、NSH 模块、
NSH 选定的 TypeScript 和 Ghostty 归档。脚本不修改全局工具链配置。可用 `--work` 指定
**不存在**的短目录，默认在系统临时目录新建；开头打印其位置，结束后可自行删除。

1. 按仓库层级暂存 `remoted/native`、`remoted/{Cargo.toml,Cargo.lock,protocol,transport,direct,themes}`，
   保留工作区成员和版本继承关系。Cargo 解析依赖时需要 `remoted/direct`，但 Windows
   目标不链接 Linux 直连客户端。旧客户端只读取 `client/src/ui/theme.json` 与 `client/src/ui/icons/agents/`。
   还要保留 `crates/{program-status,plugin,hc-client}`、`src/plugins/{ai_chat,file_transfer,pomodoro,terminal_diagnostics,tinyasr,white_noise,zellij}`、
   `src/plugin/asr/model.rs`、`src/herdr/native_input.rs`、`src/herdr_socket_contract.json`、
   `remoted/host/src/hc/{launch.rs,fixture.py}`、`remoted/host/src/herdr/transport.rs`、
   `src/frontend/src/{herdr-activity,herdr-agent-icons}.ts`，从 `src/frontend/public/fonts` 复制三个 TTF 和各自的许可。不复制 `.nsh`、
   `target`、本地 Cargo 配置或旧客户端代码。
2. Windows 执行扩展的 `cargo test --locked`（含真实 `cmd.exe` / ConPTY 的双会话、退出和
   关闭测试），再执行 `nsh check` 和 `nsh package --target windows`。
3. `tools/tinyasr.py` 从仓库根工作区构建 `neko-tinyasr.exe`，加上四份许可后重建 ZIP；若 NSH 已生成安装程序，也用 Inno Setup 重新编译。语言包不预装。
4. 检查解码器及其许可、`out/neko-terminal.zip` 的 CRC、AMD64 PE32+
   GUI 程序、应用名 `neko-terminal`、ID `com.lazycat.neko.terminal`、版本、bundle、
   由 `assets/neko.png` 生成的 ICO，以及 Agent SVG、`themes/catalog.json`、字体和许可的逐字节内容。工作流还核对 EXE
   内嵌的产品名和版本。不会启动 GUI 或安装程序；实际窗口、输入法和终端交互仍需实机验收。

## Linux 交叉验证

使用同版本的 Linux NSH CLI 和 Rust，准备宿主 ALSA 开发包（`libasound2-dev`）、 `x86_64-pc-windows-msvc` 标准库、
`cargo-xwin`（验证用 0.25.0）、`clang-cl`、`lld-link`、Windows SDK/CRT 及 Zig 0.17.1。
先按 `cargo-xwin` 的说明准备好已获许可的 SDK 缓存；`XWIN_CACHE_DIR` 可指定缓存目录。

```sh
ZIG="$(command -v zig)" python3 remoted/native/tools/windows/verify.py --nsh "$(command -v nsh)"
```

交叉模式用 `cargo xwin test --locked --target x86_64-pc-windows-msvc --no-run`
编译并链接测试程序，随后由 NSH 构建真实 Windows runner 和 ZIP，执行同一组包检查。
额外逐字节比对 ZIP 中的 EXE 与 Cargo 构建的 runner。它不会运行 Windows 测试程序，
也不能替代 Windows 上写入和检查 EXE 资源的步骤。

## Ghostty 与 Rust 锁

- `nsh-core` 0.10.1、`nsh-ghostty` 0.10.0、`ghostty-vt[-sys]` 0.9.0+ghostty-vt.1.0.1。
  默认按 [ghostty-vt-sys 的 MSVC 说明](https://docs.rs/crate/ghostty-vt-sys/0.9.0+ghostty-vt.1.0.1)
  使用 `GHOSTTY_VT_PREBUILT_MSVC=1`。官方 Windows x64 静态库归档名含 `windows-gnu`，
  Rust 目标仍是 MSVC。必须使用 LLD（Windows 为 `rust-lld`，交叉为 `lld-link`）；
  微软 `link.exe` 会报 LNK1143。默认的 Windows 验证无需安装 MinGW 或 Zig。
- 原生 Windows 可用 `--from-source` 和 Zig **0.17.1** 走源码构建。Linux 上 Zig 仅为
  本机 NSH `describe` 编译宿主依赖，绝不把 Linux 库传给 Windows。Linux 下直接用 Zig
  构建 MSVC 版 VT 不能自动使用 xwin 的 SDK 头文件，因此不提供此组合。
- `GHOSTTY_RELEASE_DIR` 可指向[官方归档](https://release.files.ghostty.org/libghostty-vt/1.0.1/)
  所在目录。默认 Windows 需要 `ghostty-vt-1.0.1-x86_64-windows-gnu.zip`；源码构建
  需要 `libghostty-vt-1.0.1.tar.gz` 和 `libghostty-vt-1.0.1-deps.tar.gz`，Linux 交叉
  需要三者。crate 的 `GHOSTTY.lock` 校验 SHA-256，Zig 使用随版本固定的依赖。
- `nsh.lock` 锁模块，扩展的 `Cargo.lock` 锁独立测试；两者都不锁 NSH 临时生成的
  Cargo 工作区。图标模块的 `nsh-core >=0.7` 曾额外解析出 0.11.1，导致 `Registry`
  类型冲突（E0308）。脚本在暂存区用 `tools/windows/runner.lock` 预置
  `.nsh/rust-describe/Cargo.lock`，检查只有一份指定版本，并拒绝构建过程中三份锁的变化。
  依赖变更时，审查暂存区生成的锁；如出现双版本，可在该生成目录执行
  `cargo update -p nsh-core@0.11.1 --precise 0.10.1`（按实际重复版本选择），再用
  `cargo tree --locked --target x86_64-pc-windows-msvc --manifest-path windows-app/Cargo.toml`
  核对。仅同步审核过的 `Cargo.lock` 到 `tools/windows/runner.lock`，不要复制含本机路径的
  生成清单。换新目录重跑验证。
