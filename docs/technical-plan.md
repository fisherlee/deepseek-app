# DeepSeek Harness 桌面端 App — 技术方案

> 目标：把 DSH（DeepSeek Harness）做成一个**套壳桌面 App**，可放入 macOS「应用程序」，
> 一套代码同时覆盖 **Windows** 和 **Android**。
> 用户的三个真实痛点（App 必须解决的）：
> 1. **不想折腾 Node 环境** —— App 自带 Node 运行时（固定版本），与系统 Node 无关；
> 2. **不想每次在终端启服务** —— 双击 App 自动拉起 DSH 服务并打开界面；
> 3. **不想检查依赖安装** —— 依赖的准备/校验由 App 内部自动完成（首次启动带进度条），用户零操作。

---

## 1. 现状与需求分析

### 1.1 DSH 是什么、怎么跑起来的

| 事实 | 说明 |
|---|---|
| 运行形态 | Node.js CLI：`dsh web`（等价 `dsh --profile web`），Cordis 插件框架 + Hono HTTP 服务 |
| 访问方式 | 浏览器打开 `http://127.0.0.1:3080`（端口可用 `--port` 覆盖） |
| GUI | React 网页应用（Shiki 高亮等现代特性，需要较新 WebView/浏览器） |
| 依赖树 | `@deepseek-ai/dsh` + 61 个直接依赖 + 传递依赖 ≈ **343MB**（含各模型厂商 SDK、shiki、opentelemetry 等），无 `engines` 限制 |
| 原生二进制 | 依赖树含平台相关二进制：node-pty（终端，安装脚本 `prebuild.js \|\| node-gyp rebuild`，预编译产物随包覆盖 darwin-arm64/x64、win32-arm64/x64）、sharp（图像）、koffi（FFI）、node-addon-require-builtin（内置模块垫片） |
| 数据与配置 | 用户目录 `$DSH_HOME` 下，profile 首次使用自动初始化（可持久化） |
| 外部依赖 | 默认依赖**系统 Node** 与 npx 缓存（本机现状）→ 桌面 App 只需消除"依赖系统 Node"这一项，其余由 App 自管理 |

结论：**桌面 App = 原生壳（Tauri）+ 内置 Node 运行时 + 自动管理的 dsh 依赖树 + 指向本地端口的 WebView**。DSH 后端与 GUI 完全复用，我们只写壳。

### 1.2 关键约束

- **用户零操作**：双击即用。App 自带 Node；依赖首次启动自动准备（解压/下载，一次性，带进度 UI），之后本地缓存、启动秒开；不需要用户碰终端、碰 Node、碰 npm。
- **版本一致性**：Node 与依赖树版本在 CI 中锁定，所有机器一致（§3.2）。
- **不在用户机器上跑 npm install**：依赖树在 CI 构建成压缩包，用户侧只解压/下载（§3.2）。
- macOS：产出 `.app`（拖入 /Applications）+ `.dmg`。
- Windows：同一套代码产出 NSIS/MSI（后续）。
- Android：同一套代码产出 APK/AAB（后续，定位见 §4.3）。
- 本机环境：macOS 26.5.2 (arm64)、Node v24.14.0、npm 11.9.0、完整 Xcode；**未装 Rust，未装 Android SDK**（M0 补齐）。

---

## 2. 技术栈选型

### 2.1 对比

| 维度 | **Tauri 2（推荐）** | Electron | Flutter | Capacitor(+Electron) |
|---|---|---|---|---|
| macOS 桌面 | ✅ WKWebView，`.app`/`.dmg` | ✅ Chromium，`.app` | ✅ 自绘 UI | ✅ 依赖 Electron 壳 |
| Windows 桌面 | ✅ WebView2，NSIS/MSI | ✅ 成熟 | ✅ | ✅ |
| Android | ✅ 官方支持（Tauri 2.0 起） | ❌ 不支持 | ✅ | ✅（移动端主力） |
| 一套代码覆盖三端 | ✅ 一套 Rust 核心 + Web 前端 | ❌ 桌面一套、移动另做 Capacitor | ✅ 但需自绘/嵌 webview | ⚠️ 桌面+移动两套壳 |
| 包体/内存 | 壳 ~10MB，系统 WebView | 大（自带 Chromium ~150MB+） | 中 | 中 |
| 内置 Node + 管理子进程 | ✅ Rust 侧 spawn，天然擅长 | ✅ 同 | ⚠️ 集成绕 | ✅ 同 Electron |
| 开发门槛 | 需 Rust（本机需装） | 纯 JS/TS，最低 | 需 Dart | 纯 JS/TS |

