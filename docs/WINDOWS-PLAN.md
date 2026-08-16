# Windows 构建技术方案（当前官方不支持）

> **状态**：本项目**官方只支持 macOS**（已验证）。以下方案供**其他智能体或开发者**参考，
> 基于本仓库自行构建、适配并验证 Windows 版本。代码中已包含部分 Windows 平台分支（§3），
> 但**未经 Windows 实机验证**，一切以实机测试结果为准。

---

## 0. 目标产物

在 Windows 10/11 x64 上构建出可安装的 NSIS 安装包（`DeepSeek Harness-Setup-*.exe`），
双击安装后运行效果与 macOS 版一致：自动拉起内置 Node + dsh web，WebView 打开 DSH GUI。

## 1. 前置环境（在 Windows 机器上准备，或使用 CI）

| 依赖 | 版本 | 说明 |
|---|---|---|
| Windows | 10/11 x64 | 目标系统 |
| Rust（MSVC 工具链） | stable-x86_64-pc-windows-msvc | `rustup default stable-x86_64-pc-windows-msvc` |
| Visual Studio Build Tools | 最新 | 勾选「使用 C++ 的桌面开发」+ Windows SDK（Tauri 编译必需） |
| Node.js | ≥ 20 | 构建脚本用（随包内置的是 v22.20.0，与构建机无关） |
| WebView2 Runtime | - | Win11 自带；Win10 需安装，或让 NSIS 安装器自动内置（见 §4.3） |
| Git / npm | - | 常规 |

> ⚠️ **不要在 macOS 上交叉编译**：`cargo check --target x86_64-pc-windows-msvc` 会卡在
> `tauri-winres` 需要 `llvm-rc`（Windows 资源编译器，macOS 通常没有）。
> Windows 实机上 tauri-winres 使用系统自带的 `rc.exe`，无此问题。

## 2. 构建步骤（Windows 终端）

```powershell
# 1. 安装项目依赖（Tauri CLI）
npm install

# 2. 下载内置 Node 运行时（已支持 win32-x64：zip + PowerShell 解压）
node scripts/fetch-node.mjs

# 3. 构建 dsh 依赖压缩包（npm install dsh → tar.gz；Windows 自带 bsdtar）
node scripts/build-deps.mjs

# 4. 生成图标（源图 app-icon.png 已提交，直接生成全套图标）
npx tauri icon app-icon.png

# 5. 构建 NSIS 安装包（产物：src-tauri/target/release/bundle/nsis/）
npx tauri build --bundles nsis
```

可选：`--bundles msi`（需 WiX 工具链）。

## 3. 代码中已有的 Windows 适配（起点，可复用）

| 文件 | 已有适配 |
|---|---|
| `src-tauri/src/server.rs` | `#[cfg(windows)] kill_process` → `taskkill /PID <pid> /T [/F]`；`process_alive` → `tasklist`；`node_bin` → `resource/node/node.exe`；`open_logs` → `explorer` |
| `scripts/fetch-node.mjs` | 已支持 `win32-x64`（zip 下载 + PowerShell `Expand-Archive` + 目录上移） |
| `src-tauri/tauri.conf.json` | 无平台硬编码 targets（`--bundles` 按平台指定） |
| `src-tauri/src/main.rs` | 托盘/单实例/窗口逻辑跨平台，无需改动 |

## 4. 已知差异与坑（务必逐条核对）

1. **Node 发行包结构**：Windows 版 `node.exe` 在压缩包根目录（无 `bin/` 子目录）——已适配。
2. **进程终止语义**：Windows 无 SIGTERM/SIGKILL，`taskkill /T` 结束进程树；优雅退出语义弱于
   Unix，需实测「退出后 308x 端口是否释放、依赖进程是否残留」。
3. **WebView2**：老 Win10 可能没有 WebView2 运行时；可在 `tauri.conf.json` 配置
   `bundle.windows.webviewInstallMode: "downloadBootstrapper"`（NSIS 安装时自动装），
   或要求用户手动安装。
4. **DSH 工具执行**：Windows 上 DSH 走 `dsh-pwsh-sandbox`（PowerShell），需确认系统
   PowerShell（5.1+）可用；node-pty 的 win32 预编译产物已确认存在于依赖树。
5. **数据目录**：App 数据目录为 `%APPDATA%\com.deepseek.harness.desktop\`；
   DSH 用户数据（profile/API Key）在 `%USERPROFILE%\.dsh\`（与 macOS 的 `~/.dsh` 语义一致）。
6. **端口/健康检查**：纯 Rust std 实现，跨平台无差异；3080 被占自动 +1。
7. **SmartScreen/杀软**：未签名 exe 首次运行会触发 SmartScreen 拦截（「更多信息 → 仍要运行」）；
   Defender 可能误报未签名 Tauri 应用——对外分发建议代码签名证书（EV 或 OV）。
8. **路径分隔符**：代码内路径均用 `PathBuf::join`，无手写 `/`，无问题。
9. **图标**：NSIS 安装器图标来自 `src-tauri/icons/icon.ico`（`tauri icon` 已生成）。

## 5. 实机验证清单（发布前必须全部通过）

- [ ] 首次启动：自动解压依赖 → dsh web 起来 → 窗口打开 DSH GUI（HTTP 200）
- [ ] 第二次启动秒开，无重复解压（`runtime/.dsh-runtime.json` 标记生效）
- [ ] 端口冲突：手动占用 3080 后启动，自动切到 3081
- [ ] 强退（任务管理器结束）后重启：自动清理孤儿服务，不堆积多实例
- [ ] 托盘菜单四项功能正常；单实例生效（双击第二次聚焦已有窗口）
- [ ] 退出（托盘/任务栏关闭）后：308x 端口释放、node 进程退出
- [ ] 模型对话正常（API Key 位于 `%USERPROFILE%\.dsh\.credentials.yaml`）
- [ ] 安装/卸载干净（数据目录残留属正常，需手动清理）

## 6. CI 建议（若加回 Windows 自动构建）

参考本仓库 `.github/workflows/build.yml`（当前仅 macOS），加回一个 job：

```yaml
- os: windows-latest
  bundles: nsis
  artifact: DeepSeek-Harness-Windows
```

步骤与 macOS 相同：`npm install` → `node scripts/fetch-node.mjs` →
`node scripts/build-deps.mjs` → `npx tauri icon app-icon.png` →
`npx tauri build --bundles nsis` → 上传 `*.exe`。
GitHub 的 windows-latest runner 自带 MSVC 工具链，无需额外安装。

## 7. 版本锁定（与 macOS 保持一致）

| 项 | 锁定值 |
|---|---|
| Node 运行时 | v22.20.0（`scripts/fetch-node.mjs`） |
| dsh | `@deepseek-ai/dsh@0.1.0-rc.6`（`scripts/build-deps.mjs` + `server.rs` 的 `DSH_VERSION`） |
| 依赖树 | npm lockfile（`build-deps.mjs` 用 `npm install` 生成并打包） |

## 8. 常见问题

**Q: 构建报 `llvm-rc not found`？** A: 说明你在 macOS/Linux 上交叉编译。请改用 Windows 实机或
windows-latest CI（见 §1 与 §6）。

**Q: 安装后打开白屏/无反应？** A: 检查 WebView2 运行时（§4.3）；查看
`%APPDATA%\com.deepseek.harness.desktop\logs\server.log` 定位服务是否启动成功。

**Q: Defender 报毒？** A: 未签名应用常见误报，代码签名后缓解（§4.7）。
