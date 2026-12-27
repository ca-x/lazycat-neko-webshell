# 小橘终端 × 鸣台直连 Implementation Plan

> 2026-12-27：已确认按六个阶段推进。本地验收、真机验收和发布分开记录。

**Goal:** 桌面小橘独立运行本机终端；可选地，通过鸣台发现已入网 LightOS 的控制入口，在小橘中安全地访问同一个已授权 PTY，不配置 API Key 或小橘中继。

**Architecture:** 本机标签不依赖网络或其他客户端。鸣枢负责入网和短期服务发现，鸣台协议只负责 LightOS 入口判定及目标提示。小橘插件负责共享、配对和会话授权；新客户端的远程工作区复用系统隧道，直连插件，不持有鸣台管理会话。

**Tech Stack:** Rust / Axum / SeaORM、鸣枢 React + Kumo、minghub-sdk、ming-cli、NSH TSX + nsh-ui + nsh-icon、nsh-ghostty。

**Spec:** [需求、用户流程和入口矩阵](../specs/2026-12-27-ming-terminal.md)。下述勾选项只代表对应范围已验证；版本交付以各仓发布记录为准。

## Global Constraints

- 路径相对各自仓库。`Hub` = 鸣枢源码仓库（含 `ming/` 鸣台），`SDK` = `lib-x/minghub-sdk`，`Neko` = 小橘本仓。各仓独立构建，禁止提交依赖开发机绝对路径的清单。
- 遵循 Neko `AGENTS.md`。不改已发 v0.16.9，不以本计划决定版本、发版或下线旧 Relay。新插件默认关闭，不改变已有配对或 SSH/RDP。
- 每阶段先加失败用例再实现，验证后按仓分开提交；跨仓接口用相同契约样本检查。真实 TUN 联调限隔离网络或明确授权的测试环境。

## Review Focus

1. 浏览器混入原管理授权参数、重复领取或网络被替换时，绝不能误授账号权限或多注册设备。
2. 关闭浏览器、应用休眠或第二用户启动后，服务不能串实例、泄露监听端口或假报在线。
3. 同名 LightOS、相同虚拟 IP、切网后的旧按钮不能命中另一个目标。
4. 安装状态过期、伪造 Scheme、冷启动和重复唤起不能绕过授权或触发输入。
5. 手机切入已有会话不能重置 PC；撤销权限后未发出的按键不能再送达。

---

## 1. 无 API Key 的浏览器设备授权

**文件**：Hub `rust/app/src/api/{sdk.rs,sdk/web.rs,sdk/web/tests.rs}`、`web/src/{SdkApproval.tsx,approvalLink.ts,main.tsx,messages.ts,SdkGuide.tsx}`；SDK `src/{lib.rs,web.rs}`、`examples/web_connect.rs`。

- [x] Hub 测试：`start → pending → confirm → poll` 并发领取只成功一次；拒绝、过期、越权、无 TUN、网络被重建、管理员权限被撤销时新增设备数为零。免费版拒绝，已有 API Key 路径继续通过。
- [x] 完成 `/api/sdk/v1/device/{start,preview,confirm,poll}` 四个 POST。比较码与私有轮询码分离，10 分钟失效，SDK 按 3 秒间隔轮询；仅已登录管理员/所有者在所属工作区确认。复用原有座位、IP、设备绑定与审计，不发账号令牌。
- [x] SDK 增加 `WebEnrollment::start(base: &str, name: &str)`、`verification_uri()`、`user_code()`、`wait(self) -> Result<Tunnel, Error>`。验证 URL 由已校验的 Hub 地址和比较码构造，保留部署子路径；轮询结果不明不自动重复注册。测试重定向、拒绝、超时、凭据导出恢复。
- [x] 控制台登录后展示可信预览、工作区、比较码和 TUN 网络选择，未核对不得批准；混合参数不弹管理授权。浏览器测登录、取消、拒绝、批准、中英文和过期。
- [x] SDK `cargo test --locked --all-targets && cargo test --locked --doc`；Hub `npm run build --prefix web && node --test web/tests/*.test.mjs && cargo test --locked -p minghub`。用 `web_connect` 与隔离的 Hub、真实 `ming-cli sdk` 验证无 Key 获 IP、断开、恢复，设备计数不变。

**阶段 1 本地验收（2026-12-27）**