### 2.2 结论：Tauri 2

- 唯一「一套代码官方支持 macOS + Windows + Android」的 WebView 壳方案。
- 系统 WebView 渲染 DSH 的 React GUI 完全够用；Rust 壳天然擅长子进程管理、端口探测、托盘、单实例——正是"自动拉起环境"需要的全部能力。
- 包体小：我们的依赖树（343MB）与壳无关，Electron 还要再叠 ~150MB Chromium + 高内存。

> 备选：完全不碰 Rust 的话，用 Electron（桌面）+ Capacitor（Android）两套壳，双份维护、包体更大，Android 仅客户端形态。

---

## 3. 整体架构

```
┌──────────────────────────────────────────────────────┐
│  DeepSeek Harness.app（Tauri 2 / Rust 壳，~10MB）     │
│  ┌──────────────┐   ┌─────────────────────────────┐   │
│  │ 系统 WebView  │──▶│ http://127.0.0.1:<port>     │   │
│  │ (WKWebView /  │   │   = DSH Web GUI（React）    │   │
│  │  WebView2)    │   └─────────────────────────────┘   │
│  ├──────────────────────────────────────────────────┤   │
│  │ Rust 壳：窗口 · 状态页 · 托盘 · 单实例 · 端口管理  │   │
│  │         · 子进程生命周期 · 日志 · 版本管理          │   │
│  ├──────────────────────────────────────────────────┤   │
│  │ 内置 node/（~50MB，打包资源，只读）                │   │
│  │   └─ spawn: node …/dsh/lib/bin.js web --port      │   │
│  └──────────────────────────────────────────────────┘   │
│                                                          │
│  App 数据目录（用户侧，可写，首次自动创建）               │
│  └─ runtime/   dsh 依赖树（node_modules，343MB）          │
│     首次启动由 App 解压/下载（C1/C2）→ 之后本地缓存复用    │
└──────────────────────────────────────────────────────┘
```

### 3.1 核心设计

- **App 即 DSH GUI**：主窗口直接加载 `http://127.0.0.1:<port>`，产品界面就是 DSH 原版 React GUI，不重写、不复刻。
- **极简状态页**（HTML 静态页打进壳）：首次准备运行环境（解压/下载进度）/ 启动服务 / 错误重试的过渡界面，带进度条。
- **原生能力走托盘 + 菜单栏 + 快捷键**（显示/隐藏、重启服务、打开日志目录、退出）。
- **双层持久化**：
  - App 包内（只读）：壳 + Node 运行时，随 App 升级整体替换；
  - 数据目录（可写）：`runtime/`（dsh 依赖树）+ `$DSH_HOME`（profile、会话、配置）——跨 App 升级保留，**dsh 版本还可独立于壳升级**（App 内做版本检查）。

### 3.2 运行环境管理（核心：消灭"装 Node / 启服务 / 查依赖"三件事）

**谁装 Node** → App 自带。Node 22 LTS **固定小版本**官方 prebuilt 二进制（构建期 SHA256 校验）打进 App 资源（~50MB），spawn 用绝对路径，与系统 Node、PATH、npx 完全无关。

**谁准备 dsh 依赖（343MB）** → **不在用户机器上跑 npm install**（原因见下），改为 CI 一次性构建好、用户侧只做"解压/下载"：

- **方案 C1（主推，完全离线）**：CI 每平台构建依赖树 → 打成压缩包（tar.zst，~120–150MB）→ **随 App 分发**；首次启动本地解压到数据目录（进度条），零网络、零 npm、零编译。安装包 ~200MB。
- **方案 C2（小安装包替代）**：同一压缩包放**固定 URL**（GitHub Releases / 国内镜像），首次启动下载（可断点续传 + SHA256 校验 + 多镜像回退），再解压。安装包 ~70MB，需一次网络。
- **方案 B（仅开发期/兜底）**：首次启动用内置 npm 跑 `npm install`。保留但不作为正式分发路径。

