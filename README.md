# DeepSeek Harness Desktop 🐳

> DeepSeek Harness 的桌面端套壳 App —— **双击即用，无需折腾 Node 环境、无需开终端、无需手动安装依赖**。

把 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness)（DSH）打包成原生桌面应用：App 自带 Node.js 运行时与 dsh 依赖，启动后自动拉起本地服务并打开 DSH 界面。**界面就是 DSH 原版 Web GUI，不重写、不复刻。**

> 🤖 本 App 由 **DeepSeek-V4-Flash** 辅助构建（开发、调试、文档均由该模型协作完成）。

![platform](https://img.shields.io/badge/platform-macOS%20(arm64%20%7C%20x64)-brightgreen) ![license](https://img.shields.io/badge/license-MIT-blue)

## ✨ 特性

- **双击即用**：无需安装 Node.js、无需 `npm install`、无需开终端
- **完全自包含**：内置 Node v22.20.0（SHA256 校验）+ dsh 依赖压缩包，与系统环境无关
- **自动管理**：首次启动自动解压运行环境（带进度条）；之后启动秒开
- **端口自愈**：3080 被占用时自动切换端口；启动时自动清理上次遗留的服务进程（防孤儿堆积）
- **原生体验**：托盘菜单（显示/隐藏、重启服务、打开日志、退出）、单实例、优雅退出
- **检查更新**：设置中一键更新到最新版，或输入指定版本号（仅支持 release 发布清单中的版本，见 [docs/dsh-versions.json](./docs/dsh-versions.json)）
- **平台**：仅支持 **macOS**（arm64 / x64，已验证）。**暂不支持 Windows**（构建技术方案见 [docs/WINDOWS-PLAN.md](./docs/WINDOWS-PLAN.md)，供自行构建）

## 📦 下载与安装（macOS）

前往 [Releases](../../releases) 下载最新版 `DeepSeek Harness.app`（或 zip）：

1. 打开「访达」，将 `DeepSeek Harness.app` 拖入「应用程序」文件夹
2. 双击启动（未签名版本首次需「右键 → 打开」）
3. 首次启动会自动准备运行环境（约十几秒，进度条可见），随后自动打开 DSH 界面

**退出**：托盘图标菜单「退出」或 ⌘Q。

> ⚠️ **关于未签名 App（重要）**：当前版本未做 Apple 公证，从网上下载后会被
> Gatekeeper 拦截（提示「无法打开，因为无法验证开发者」），这是正常的安全机制，
> 不是 App 故障。两种打开方式任选其一：
>
> - **右键点击** `DeepSeek Harness.app` → 选择「**打开**」→ 在弹出的对话框里点「**打开**」（仅首次需要）；
> - 或在终端执行：`xattr -cr "/Applications/DeepSeek Harness.app"`，之后即可正常双击。
>
> 本机构建/局域网拷贝的版本没有此限制（无下载隔离标记）。

## 🖼 截图

> 待补充：建议放 1-2 张主界面截图（README 里截图能显著提升可信度）。

## 🛠 开发构建（macOS）

### 前置要求

| 工具 | 版本 | 说明 |
|---|---|---|
| Node.js | ≥ 20 | 构建脚本用（最终用户不需要） |
| Rust | stable | Tauri 壳编译（国内可用 rsproxy.cn 镜像加速） |
| Xcode CLT | - | macOS 编译（需完整 Xcode） |

### 构建步骤

```bash
# 1. 安装项目依赖（Tauri CLI）
npm install

# 2. 下载内置 Node 运行时（v22.20.0，自动 SHA256 校验）
node scripts/fetch-node.mjs

# 3. 构建 dsh 依赖压缩包（拉取 @deepseek-ai/dsh@0.1.0-rc.6 + lockfile）
node scripts/build-deps.mjs

# 4. 生成图标（源图 app-icon.png；可用 `npm run icon` 用 🐳 emoji 重新渲染）
npx tauri icon app-icon.png

# 5. 构建 .app（产物在 src-tauri/target/release/bundle/macos/）
npm run build
```

> 国内网络提示：crates.io / static.rust-lang.org 较慢时，可设置
> `RUSTUP_DIST_SERVER=https://rsproxy.cn`、`RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup`，
> 并在 `~/.cargo/config.toml` 配置 rsproxy 稀疏索引镜像。

### 自动构建（GitHub Actions）

推送 `v*` tag（或手动触发）后，[CI](../../.github/workflows/build.yml) 会自动构建并上传：
macOS arm64 / macOS x64 两个产物（见 Actions → Artifacts）。

### 目录结构

```
deepseek-app/
├── src-tauri/            # Rust 壳（窗口/托盘/服务进程管理）
│   ├── src/main.rs       # 入口：窗口、托盘、单实例
│   ├── src/server.rs     # 内置 node 拉起、端口探测、孤儿清理、健康检查
│   └── src/config.rs     # 配置
├── src/                  # 壳的极简状态页（启动/就绪/错误）
├── scripts/              # 构建脚本（fetch-node / build-deps / 图标渲染）
├── .github/workflows/    # macOS CI（arm64/x64）
├── docs/                 # 技术方案、发布清单、Windows 构建方案
└── app-icon.png          # 图标源图
```

## 🧠 运行原理

```
DeepSeek Harness.app（Tauri 2 / Rust 壳）
 ├─ WebView ──▶ http://127.0.0.1:<port>   （DSH 原版 React GUI）
 ├─ 内置 node/（v22.20.0，随包资源）
 └─ spawn: node …/dsh/lib/bin.js web --port <自动>
       └─ 依赖树首次启动从随包压缩包解压到数据目录
```

- 数据目录：`~/Library/Application Support/com.deepseek.harness.desktop/`
- DSH 用户数据（profile/会话/配置/API Key）：`~/.dsh/`（与官方 DSH 共用，升级不丢）
- 日志：数据目录下 `logs/server.log`

## 🔄 如何更新 dsh（运行时版本）

App 的 dsh 版本可独立于 App 升级，更新完全由**发布清单**驱动（唯一版本来源是 `docs/dsh-versions.json`，用户只能更新到清单中已发布的版本）。

### 用户侧：两种更新方式

1. **App 内检查更新**：打开「设置 · 检查更新」（App 菜单 ⌘, 或主界面右下角「设置 · 检查更新」入口）：
   - **一键最新**：更新到清单中版本号最高的 release 版
   - **指定版本**：输入版本号更新（仅支持清单中已发布的版本）
2. **「更新 dsh」技能**：在 DSH 会话中直接说「更新 dsh」即可触发，由注入到
   `~/.dsh/skills/update-dsh/` 的脚本读取发布清单并请求更新，实际的
   下载 / SHA256 校验 / 解压替换 / 重启由 App 壳（Rust）执行，完成后服务自动重启。

### 更新流程（原理）

```
发布清单 docs/dsh-versions.json（发布到 GitHub raw）
   ↓ 拉取并比较版本（目标版本 vs 本地 .dsh-runtime.json）
写入更新请求 update-pending.json（数据目录）
   ↓ App 壳监听
下载 tarball → SHA256 校验 → 解压替换 runtime → 重启服务
```

### 当前状态与注意事项（重要）

- **清单地址已指向真实仓库**：`src-tauri/src/server.rs` 顶部的 `MANIFEST_URL` 与
  `docs/dsh-versions.json` 中的 tarball URL 均为
  `https://github.com/fisherlee/deepseek-app/...`（App 启动时会自动把
  `MANIFEST_URL` 写入运行环境 `env.json` 的 `manifestUrl`）。
- **清单只登记了当前内置版本 `0.1.0-rc.6`**：因此检查更新会提示「当前已是最新版本」——
  因为尚未发布过更新的 dsh 版本（Release 也还没有上传 tarball，清单中的下载地址暂不可用）。
- **要发布新版本并启用在线更新**，需要：① 构建新版本 tarball 并上传到 Releases；
  ② 更新 `docs/dsh-versions.json` 并提交；③ 用户端「检查更新」即可看到新版本。
  完整发布与更新步骤见 [docs/RELEASE.md](./docs/RELEASE.md) 第 7 节。

## 🏗 项目架构与设计思想

### 架构分层

```
┌─────────────────────────────────────────────────────┐
│ ① 原生壳层（Tauri 2 / Rust，~5MB）                  │
│    窗口 · 状态页 · 托盘 · 单实例 · 生命周期管理       │
├─────────────────────────────────────────────────────┤
│ ② 运行环境层（随包资源，只读）                       │
│    内置 Node v22.20.0 + dsh 依赖压缩包（tar.gz）      │
├─────────────────────────────────────────────────────┤
│ ③ 服务层（数据目录，首次启动解压）                   │
│    spawn: node → dsh web → http://127.0.0.1:<port>   │
├─────────────────────────────────────────────────────┤
│ ④ 展示层（系统 WebView）                            │
│    加载 DSH 原版 React GUI（同源本地端口）           │
└─────────────────────────────────────────────────────┘
```

**分层原则**：每层职责单一、向下只依赖接口。壳不碰业务逻辑，服务层不碰 UI，用户数据与运行时严格隔离——任何一层可独立替换（例如换前端、换打包方式、换后端版本）。

### 设计思想

1. **套壳不重写（最大复用）**：界面直接加载 DSH 官方 Web GUI，壳只负责"拉起环境 + 原生外壳"。不重复造轮子，官方功能更新天然同步。
2. **自包含（零环境依赖）**：Node 运行时与依赖树随包分发，用户机器不需要装任何运行时——把"折腾环境"从用户侧彻底移除，这是本项目的首要价值。
3. **运行时与用户数据分离**：只读的运行时（`App 包内`）随升级整体替换；可写的用户数据（profile / 会话 / API Key）留在 `~/.dsh`。升级不丢数据，dsh 版本还可独立于壳升级。
4. **静默即用户价值**：所有环境准备（解压/下载）自动完成、带进度条但不要求用户操作；二次启动秒开。"用户看到进度条"与"用户动手装环境"是两回事。
5. **自动容错**：端口冲突自动切换、启动时清理上次遗留的孤儿服务（防多实例并发污染共享状态）、服务崩溃给出可操作的错误页（重试/看日志）。
6. **离线优先**：依赖压缩包随 App 分发（C1 方案），首次启动本地解压即可用，不依赖网络、不依赖 npm。
7. **版本一致性**：Node 与 dsh 依赖版本在构建期锁定（SHA256 校验 + lockfile），所有机器运行同一个运行时，杜绝"在我电脑上是好的"。

### 关键技术决策

| 决策 | 为什么 |
|---|---|
| Tauri 2 而非 Electron | 壳体积 ~5MB（Electron 需 ~150MB Chromium）；系统 WebView 足够渲染 DSH GUI |
| 内置 Node 而非用系统 Node | 版本 100% 一致、与用户环境无关——"不折腾 Node 环境"的根本保证 |
| 依赖压缩包随包分发而非首次 npm install | 用户机器上不跑 npm install：避免网络波动、node-gyp 编译失败（普通用户无法自救） |
| 不在 App 内跑 Node SEA 单文件 | DSH 的 Cordis 插件体系运行时需要动态解析磁盘上的依赖树与用户 profile，SEA 会破坏该机制 |

## 🔒 隐私说明

- 模型调用由 DSH 直接连接你配置的模型厂商 API，**不经过任何第三方服务器**
- App 不采集任何使用数据；所有数据都保存在本机

## 📄 许可

本项目采用 **MIT License**（见 [LICENSE](./LICENSE)），与内置的 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) 保持一致：