- SDK：9 项单元测试 + 3 项文档测试、构建示例、Clippy `-D warnings` 通过。鸣枢：Web 构建、33 项 Node 测试、66 项服务端 Rust 常规测试通过。用 crates.io 下载的 `minghub-sdk 0.2.2` 另跑两项默认忽略的 SDK 测试（原 API Key、新 Web 授权），并验证 `/my-hub` 子路径下的 Web 入网。
- 在临时 Linux user/network namespace 中只启用 loopback，使用内存 SQLite、测试授权方案和真实 `ming-cli 0.1.42 sdk`。`web_connect` 无 API Key，领取、连 TUN、断开、恢复后拿到相同虚拟 IP；数据库仅 1 台设备、0 个 API Key。
- 另用临时 Chromium 测试夹具运行真实网页登录、取消、拒绝、批准、已失效、旧版管理链接与混合参数、中英文及 320px 窄屏。`overview` 的 SDK 可用标志在测试浏览器中按测试计划模拟，另模拟无 TUN；登录、设备审批、领取、注册和隧道未模拟。没有使用生产授权或真实 LightOS。
- 已依次发布 [minghub-sdk 0.2.2](https://crates.io/crates/minghub-sdk/0.2.2)（`ec20f94`）和[鸣枢 v0.3.67](https://github.com/ca-x/minghub-web/releases/tag/v0.3.67)（`52c244b`）。核对了 crate、发布附件和 GHCR 的 Linux amd64/arm64 镜像。隔离环境中用 amd64 正式包及离线镜像内的二进制分别验证了 `0.3.66 → 0.3.67` 临时 SQLite 升级、重启、账号和网络保留、完整性及外键检查、子路径登录与审批。
- **上述两个版本只有 Web 入网，不含终端发现。** 发现功能另见阶段 3、5。

## 2. 确认 LightOS 运行条件和原生渲染边界

**文件**：Neko `lzc-manifest.yml`、`src/main.rs`（先检查，不扩大监听）、`tests-auto/ming-terminal/`、`remoted/native/{nsh.json,DESIGN.md,ext/}`。

- [ ] 测一个明确绑定的 LightOS 目标：TUN、权限、虚拟网卡专用监听、关闭 Web 页后存活、重启恢复、两个部署用户隔离。当前 `exec://8080` 仅回环，禁止直接对外转发。若应用进程不适合常驻，先验证独立受限伴随服务，不能假定 LPK 能长期运行 VPN。
- [x] [原生端](../../../remoted/native/README.md)使用 NSH 0.10.1、nsh-ui 0.1.0、nsh-icon 0.2.6 和 nsh-ghostty 0.10.0，建立主题与控件清单。固定 100×30 VT 网格回放中文、备用屏及探测序列。调整窗口只缩放绘制；只有共享布局改变 VT 尺寸，回放和渲染不应答。
- [x] [Linux 隔离探针](../../../tests-auto/ming-terminal/README.md)：正式 SDK 单节点自拨、断开、恢复通过。双节点使用鸣枢 0.3.68 测试程序、crates.io `minghub-sdk 0.2.3`、CI 构建的 Linux GNU `ming-cli 0.1.43 sdk`、独立网络命名空间及 TUN，2 台设备、0 个 API Key。仅在批准的 IP 和对应 TUN 上监听，回环及底层地址同端口不可达。
- [x] 双节点一次实测：首连与重连等待路由变为 `direct=true` 分别约 4.02 s、4.53 s。重连保留 IP、更换租约；第二轮在 TCP 连接前停掉测试网络唯一的引导中继，仍能传输固定的 5 字节。不是 Shell，耗时不是终端启动时间；不推断公网 NAT 穿透或 LightOS 可达性。旧小橘 Relay 未参与。
- [ ] 记录实际进程、节点、路由、名额以及权限边界。**未验证真实目标绑定和持续可达前，不把“SDK 获得 IP”视为 LightOS 能远控。**

## 3. 小橘共享插件和鸣枢能力发布

**文件**：Neko `src/plugins/ming_terminal/{publication.rs,plugin.json,mod.rs,runtime.rs}`、`src/frontend/src/plugins/ming-terminal/`、`src/remoted/{authority.rs,terminals.rs}`、`src/terminal_viewport.rs`；SDK `src/{lib,terminal,web}.rs`；Hub `rust/app/src/api/{sdk.rs,sdk/terminal.rs,pro.rs}`。

- [x] [鸣枢 0.3.68](https://github.com/ca-x/minghub-web/releases/tag/v0.3.68)（`06d8fb7`）与 [SDK 0.2.3](https://crates.io/crates/minghub-sdk/0.2.3)（`d0b685c`）：`start_neko_terminal` 需单独 Web 审批 `neko-terminal/v1`，不能用普通入网或 API Key 设备代替。发布、续期和撤下绑定本设备，租期 24 秒。只在已批准、在线、运行中、绑定有效的 TUN 节点上返回 `neko_terminal`，不含 selector、会话或凭据。默认节点列表及 `include=detail` 两种响应均已验证，含过期和撤权再批准不复活旧租约。
- [x] 使用正式 Linux amd64 包及临时 SQLite 验证鸣枢 `0.3.67 → 0.3.68 → 重启`，账户、网络、设备与数据库完整性通过。核对正式附件、镜像双架构和版本，不涉及生产环境升级。
- [x] 独立发布模块 `publication.rs` 已由开发探针直接编译，检查设备、虚拟 IP、唯一 UP TUN、`SO_BINDTODEVICE` 和目标快照一致性。未绑定 TUN 或显式网段不匹配时拒绝发布；切换同名不同部署的目标时拒绝旧入口、关监听并撤下租约。身份来自夹具，**未接入插件目录或主站授权**，收到连接也没有 Shell 权限。双节点探针 4 项单测和联测通过，两种探针均通过 Clippy `-D warnings`。
- [x] 独立双 TUN 探针复用设备身份和 Noise IK，绑定发布设备及当前租约。内存中预先批准的两端可互发 probe/ack，未批准密钥、错误设备、上一轮租约均被拒绝。协议 crate 16 项测试通过。这不是首次配对或真实终端转发。
- [ ] 按插件契约接入开关、Web 入网、目标选择、配对审批、会话范围、权限降级、撤销与断开。仅在服务监听且有明确共享目标后发布能力；停用主动撤下，进程异常依靠到期回收。未批准的控制端只能走配对。
- [ ] 复用已有端到端身份校验、设备授权和真实 Agent 会话。按完整 selector、session 和 pane 附着，不新建替代 PTY，输入同时检查操作权限、控制租约和连接代次。核验切网、撤权、权限降级和断开时丢弃未发输入。
- [x] 本地回归：Neko `npm run plugins:check && npm test && cargo test --locked`，前端 776、发布检查 8、Rust 705 通过，Rust 15 忽略。独立发布模块由上面的探针覆盖，不计入主站测试。SDK 12 单测、4 文档测试和 Clippy 通过；Hub 工作区 94 通过、9 忽略（其中 `-p minghub` 68 通过、3 忽略），另运行普通和专用入网的两项隔离探针；Hub Web 34 项测试及构建通过。

## 4. 新版小橘原生客户端：独立本机终端与可选远程会话分开验收

**文件**：Neko `remoted/native/{nsh.json,App.tsx,src/ui/,src/session/,src/links.ts,App.test.tsx}`、`remoted/native/ext/`、`remoted/protocol/`。旧 `remoted/client/` 在验收前不替换。

### 4A. 桌面独立终端（默认）

- [x] 正常启动无需鸣台、LightOS、网络或配对，使用本机系统 Shell，每个标签独立 PTY 和 Ghostty VT。Rust 测试覆盖双 Shell、窗口调整、字节流、真实退出码、关闭回收、启动失败。
- [x] Linux GTK + Xvfb [交互验收](../../../remoted/native/tools/linux/smoke.py)：独立 Shell PID 与目录、标签和侧栏焦点、后台 DSR、剪贴板、Ctrl+C、窗口及字号调整、切换外观与配色、窄窗设置、退出与回收。退出确认中按关闭/新建/切换快捷键再取消，原 Shell 仍可输入。`nsh check/test/build` 通过，18 Rust + 12 TSX。设置恢复用 NSH 存储夹具验证。
- [x] 新增 [Windows x64](../../../remoted/native/WINDOWS.md) 和 [Android ARM64](../../../remoted/native/ANDROID.md) 非发布验证。Linux 交叉构建已分别验过 GUI PE/ZIP 和临时 debug 签名 APK；新增共享配色目录后需重跑完整验包。不代表设备上可操作。
- [ ] 实机验收 Linux 中文输入法、滚动、Windows / macOS 图形交互。补齐原有本机 hc、Herdr、设置和快捷键，不做隐式后端替换。

### 4B. 远程（按需启用，鸣台协议只发现 LightOS 控制入口）

- [x] 只读回放页 `nsh check && nsh test && nsh build` 通过（11 Rust，含 5 项交接测试，另有 2 项 TSX）。Linux GTK host 在 Xvfb 下验证中文、340px 窄窗、备用屏切回及 Tab/Enter，明暗主题仅无头验证。回放仅作为独立夹具，不是应用入口。未注册 Scheme，不是安装包。
- [x] Linux Rust `handoff.rs` 仅接收一次性 UUIDv4 对应的目标描述。核对同 UID、root 管理的鸣台可执行文件、协议字段、10 秒时限和本机唯一 `/24` TUN，返回不可信路由提示；未对 TSX 开放，不拨号。
- [x] `screen.rs`、`session.rs` 和 `SharedScreenApi` 增加只读订阅，测试回放转实时、布局更新、代际隔离、撤权和无效帧清屏。TSX 预览不能改写被订阅的屏幕。尚未绑定真实共享 PTY。
- [ ] 用 NSH 测试先固定未配对、只读、等待控制、可输入、断开和被撤销的界面状态。TSX 负责交互；Rust 处理平台协议、凭据、连接和 Ghostty 字节流。实现核对指纹、会话列表、附着、断线恢复。
- [ ] 注册 `neoko-terminal` Scheme，单实例处理冷/热启动。建议桌面由鸣台提供同用户本地 IPC，`open/v1/<request-id>` 只索引短期、一次性的目标描述，不是控制票据。检查来源、有效期、当前网络和已配对身份，不能解析任意主机地址、命令或文件。
- [ ] `nsh check && nsh test && nsh build`；实测安装包的冷启动、重复唤起、畸形/过期链接。验证只读不写入不改尺寸，中文 IME、滚动、缩放及明暗主题。单独记录无头与真机结果。

## 5. 更新鸣台客户端：自动判断、按设备显示和唤起

**版本边界**：鸣台 0.1.43（build 40，`e3f8e74`）先交付 Linux 的入口判定及发送端；在兼容的小橘插件与接收端同时就绪前不会显示。旧鸣台 0.1.42 不提供入口。其他平台不试启动、不提前开放。

**文件**：Hub `ming/src/{model.ts,networks/state.ts,remote/page.tsx,remote/terminal.ts,remote/terminal-action.tsx}`、`ming/ext/ming-native/src/{console.rs,lib.rs,terminal.rs}`、`ming/locales/`、`ming/Terminal.test.ts`、`ming/Remote.test.tsx`。

- [x] `terminalTarget` 检查可信的本机处理程序、当前网络成员、运行中的 TUN、IP 唯一且网段匹配、远端在线及租约有效。`detail`、每 8 秒 `nodes` 和手动刷新共用快照，租约从请求开始扣时；过期、退出、休眠、切网、空列表或端口变化使旧点击失效。迟到请求不覆盖新结果。
- [x] 真实页面组件配合模拟接口验证按行显示、旧 Hub 和错误处理程序隐藏、两次复核、启动期间变更取消、撤下后禁止唤起。`nsh check/test/build --offline` 通过，107 通过、4 跳过。
- [x] Linux GIO 查询默认处理程序，要求 root 管理的固定 desktop 文件、协议版本标记及固定程序，不靠试启动。点击前及交付前重新检查账号、网络、节点、TUN 和租约。URI 只有随机 UUID，同 UID 且核对进程可执行文件后经 abstract Unix socket 单次交付（6 秒接收、10 秒总时限），不传登录凭据。
- [x] Linux 原生测试 21 通过、4 默认忽略，CLI 14 通过；另跑普通与 Iroh 临时 Hub 测试及隔离 GIO + TUN + IPC 测试。后者在 chroot 中用接收夹具及核对网卡后的两项 sysfs 标志模拟安装环境，不代表联装真机。
- [x] [独立交接脚本](../../../tests-auto/ming-terminal/README.md#linux-桌面交接)将接收夹具换成小橘的 Rust 接收模块。联测涵盖一次性交付、重放拒绝、用户目录处理程序、可组写程序、TAP、同 IP 更换网段。使用测试命名空间内的 GIO 和真实 TUN，不在宿主机注册。
- [ ] 联装两客户端，验证安装、卸载、切网、同 IP 不同网络、过期请求、登录切换、旧版 Hub 无字段、真实启停共享及 SSH/RDP 回归。

## 6. 联调、迁移与发布判断

- [ ] Linux 桌面和真实 LightOS：从无凭据开始，Web 批准入网 → 鸣台发现 → 唤起小橘 → 所有者配对 → 只读附着 → 获得控制 → 输入回显 → 撤销立即失效。新链路不启动小橘 Relay，实测记录底层直连/中继路径与首次、重连耗时。
- [x] Neko `npm run test:browser -- terminal-viewport` 通过。Chromium PC 与手机视口同时打开真实 Agent PTY，核对 `stty size`，未覆盖新版原生端。
- [ ] PC、手机和新原生端同时附着同一 PTY，检查实际 `stty size`、控制权切换和无重复探测应答。断开或取消共享不结束原会话。
- [ ] 按平台验收 Windows、macOS、Android 的协议注册、来源校验、安装可见性和凭据保存。SSH、Herdr、文件和本机终端分别回归后再评估旧版替换。不得用模拟成功代表实机通过。
- [ ] 交付小橘实测记录与回退演练。SDK、鸣枢及鸣台按用户要求先独立发布；小橘插件和原生客户端须在真实会话验收后再决定发布，不改已有 0.16.9。
