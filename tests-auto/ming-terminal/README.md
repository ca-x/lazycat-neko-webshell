# 小橘 × 鸣枢：Linux 隧道探针

这是独立的开发测试，不装进 LPK。自拨只传固定的 `probe`；跨节点只在双方认证后交换加密的 `probe` 和 `ack`。只有显式 `--pty` 会新建临时 Agent 和 PTY 并执行固定测试命令，不接触已有会话。所有模式均不暴露 WebShell 的 8080，不需要 API Key、生产账号或管理员权限。不要用生产 Hub、现有 VPN 或用户凭据运行。

## 运行

- Linux，允许非特权 user、network、PID 和 mount namespace，可打开 `/dev/net/tun`，有 `iproute2`、`unshare`、`nsenter`、Rust 和 Python 3。`./run.sh --inspect` 仅检查当前进程 UID、effective `CAP_NET_ADMIN` 和 TUN 设备可打开性，不创建网卡，**不能**代替创建和连通测试。
- 在鸣枢源码仓库按其构建说明构建 Web 和 Rust，`cargo test --locked -p minghub --no-run`，取含 `api::sdk::web::tests::sdk_web_live` 的单测可执行文件（不是正式服务端）。需要带 `sdk` 子命令的可信 `ming-cli`。已测鸣枢 0.3.68 测试程序、CLI 0.1.43 及 0.1.44（双节点 PTY）、crates.io [`minghub-sdk` 0.2.3](https://crates.io/crates/minghub-sdk/0.2.3)。

```sh
HUB_TEST=/path/to/minghub-test-binary MING_CLI=/path/to/ming-cli ./run.sh
```

脚本在外面构建，进入新的仅回环网络后才运行普通 Hub fixture。测试 Hub 使用内存 SQLite、测试授权和本地 Web 审批。子进程的比较码链接只交给测试父进程。没有保存设备凭据。PID namespace 退出即清理子进程。若系统不支持隔离则失败，不回退到系统网络。

**验证范围**：批准一个设备，在内核中找到唯一拥有已分配 IP 且 UP 的 TUN；用 `SO_BINDTODEVICE` 和该 IP 双重绑定临时端口。回环同端口不通，隧道地址本机自拨两次成功，停监听后拒绝连接，断开后 TUN 消失。内存恢复凭据后重复，父进程核对相同 IP、设备数 1、API Key 数 0。自拨可能走内核本地路由，不证明跨节点通信或 P2P。

## 双节点发现与直连

另需鸣枢 0.3.68+ 测试程序中的 `sdk_neko_live` 和可创建的 veth。鸣枢 0.3.67 与 SDK 0.2.2 只有普通 Web 入网，不能替代单独的终端发布授权。先跑上面的普通测试，再执行：

```sh
HUB_TEST=/path/to/minghub-test-binary MING_CLI=/path/to/ming-cli \
  ./run.sh --discovery
```

两种模式共用已锁定的 crates.io SDK，`--discovery` 只启用探针的 `discovery` feature。两个全新的网络命名空间仅通过 `192.0.2.0/30` 的 veth 对互联，无外网路由。测试进程在回环上分别申请专用发布授权和普通设备授权，第二个 CLI 在对端 namespace 中运行。两台设备均通过真实 `ming-cli sdk` 入网，0 个 API Key。

双节点模式直接编译[小橘插件的发布模块](../../src/plugins/ming_terminal/publication.rs)。所有者、提供方部署、登录用户和 `same@one`、`same@two` 是测试夹具，不代表 LightOS 鉴权。检查仅绑 IP 未绑 TUN 时拒绝发布、同名另一部署不能接收连接、目标变化时关闭监听并撤下租约。没有接入 WebShell 插件目录或真实会话。

1. 发布前最多等待 15 秒，要求对端路由报告 `direct=true`。仅获得虚拟 IP 或出现初始中继路由不算成功。发布、续期后，测试父进程核对 `nodes` 和 `nodes?include=detail` 只有一个有效入口。
2. 探针用一次性线程进入对端网络命名空间，向发布者的虚拟地址发起 TCP 连接。两端分别核对 `/24` TUN，按设备和虚拟 IP 双重绑定，检查实际端点；同端口底层地址必须不可达。两个套接字在同一测试进程中驱动，数据实际穿过两端 TUN。
3. [认证探针](authenticated.rs)用内存中的临时密钥模拟已配对授权，复用[小橘协议](../../remoted/protocol/src/crypto/terminal.rs)的 `Identity`、`Handshake` 和 `Channel`。每次新建 Noise IK 握手，使用独立的 `neko-terminal/v1` 上下文，绑定发布设备 UUID 和当前 24 秒租约 UUID。客户端钉住主机公钥，主机只向已批准的客户端公钥应答。即便知道主机公钥和有效入口，未配对者也只能读到 EOF。已配对者误用查看端自己的设备 UUID 同样被拒绝。入网、发现和租约都不授予终端权限。
4. 撤下后两个节点接口均不再返回入口。断开发布者、恢复相同设备再连，要求原 IP、新租约。第二轮在放行跨节点连接**之前停止鸣台网络唯一的引导中继**；同一对已批准密钥用上一轮已撤下的真实租约发起新握手必须被拒绝，换成当前租约才能双向收发。小橘旧 Relay 全程不参与。

仅验证隔离拓扑下的 P2P 与已配对通道，不代表真实首次配对、持久化授权、LightOS 访问或公网 NAT 穿透已验证。单独运行 `cargo test --locked --manifest-path ../../remoted/Cargo.toml -p neko-remoted-protocol crypto::` 可检查错误主机、错误设备、旧租约和记录重放等拒绝路径。

## 真实临时 PTY（可选）

从本仓根目录编译，取 `cargo test` 输出中括号内的 `src/main.rs` 测试程序绝对路径。`HUB_TEST` 必须是上面含 `sdk_neko_live` 的测试程序。

```sh
cargo build --locked --bin lazycat-neko-webshell-agent
cargo test --locked --bin lazycat-neko-webshell --no-run
export NEKO_TEST_AGENT="$PWD/target/debug/lazycat-neko-webshell-agent"
export NEKO_TEST_PROVIDER=/absolute/path/to/provider-test-binary
cargo test --locked --bin lazycat-neko-webshell isolated_agent_pty -- --ignored --nocapture
HUB_TEST=/absolute/path/to/hub-test MING_CLI=/absolute/path/to/ming-cli \
  tests-auto/ming-terminal/run.sh --pty
```

先独立检查本地接管、断开和退出码；再在双节点两轮直连中用 `SCM_RIGHTS` 将 TUN 两端已连接的套接字交给测试程序。测试实际 `neko-direct` 客户端和插件授权/附着代码，配对待批时拒绝附着、只读拒绝写入、申请控制后输入回显、`stty size` 仍为 30 行 96 列、旧控制租约被拒绝、断开再连仍是同一个 Shell，撤销后无法重连。只在新建临时 PTY 内切换到 `/bin/sh`。**平台身份与目标是测试夹具，未验证真实部署、审批页操作或 GTK 全链路。**

## Linux 桌面交接

另需 `jq`、`ldd`、`strip`、`chroot` 及本机可信的两端二进制。不使用普通 `ming-cli` 代替桌面端：在鸣台源码仓库执行 `cargo test -p ming-plugins --lib --locked --no-run`，取带 `terminal::tests::isolated_neko_handoff` 的插件宿主测试程序的绝对路径。然后在本目录运行：

```sh
cargo build --locked --example check_handoff \
  --manifest-path ../../remoted/native/ext/neko-terminal-native/Cargo.toml
MING_NATIVE_TEST=/absolute/path/to/ming-plugins-test \
MING_ADAPTER=/absolute/path/to/plugin-neko-terminal-v2.0.1-linux-x64 ./handoff.sh
```

若设置了 `CARGO_TARGET_DIR`，可另用 `NEKO_RECEIVER` 指向 `debug/examples/check_handoff`。程序只在隔离的 user、network、PID 和 mount namespace 及临时 chroot 中配置 GIO 默认处理程序，不修改宿主机的 Scheme。TUN 和地址为内核实际配置；测试先用 netlink 检查接口，再在 chroot 内模拟 sysfs 的 `flags` 与 `tun_flags` 两项。使用真实的鸣台发送逻辑和小橘 Rust 接收模块，不测试安装包或 GUI 冷启动。

验证仅一次交付，重复提交、重复读取、未经确认的用户级处理程序、任一方可组写的程序、TAP 以及相同 IP 改成 `/16` 均被拒绝。同时覆盖系统包、含中文和空格的绿色版、双端确认与撤销及程序包变更。`MING_ADAPTER` 应来自校验过 SHA-256 的官方发布。交付的只是路由信息，没有登录、配对、拨号或 PTY 访问。

## 真机另验

先指定一个自有 LightOS 完整 selector，核对 LPK 中实际执行身份、TUN 权限、路由与监听归属。用另一台同网设备验证可达性、非隧道地址不可达；关闭浏览器并等待平台回收窗口，记录进程和隧道是否存活。重启后核对绑定、名额及凭据隔离；用第二部署用户及同名目标验证拒绝跨用户访问。若无法常驻，改验独立受限伴随服务，不能扩大现有回环监听。

## 构造本地 LPK 验收包

发布端要运行可信的 `ming-cli`，查看端用鸣台桌面的网络，不额外运行 CLI。可在**本地**打包前从[鸣台 0.1.44 正式附件](https://github.com/ca-x/minghub-web/releases/tag/ming-v0.1.44)取得 `ming-cli-x86_64-unknown-linux-musl.tar.gz`，将环境变量 `NEKO_MING_CLI_ARCHIVE` 指向归档绝对路径，再运行原来的 LPK 构建。`scripts/stage-ming-cli.sh` 分别固定归档和 ELF 的 SHA-256，只写入 `content/ming-cli`。这与绿色版**桌面**需要的版本不同。默认公开工作流不再次分发 CLI，发布前应确认再分发条件和服务端实际可用的安装方式。

运行时可以由部署者用 `NEKO_WEBSHELL_MING_CLI` 指定服务端的绝对路径，否则优先 `/lzcapp/pkg/content/ming-cli`，缺失时再检查 `/usr/local/bin/ming-cli`。文件及祖先目录只能属于 root 或服务用户，不可组写、全局可写或经过软链接；不查询 PATH。插件关闭时不启动子进程。**安装 CLI 不会授予创建 TUN 的权限**。

验收请用测试账号和独立部署，不覆盖生产实例。启用「鸣台会话共享」后，选择已有普通 WebShell Agent 窗格，输入 HTTPS 鸣枢地址，登录并对照两边的公开 `SDK-…` 比较码后审批。用[绿色版客户端](../../remoted/native/README.md#linux-绿色版可选的鸣台联动)在同一网络完成发现、交接、配对、只读附着、显式控制和撤销。手机、PC 和桌面端同步观察输出并记录 `stty size`。停止共享后原 PTY 应保留；重启不自动发布，手动重开不重复占用设备名额。测试结束后停止共享、忘记本地设备，另在鸣枢撤销测试设备并检查入口消失。
