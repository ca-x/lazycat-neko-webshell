# 小橘终端 · Android ARM64 非发布验证

从仓库根目录运行。只验证 `remoted/native`，不需要鸣台、设备或模拟器。

```sh
# 已有 Rust 1.100.1 和 aarch64-linux-android 标准库；只在当前 shell 选择工具链
export RUSTUP_TOOLCHAIN=1.100.1
export ANDROID_HOME=/path/to/Android/Sdk
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.3.13750724"

bash remoted/native/tools/android/verify.sh --check  # Ghostty 强链接 + 扩展 cargo check
bash remoted/native/tools/android/verify.sh          # 包含上述检查，再构建并检查真实 APK
```

- 两种模式都需要 Linux x86_64、Bash、Python 3.12+、curl、GNU tar、C/C++ 工具链、
  Zig **0.17.1**、Rust Android 目标及已安装的 NDK（验证版本 r27d）。仅 `--check`
  不需要 SDK 平台、JDK 或 NSH CLI，设置 `ANDROID_NDK_HOME` 即可指定 NDK。
- 完整验证还需要 NSH CLI **0.10.1**、JDK 21、libclang、SDK Platform 35 和
  Build Tools 36.0.0。工具放在 `PATH` 中，各目录用绝对路径。脚本不会安装 SDK、
  接受许可、切换默认工具链或修改现有 SDK。缺工具时可改用下面的手动工作流。
- 构建在 `TMPDIR` 下的独立快照进行。临时目录包含 `HOME`、NSH 运行时、
  `CARGO_TARGET_DIR`、Zig 缓存、SDK 链接、debug 密钥和 APK，退出时删除。
  沿用 Cargo 下载缓存和 rustup 安装；冷构建需要联网。可用 `CARGO_BUILD_JOBS=2` 限制并发。

## 手动 CI

在 GitHub Actions 选择 **Verify Neko native Android ARM64 → Run workflow**。
[工作流](../../.github/workflows/neko-native-android.yml) 只有 `workflow_dispatch`，
仅需 `contents: read`。在 GitHub 托管的 `ubuntu-24.04` 上完整 checkout，使用预装
SDK、NDK 和 JDK，按 SHA-256 校验 Zig、NSH CLI，再运行同一个完整验证脚本。
缺少指定的 SDK 组件时直接失败，不运行 `sdkmanager`。只看日志，不上传 APK 或签名材料。

## 输入与兼容处理

- `nsh.json`：`name` 为 `neko-terminal`，`id` 为 `com.lazycat.neko.terminal`，
  `localizedNames.zh-Hans` 为 `小橘终端`，`appearance` 为 `system`，
  `theme` 为 `../client/src/ui/theme.json`，`icon` 为 `assets/neko.png`。
  `android.targetSdk` 为 35，`android.allowBackup` 为 `false`。最低 API 用 NSH 默认值 26。
  ABI 由命令行 `--abi arm64-v8a` 限定，不需要在共享清单配置。
- 快照保留 `remoted/Cargo.toml`、`Cargo.lock`、`protocol/`、`transport/` 和 `direct/`，
  以便 Cargo 解析完整工作区。Linux 宿主描述器需要 `remoted/direct`，Android 目标不链接直连客户端。
  只读复用原路径的界面主题、`remoted/client/src/ui/icons/agents/`、`remoted/themes/catalog.json` 和
  `src/frontend/public/fonts/`。宿主描述器和共享 TSX 还需 `crates/{program-status,plugin}`、
  `src/plugins/{ai_chat,pomodoro,terminal_diagnostics,tinyasr}`、`src/plugin/asr/model.rs` 与 `src/frontend/src/{herdr-activity,herdr-agent-icons}.ts`。
  Linux 构建机的 NSH describe 需要 ALSA 开发包（`libasound2-dev`）。不构建旧客户端，Android 目标不启动桌面插件运行时，也不包含桌面录音或解码器。不能只 checkout `remoted/native`。
- `nsh-core` 0.10.1、`nsh-ghostty` 0.10.0、`ghostty-vt` / `ghostty-vt-sys`
  0.9.0+ghostty-vt.1.0.1。该版 `ghostty-vt-sys` 的目标映射不含 Android。
  脚本按 `GHOSTTY.lock` 校验官方源码和依赖，用 Zig 按 Android API 26 和 NDK
  Bionic 构建 ARM64 静态库，再用 NDK Clang `--whole-archive -z defs` 验证全部对象。
  Cargo `links` 覆盖只写入临时配置的 `[target.aarch64-linux-android.ghostty-vt]`。
  NSH 宿主描述器由上游 `build.rs` 单独编译；不能向 Android 提供 Linux `.a`。
- `nsh.lock` 锁定模块，不锁 NSH 生成的 Cargo 工作区。用扩展 `Cargo.lock` 初始化
  临时 `.nsh/rust-describe/Cargo.lock`，避免图标模块另外解析 `nsh-core` 0.11.x，
  造成 `Registry` 类型冲突（E0308）。打包后再核对生成锁中的 ABI 和平台版本。
- 可选：`NEKO_ANDROID_ARCHIVES` 指向本地只读归档目录。支持
  `libghostty-vt-1.0.1{,-deps}.tar.gz`、`nsh-platform-android-0.10.1.crate` 和
  `nsh.lock` 所列 `<name>-<version>.crate`，仍校验摘要，缺失则联网下载。
  离线还需 Cargo 已缓存依赖（`CARGO_NET_OFFLINE=true`）及 NSH 可用的
  TypeScript 7.0.2（`NSH_TSC` 指向其 `tsc`）。

## APK 验证边界

用 `nsh-platform-android` 0.10.1 的 Java 源码生成 `classes.dex`，由
`nsh package --target android --abi arm64-v8a --format apk` 编译应用自己的
`libnsh.so`，不使用预编译原生运行时。NSH 0.10.1 的 `package` 没有 `--debug`；
这里指**临时 debug 密钥签名的验证 APK**，不是 `android:debuggable=true` 的开发会话。
验证用 runner 关闭 LTO、降低优化级别，不代表发布性能或体积。

`check_apk.py` 用 `apksigner` 和临时证书比对签名，用 `zipalign`、`aapt2` 校验对齐、
包名、中文名、SDK 与禁用备份；检查 NSH bundle、DEX、终端配色目录、Hack / Symbols / Maple 字体及
三份许可证。唯一原生库必须是 `lib/arm64-v8a/libnsh.so`，与本次构建一致，
为 Android AArch64 ELF64，LOAD 段按 16 KiB 对齐，动态依赖来自 API 26 平台，
且对应符号表含 `ghostty_terminal_new`。这些检查不代表已在设备上安装或运行 UI。