**为什么不在用户机器上 npm install（回答"会不会出错"）**：
- node-pty 的安装脚本是 `prebuild.js || node-gyp rebuild`——预编译缺失/损坏或平台不在预编译列表时**回退到源码编译**，需要用户机器有 Xcode CLT / VS Build Tools + Python，普通用户大概率没有 → 失败且无法自救；
- registry 访问慢/不稳定（国内访问 npmjs.org 尤甚）、磁盘/权限问题；
- 结论：npm install 在受控 CI 里失败可以重试重来，**在用户机器上失败就是事故**。C1/C2 把失败面缩小到"下载/解压"，可断点、可校验、可重试，错误信息对用户友好。

**版本一致性保证（回答"能否保证 Node 版本一致"）**：
1. **Node/npm 版本：100% 一致**。固定小版本二进制（带 SHA256）打进 App，spawn 用绝对路径——用户机器上不存在"自己的 Node 版本"，所有机器跑同一个二进制（每平台一份，版本号相同）。
2. **依赖树版本：100% 一致**。CI 用 `npm ci` + 提交的 lockfile，锁定 `@deepseek-ai/dsh` 及 61 个直接依赖 + 全部传递依赖的精确版本；压缩包带 SHA256，用户侧解压前后校验。
3. 唯一平台差异是原生二进制（arm64/x64/win 各自匹配），JS 代码版本完全一致——这是必要且正确的差异。
4. 升级：App 启动时对比 `runtime/` 已装版本与期望版本，不一致则自动重新解压/下载（静默，用户只看到进度条）。

**谁启服务** → Rust 壳自动：
1. 单实例锁 → 已运行则唤起已有窗口；
2. 端口探测：默认 3080，被占自动 +1 递增；
3. spawn：`<App>/node/bin/node <dataDir>/runtime/node_modules/@deepseek-ai/dsh/lib/bin.js web --port <port>`；
4. 轮询 HTTP 就绪（GET `/` 200）→ 状态页 → WebView 加载；
5. 失败兜底：状态页显示错误 + 「查看日志 / 重试」；子进程崩溃自动重启（带退避）；
6. 退出：SIGTERM 优雅关闭 → 超时强杀 → 清理临时文件；可配置"关窗驻留托盘"。

**「源码进 App」的说明**：`@deepseek-ai/dsh` 的 npm 包本身即 esbuild 构建产物（`lib/*.js` 为打包内联文件），依赖树经 CI 构建后以压缩包形式进入 App 管理体系（C1 随包 / C2 下载），运行时由内置 Node 直接执行——即 DSH 源码以"已构建产物"形式完整进入 App，用户侧零源码操作。不做 Node SEA 单文件方案：DSH 的 Cordis 插件体系运行时要动态 `import()` 用户 profile 与外置插件，SEA 会破坏该机制。

**说明**：内置 Node 只服务 DSH 服务进程；agent 的工具执行（bash、文件系统）仍走系统环境（`$PATH` 中的 bash 等）——这是 DSH 的产品语义，与"App 自管运行环境"不冲突。Windows 上 `dsh-pwsh-sandbox` 同理。

### 3.3 配置

存于 App 数据目录（macOS `~/Library/Application Support/DeepSeekHarness`，Windows `%APPDATA%`，Android 应用私有目录）：
- 端口偏好、开机自启、关窗行为（退出/驻留托盘）、日志开关、dsh 期望版本、$DSH_HOME 覆盖（高级）。

---

## 4. 三端落地细节

### 4.1 macOS（M1 里程碑，先做）

- 产物：`.app`（拖入 /Applications）+ `.dmg`；先 arm64，M2 出 universal（`--target universal-apple-darwin`）兼容 Intel。
- 签名/公证（**比"依赖进包"方案简单得多**）：`.app` 内只有壳 + Node 二进制两个 Mach-O，正常 codesign + 公证即可，无 343MB node_modules 递归签名问题（依赖树在数据目录，不在 .app 内）。
- 无 Apple 开发者账号（本机现状）：ad-hoc 签名，本机直接可用；外发需"右键→打开"。**对外分发前建议 $99/年 账号做公证**（M4）。
- 自动更新：Tauri Updater（需签名密钥；无账号先手动升级，M4 再开）。

