// 生成/更新发布清单 docs/dsh-versions.json（= release 文档版本）
// 用法（在 build-deps.mjs 之后）：
//   node scripts/update-manifest.mjs
//   DSH_RELEASE_BASE_URL="https://github.com/<你的用户名>/deepseek-app/releases/download" \
//     node scripts/update-manifest.mjs
// 说明：
//   - 清单是 App「检查更新」的唯一版本来源：只有出现在这里的版本才可被更新
//   - 每个平台的 tarball 需先上传到 Releases（或任意固定 URL），URL 写入清单
//   - 提交 docs/dsh-versions.json 到仓库 main 分支即可被 App 读取
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import path from "node:path";

const root = process.cwd();
const metaPath = path.join(root, "src-tauri", "runtime-assets", "manifest.json");
if (!existsSync(metaPath)) {
  console.error("[update-manifest] 未找到 src-tauri/runtime-assets/manifest.json，请先运行 node scripts/build-deps.mjs");
  process.exit(1);
}
const meta = JSON.parse(readFileSync(metaPath, "utf8"));

const baseUrl =
  process.env.DSH_RELEASE_BASE_URL ||
  "https://github.com/<你的用户名>/deepseek-app/releases/download";
const docPath = path.join(root, "docs", "dsh-versions.json");

let doc = { channel: "release", updatedAt: new Date().toISOString(), versions: [] };
if (existsSync(docPath)) doc = JSON.parse(readFileSync(docPath, "utf8"));
doc.channel = "release";

const tb = {
  url: `${baseUrl}/dsh-${meta.version}/${meta.tarball}`,
  sha256: meta.sha256,
};
const entry = doc.versions.find((v) => v.version === meta.version);
if (entry) {
  entry.tarballs = entry.tarballs || {};
  entry.tarballs[meta.platform] = tb;
} else {
  doc.versions.push({ version: meta.version, notes: "", tarballs: { [meta.platform]: tb } });
}
doc.updatedAt = new Date().toISOString();

writeFileSync(docPath, JSON.stringify(doc, null, 2) + "\n");
console.log(`[update-manifest] 已更新 ${docPath}`);
console.log(`[update-manifest] 版本 ${meta.version} (${meta.platform}) → ${tb.url}`);
console.log(`[update-manifest] 记得把 tarball 上传到该 URL，并把清单提交到仓库 main 分支`);
