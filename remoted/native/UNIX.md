# macOS ARM64 / Linux x64 原生端验证

在 GitHub Actions 中手动运行 [Verify Neko native Unix desktops](../../.github/workflows/neko-native-unix.yml)。
两个任务分别在 `macos-15`（Apple Silicon）和 `ubuntu-24.04`（x86-64）原生构建，不交叉编译。
仅支持 `workflow_dispatch`，不会自动发布。默认不上传；勾选 `package`（本地追加 `--release`）使用 NSH 的发布优化并上传已验收的压缩包，保留 3 天。

## 本机复现

准备 Python 3.11+（CI 使用 3.12）、Rust 1.101.0 和 [NSH 0.10.1](https://github.com/longbridge/nsh/releases/tag/v0.10.1)。
下载 `nsh-macos-arm64.tar.gz` 或 `nsh-linux-x86_64.tar.gz`，按工作流校验 SHA-256，
只解压 `nsh/bin/nsh`。不要使用预编译的通用应用 runner。

- macOS：安装 Xcode，确保 `clang`、`sips`、`iconutil`、`lipo` 可用。Ghostty 默认使用校验过的 XCFramework。
- Linux：安装 Zig 0.17.1 和工作流列出的 Clang、ALSA（`libasound2-dev`）、GTK 4、WebKitGTK 6、GStreamer 开发包及中日韩字体。
  `ZIG` 可指定 Zig 可执行文件；已有 Ghostty 官方归档时可设置 `GHOSTTY_RELEASE_DIR`。

从仓库根目录运行，`--nsh` 指向上述 CLI。`--work` 必须是仓库外尚不存在的目录；省略时自动创建临时目录并在退出时删除。

```sh
rustup toolchain install 1.101.0 --profile minimal
work="$(mktemp -d)/build"
RUSTUP_TOOLCHAIN=1.101.0 PYTHONDONTWRITEBYTECODE=1 \
  python3 remoted/native/tools/unix/verify.py --nsh "$(command -v nsh)" --work "$work"
```

脚本在独立的源码快照、`HOME`、`NSH_HOME`、`NSH_CACHE` 和 Cargo 构建目录内工作，
复用 Cargo、rustup 缓存，不传入聊天密钥、SSH 代理或桌面会话。构建并非断网沙箱：
需要获取 Cargo 依赖、NSH 模块、TypeScript 和 Ghostty 归档。测试不连接外部 SSH、远程终端或聊天服务。

普通本机 Shell 无需额外安装后端。实际使用 SSH 和 SFTP 时需要 `/usr/bin/ssh`；本机托管终端需要 `PATH` 上的 `hc` 或 `herdr`，Herdr 服务需要先启动。它们均不随桌面包分发。SSH [浏览和双向传输](README.md#文件传输)需要受信任的目标和免交互公钥登录。鸣台直连只在 Linux 上可用，文件授权仅允许上传。

如需运行真实 SFTP 协议测试，请安装本机的 OpenSSH `sftp-server`（Ubuntu：`openssh-sftp-server`）。测试通过管道在临时目录运行该子系统，不启动 SSH 服务或登录任何主机。未找到子系统时跳过这些用例。

## 验证内容

1. 复用 [Windows 脚本](tools/windows/verify.py) 的 `stage()`、资产清单和 `runner.lock`。
   `nsh check` / `nsh package` 和 `nsh test` 使用两个独立的生成工作区，均预置同一份锁。
   模块锁、扩展锁、打包锁不得变化；测试锁仅允许 NSH 生成的 `-hack` 包为宿主合并特性而改变依赖边，
   包、版本、来源和校验值仍须一致。依赖更新时按 [Windows 锁维护说明](WINDOWS.md) 审核，不另建 Unix 锁。
2. 对扩展执行 `cargo test --locked --lib -- local:: managed:: files:: remote:: observer:: session:: plugins::desktop::`。
   托管后端用隔离的会话记录和模拟服务，不发现或修改用户会话。若有 OpenSSH `sftp-server`（Linux CI 安装 `openssh-sftp-server`），用管道和临时目录验证目录浏览、预览、新建目录、多块写入、不覆盖和清理，无需 sshd。Linux 直连测试走加密环回，不建立 TUN。
   桌面插件测试覆盖 Rutis 启停、资源释放、番茄钟、诊断、专注音效和 Zellij。AI Chat 通过 `127.0.0.1:0` 上的临时 TCP 服务
   验证三种协议、流式响应和取消，不使用真实密钥。随后执行 `nsh check`，逐个 `nsh test` 运行
   `App.test.tsx`、`Workspace.test.tsx`、`Protocol.test.tsx`、`Zellij.test.tsx`、`WhiteNoise.test.tsx`、
   `TerminalWorkspace.test.tsx`、`Backends.test.tsx`、`Ssh.test.tsx`、`Remote.test.tsx`、`FileTransfer.test.tsx`、
   `Tools.test.tsx`、`Settings.test.tsx`、`AiChat.test.tsx` 和 `TinyAsr.test.tsx`。
   这些无界面测试模拟宿主交互，AI 和听写使用脚本化回复，不调用真实模型或麦克风；不自动发现其他集成测试。
   为节约 CI 时间和磁盘，在快照内降低测试依赖优化、清理 dev 产物，仅默认验证使用 `runner` 的低优化、无 LTO 配置。
3. `nsh package --target macos --arch arm64` 生成 `out/neko-terminal.app`。检查 `Info.plist` 的麦克风用途说明、
   应用 ID、版本和构建号、ICNS、`Contents/MacOS/nekoterminal` 的 ARM64 Mach-O 及 `Contents/Resources/nsh/`。
4. `nsh package --target linux` 生成 `out/neko-terminal/` 和 `out/neko-terminal.tar.gz`。
   检查 x86-64 ELF、`.desktop`、PNG、`nsh/`、压缩包完整性及其文件内容与目录的一致性。
   两个平台都逐字节比对本次编译的可执行文件、Agent SVG、主题目录 `themes/catalog.json`、三份字体和各自的许可，并检查 `app.json` 及非空的 `bundle.nshc`。

5. 两个平台均通过 `tools/tinyasr.py` 在签名前从仓库根工作区构建并核对 `neko-tinyasr` 和四份许可。
   macOS 将解码器放入 `Contents/MacOS`、许可放入 `Contents/Resources/licenses`；Linux 将 NSH 生成的 `nekoterminal` 改名为 `neko-terminal`，同步更新 `.desktop` 并重建 tar.gz。
   不附带语言包。
6. `--release` 模式下，macOS 对解码器和 `.app` 依次作 ad hoc 签名，保留麦克风权限，执行 `codesign --verify --deep --strict`，再用 `ditto` 生成 `out/neko-terminal.zip`。不是 Developer ID 签名，未经 Apple 公证。

构建验证不启动桌面应用。Linux 绿色版可以另行进行用户级协议测试。窗口、输入法、桌面拖放、真实 SSH 登录、跨设备鸣台联动需另行实机验证；Linux 专用 Xvfb 测试见 [README](README.md)。
