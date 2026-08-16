# GitHub 发布清单（Release Checklist）

发布到 GitHub 前逐项核对。目标：**仓库只含源码与构建脚本，不含任何密钥/大文件/构建产物；Release 提供可下载的 .app。**

## 1. 发布前检查（必须）

- [ ] **密钥检查**：确认仓库内没有任何 API Key / 令牌
      ```bash
      grep -rniE "sk-[a-zA-Z0-9]{20,}|api[_-]?key\s*[:=]" --include="*.rs" --include="*.json" --include="*.mjs" --include="*.md" . | grep -v node_modules
      ```
      密钥只应存在于用户本机 `~/.dsh/.credentials.yaml`，绝不入库。
- [ ] **`.gitignore` 生效**：`git status` 确认以下内容不会被提交：
      `node_modules/`、`src-tauri/target/`、`src-tauri/node/`（Node 运行时 ~200MB）、
      `src-tauri/runtime-assets/`（依赖压缩包 63MB）、`src-tauri/icons/`（生成的）、
      `.rustup/` `.cargo/` `.npm-cache/` `.tmp-deps/` `.cargo-tmp/`、构建日志 `*.log`
- [ ] **提交 `package-lock.json` 与 `src-tauri/Cargo.lock`**（可复现构建）
- [ ] **确认大文件不入库**：仓库总大小应远小于 100MB 限制（建议 < 50MB）
- [ ] **README 截图**：补 1-2 张运行截图（强烈建议）
- [ ] **版本号一致**：`package.json` / `src-tauri/Cargo.toml` / `tauri.conf.json` 的 version 一致

## 2. 创建仓库与首次推送

```bash
git init
git add -A
git commit -m "feat: DeepSeek Harness 桌面端 v0.1.0"
git branch -M main
git remote add origin https://github.com/fisherlee/deepseek-app.git
git push -u origin main
```

GitHub 设置建议：
- **License**：仓库 `LICENSE` 为标准 MIT，GitHub 会自动识别并显示 "MIT License"，无需手动选择
- **Topics**：`deepseek`、`harness`、`tauri`、`desktop-app`、`macos`
- 可选：开启 Issues 用于反馈

## 3. 发布 Release（提供可下载 App）

1. 本机构建：`npm run build`（产物 `src-tauri/target/release/bundle/macos/DeepSeek Harness.app`）
2. 打包 zip：
   ```bash
   cd src-tauri/target/release/bundle/macos
   zip -ry ~/Desktop/DeepSeek-Harness-macOS-arm64-v0.1.0.zip "DeepSeek Harness.app"
   ```
3. 在 GitHub 仓库页 → **Releases → Create a new release**：
   - Tag：`v0.1.0`
   - 标题：`v0.1.0`；说明：粘贴 README 摘要 + 更新日志
   - 附件：上传 zip
4. **重要提示（未签名 App）**：在 Release 说明中注明
   > 当前版本未做 Apple 公证，首次打开请在 Finder 中右键 App →「打开」；或终端执行
   > `xattr -cr "/Applications/DeepSeek Harness.app"`。

## 4. 签名/公证（可选，对外分发建议）

- 购买 Apple Developer Program（$99/年）
- `tauri.conf.json` 配置 `bundle.macOS.signingIdentity` + notarization 环境变量
- 公证后用户可直接双击打开，无需右键

## 5. 持续发布（M2 规划）

- GitHub Actions：macOS arm64 / x64 构建矩阵（见 `.github/workflows/build.yml`）
- 每次打 tag 自动出包并上传到 Releases
- DMG 打包在 CI（沙箱外）完成
- **Windows**：官方暂不支持；如需构建，见 `docs/WINDOWS-PLAN.md`（供其他智能体/开发者自行构建）

## 6. 维护注意

- 更新 `@deepseek-ai/dsh` 版本时：改 `scripts/build-deps.mjs` 与 `src-tauri/src/server.rs` 的 `DSH_VERSION`，重新构建依赖压缩包
- 修改许可条款：只改 `LICENSE` 即可；README 引用保持不变
- 收到商业授权请求：确认用途后回复，可出具简短授权邮件/文件

## 7. 发布新版本（配合 App 内「检查更新」）

版本清单 `docs/dsh-versions.json` 是 App 更新功能的唯一版本来源（= release 文档版本），
用户只能更新到清单中已发布的版本。发布新 dsh 版本的流程：

1. （可选）把新版本随 App 内置：更新 `scripts/build-deps.mjs` 与 `src-tauri/src/server.rs` 的 `DSH_VERSION`
2. 重新构建依赖压缩包：`node scripts/build-deps.mjs`（产出 `src-tauri/runtime-assets/manifest.json`）
3. 更新发布清单：
   ```bash
   DSH_RELEASE_BASE_URL="https://github.com/fisherlee/deepseek-app/releases/download" \
     node scripts/update-manifest.mjs
   ```
4. 把新 tarball 上传到 Releases（URL 与清单中一致，例如 `releases/download/dsh-<版本>/<tarball 文件名>`）
5. 提交 `docs/dsh-versions.json` 到 `main` 分支
6. 用户端「检查更新」即可看到新版本（一键最新 / 指定版本更新）

> 注意：`src-tauri/src/server.rs` 顶部的 `MANIFEST_URL` 必须指向你的仓库
> （当前已指向 `https://raw.githubusercontent.com/fisherlee/deepseek-app/main/docs/dsh-versions.json`）。