- ✅ 允许自由使用、复制、修改、合并、发布、分发、商用、闭源（含修改版本）
- ✅ 唯一的义务：再分发时保留版权声明与 MIT 许可声明
- ⚠️ 软件按"现状"提供，不提供任何担保，使用者自担风险

> 内置的第三方组件（如 `@deepseek-ai/dsh`、Tauri 等）同为 MIT（或宽松协议），许可完全兼容。

## 🙏 致谢

- [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness)（MIT）—— 强大的 agent 平台，本 App 只是它的壳
- [Tauri](https://tauri.app) —— 轻量跨端桌面框架
- **DeepSeek-V4-Flash** —— 本 App 的开发、调试与文档由该模型辅助构建

## ⚠️ 常见问题

**Q: 端口被占用怎么办？** A: App 会自动探测并切换到可用端口（3080 起 +1 递增）。

**Q: 能装在 Intel Mac 吗？** A: 可以，CI 同时产出 arm64 与 x64 两个版本。

**Q: 支持 Windows 吗？** A: 暂不支持。构建技术方案见 [docs/WINDOWS-PLAN.md](./docs/WINDOWS-PLAN.md)，供其他智能体或开发者基于方案自行构建适配。

**Q: 想改端口 / 开机自启？** A: 配置项在规划中；当前端口全自动。