### 4.2 Windows（M2）

- 同一代码库，Tauri 自动切 WebView2（Win11 / 多数 Win10 自带；老系统可内嵌 Evergreen bootstrapper）。
- 产物：NSIS（.exe）+ MSI；**Windows 包在 macOS 上交叉打包不可靠 → GitHub Actions CI（windows-latest）出包**，CI 矩阵在 M2 搭好。
- 依赖树：CI 在 windows runner 上构建 Windows 版压缩包（C1/C2 同样适用，原生二进制自动匹配 Windows）。

### 4.3 Android（M3，延后）

- Tauri 2 官方移动端：`tauri android init`，产物 APK/AAB。
- 形态：**远程客户端模式**（推荐）——Android 壳连接局域网/公网 DSH 服务器（DSH 以 `--host 0.0.0.0` 暴露，或经 Tailscale/内网穿透）。理由：DSH 核心价值是 agent 在本机执行工具（bash、文件系统、tmux、MCP），Android 无此宿主环境，本地跑服务意义有限；移动端定位为"随时随地的 DSH 客户端"，与桌面端互补。
- 本地自包含模式（nodejs-mobile 打进 APK）列为实验性探索，不做主推。
- 需要：Android SDK/NDK + JDK（M3 前装好，不影响 M1）。

---

## 5. 体积与瘦身策略

| 项 | 说明 |
|---|---|
| 安装包（方案 C1） | 壳 ~10MB + Node ~50MB + 依赖压缩包 ~120–150MB ≈ **~200MB**（完全离线） |
| 安装包（方案 C2） | 壳 ~10MB + Node ~50MB ≈ **~70MB**；首次启动下载压缩包 ~150MB（可断点/镜像） |
| 首次准备后数据目录 | + dsh 依赖树 343MB（一次性解压，之后永久缓存） |
| 瘦身方向（M2 优化） | ① 用 pnpm 安装去重；② 按需裁剪用不到的模型厂商 SDK（如只留 DeepSeek/OpenAI 兼容端点，需实测 DSH 是否动态加载）；③ 压缩包用 zstd 强压缩。目标把 343MB 砍到 200MB 上下 |
| 与 Electron 对比 | 同样架构 Electron 要再叠 ~150MB Chromium + 高内存 |

---

## 6. 项目结构

```
deepseek-app/
├── src-tauri/                 # Rust 壳（Tauri 2）
│   ├── src/
│   │   ├── main.rs            # 入口：窗口、状态页、托盘、单实例
│   │   ├── server.rs          # 内置 node spawn、依赖解压/下载/校验、端口探测、健康检查、重启
│   │   └── config.rs          # 配置读写（App 数据目录）
│   ├── tauri.conf.json        # 窗口/打包/标识（bundle.resources 含 node/ 与依赖压缩包）
│   ├── capabilities/          # 权限声明
│   └── icons/                 # 各平台图标
├── src/                       # 壳的极简状态页（解压/下载进度、启动中、就绪、错误）
├── node/                      # 内置 Node 运行时（构建产物，gitignore）
├── runtime-assets/            # 依赖压缩包 dsh-<ver>-<platform>.tar.zst + SHA256（构建产物，gitignore）
├── scripts/
│   ├── fetch-node.mjs         # 下载/校验 Node 22 LTS 固定版本二进制（按平台）
│   ├── build-deps.mjs         # npm ci 构建依赖树 → 打 tar.zst 压缩包 + SHA256（按平台）
│   ├── build-macos.sh         # .app/.dmg 构建
│   └── ci/                    # GitHub Actions（macos-arm64/x64、windows 矩阵）
├── docs/technical-plan.md     # 本文档
└── package.json               # 前端构建 + tauri 脚本
```

---

## 7. 里程碑

| 阶段 | 内容 | 验收标准 |
|---|---|---|
| **M0 环境准备** | 安装 Rust（rustup）+ tauri-cli；验证 Xcode；Android SDK/JDK 延后 | `cargo build` 通过，Tauri 空壳起窗口 |
| **M1 macOS MVP** | 骨架 + 内置 Node + 依赖压缩包（C1）+ 首次解压（进度 UI）+ 启动序列 + 状态页 + 托盘/单实例/优雅退出 | **没有 Node 的干净 Mac 上：首次双击 → 进度条自动准备环境 → 自动开 GUI；之后双击秒开。全程无终端、无 npm** |
| **M2 打磨 + Windows** | 崩溃兜底、日志面板、开机自启、dsh 版本管理、CI 矩阵（Windows NSIS/MSI、各平台依赖压缩包）、universal 包、依赖瘦身 | macOS .dmg + Windows 安装包均可用；体积明显下降 |
| **M3 Android** | 远程客户端模式 APK/AAB | Android 设备连上远程 DSH 并完成对话 |
| **M4 分发** | 签名/公证、自动更新、图标品牌、README 安装指引 | 可对外分发 |

---

## 8. 风险与注意项

1. **首次启动需要网络**（仅方案 C2）：下载压缩包一次；可断点续传 + SHA256 校验 + 多镜像回退。C1 完全离线，无此风险。
2. **签名/公证**：.app 内只有壳 + Node 两个 Mach-O，签名简单；无开发者账号时外发需右键打开——M4 建议购买账号。
3. **WebView 兼容性**：macOS 26 的 WKWebView、Win11 的 WebView2 均无问题；老系统（macOS <13、无 WebView2 的 Win10）受限。
4. **端口冲突/多实例**：单实例锁 + 自动换端口，已纳入设计。
5. **依赖包完整性**：压缩包构建时记录 SHA256 与版本号；用户侧解压前后校验，损坏自动重解压/重下载——替代了"检查依赖安装"，且对用户完全静默。
6. **Android 工具执行限制**：移动端是客户端形态（§4.3），不做本地 agent 工具执行。
7. **CSP/跨域**：WebView 直接加载本地同源 URL，无跨域问题；状态页与 GUI 不同源，仅作过渡页。

---

## 9. 环境准备清单（本机现状 → 需要）

| 工具 | 现状 | 动作 |
|---|---|---|
| Node.js | ✅ v24.14.0 | 仅开发/构建用（打包时下载 Node 22 LTS 固定版本随包） |
| Xcode CLT | ✅ 完整 Xcode | 无需 |
| Rust / Cargo | ❌ 未装 | M0：`curl rustup | sh` |
| Tauri CLI | ❌ | `npm i -D @tauri-apps/cli@^2`（快于 cargo install） |
| Android SDK/NDK/JDK | ❌ 未装 | M3 前安装（不影响 M1） |
| Apple Developer ID | ❌ | 可选（M4 公证用） |

---

## 10. 依赖清单（三层：开发机 / 打进 App / 用户机器自动准备）

### 10.1 开发机（M0，现在要装）

| 依赖 | 版本 | 大小 | 用途 | 说明 |
|---|---|---|---|---|
| Rust 工具链（rustup/cargo/rustc） | 最新 stable | 磁盘 ~2GB | 编译 Tauri 壳（Rust 侧全部代码） | 官方 rustup 安装器，之后 `rustup update` 升级；目标为 macOS arm64 |
| @tauri-apps/cli | ^2（最新 2.x） | npm 小包 | 提供 `tauri dev / tauri build` 打包命令 | 装为项目 devDependency；比 `cargo install tauri-cli` 编译快得多 |
| Node.js | ✅ v24.14.0 已有 | — | 构建脚本、`npm ci` 构建依赖树 | 仅开发机用；最终用户不需要 |
| Xcode（含 CLT） | ✅ 已有 | — | macOS 编译链接、codesign 签名 | 已装完整 Xcode |
| zstd（可选） | brew 最新 | ~几 MB | 依赖树压缩成 tar.zst | 亦可用 npm zstd 包替代，避免装 brew 包 |

### 10.2 构建期自动获取、打进 App（非手动安装，但属于依赖）

| 内容 | 版本 | 大小 | 说明 |
|---|---|---|---|
| Node 运行时二进制 | **v22.20.0**（LTS 最新，构建期锁定 + SHA256） | ~50MB/平台 | 打进 .app；用户机器跑的就是它，与系统 Node 无关 → 版本 100% 一致 |
| dsh 依赖树 | `@deepseek-ai/dsh` **0.1.0-rc.6** + lockfile 锁定全部传递依赖 | 343MB → 压缩包 ~120–150MB | CI 用 `npm ci` 构建 → tar.zst + SHA256；首次启动解压到数据目录 |
| Tauri 壳 + 状态页 | 本项目代码 | ~10MB | 窗口/托盘/生命周期/进度页 |

### 10.3 用户机器首次启动时 App 自动准备（用户零操作）

| 内容 | 来源 | 说明 |
|---|---|---|
| `runtime/` 依赖树 | C1 随包解压 / C2 下载 | 一次性；SHA256 校验；之后秒开复用 |
| `$DSH_HOME`（profile、会话、配置） | App 首次运行自动初始化 | 用户数据，App 升级保留 |

---

## 11. M1 实施记录与验收（2025-08-16）

### 已交付

- Tauri 2 项目骨架：`src-tauri/`（Rust 壳：窗口/托盘/单实例/端口探测/健康检查/优雅退出）、`src/index.html`（状态页：解压进度/启动/错误重试）。
- 构建脚本：`scripts/fetch-node.mjs`（Node v22.20.0 + SHA256 校验）、`scripts/build-deps.mjs`（dsh 依赖树 → tar.gz + manifest）。
- 产物：`src-tauri/target/release/bundle/macos/DeepSeek Harness.app`（305MB：内置 Node v22.20.0 + 依赖压缩包 63.2MB + 壳 5.3MB）。
- 首次运行数据目录：`~/Library/Application Support/com.deepseek.harness.desktop/`（runtime/ 解压 485MB + logs/ + 版本标记）。

### 验收结果（本机实测）

| 验收项 | 结果 |
|---|---|
| 双击启动（`open` 模拟） | ✅ 窗口出现 |
| 首次启动自动解压依赖（无 npm、无终端） | ✅ runtime/ 生成，版本标记写入 |
| 端口冲突自动切换 | ✅ 3080 被占 → 自动选 3081 |
| dsh web 由内置 Node 拉起 | ✅ `dsh web: http://127.0.0.1:3081` |
| GUI 加载 | ✅ HTTP 200，WebKit 连接，显示 DSH React 界面 |
| **进程级验证：不依赖系统 Node** | ✅ 子进程主可执行 = `DeepSeek Harness.app/Contents/Resources/node/bin/node`（对照：系统为 `.nvm/.../v24.14.0`）；并正确加载 runtime/ 内 node-pty 原生模块 |
| **第二次启动秒开** | ✅ 全新实例（新 PID），GUI 1 秒就绪；runtime 标记 mtime 未变 → 无重复解压 |

> 说明：优雅退出（Cmd+Q / 托盘退出 → ExitRequested → SIGTERM 子进程）代码路径已实现；本沙箱环境禁止 AppleScript 自动化（-10004），无法在本环境点按退出，需用户在真实桌面验证。

### 实施中踩过的坑（记录备查）

1. 沙箱限制写工作区外 → npm 缓存、Rust、TMPDIR 全部改到工作区内（`.npm-cache/`、`.rustup/`、`.cargo/`、`.cargo-tmp/`）。
2. 国内网络：static.rust-lang.org / crates.io 极慢 → 用 rsproxy.cn 镜像（RUSTUP_DIST_SERVER + cargo config.toml）。
3. Tauri 2 配置：`bundle` 是顶层字段（不在 `app` 下）。
4. DMG 打包：hdiutil 挂载被沙箱禁止（`操作不被允许`）→ M1 仅出 `.app`，DMG 留 M2 在 CI/沙箱外构建（`tauri.conf.json` targets 已改为 `["app"]`）。
5. 签名：当前为未签名构建，本机可直接运行；外发需右键打开或后续公证。

### M2 待办

- DMG（沙箱外/CI）、universal 包（Intel + Apple Silicon）
- 依赖瘦身（pnpm 去重、裁剪用不到的厂商 SDK）
- 崩溃兜底完善、开机自启、dsh 版本管理
- GitHub Actions CI 矩阵（macOS arm64/x64 + Windows NSIS/MSI）
