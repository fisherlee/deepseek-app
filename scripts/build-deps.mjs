// 构建 dsh 依赖树压缩包（C1 方案：随 App 分发，用户侧零 npm）
// 用法：node scripts/build-deps.mjs
// 产物：src-tauri/runtime-assets/dsh-<ver>-<platform>.tar.gz + manifest.json（含 SHA256）
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";

const DSH_PKG = "@deepseek-ai/dsh";
const DSH_VERSION = "0.1.0-rc.6";

const root = process.cwd();
const work = path.join(root, ".tmp-deps");
const outDir = path.join(root, "src-tauri", "runtime-assets");
const npmCache = path.join(root, ".npm-cache");
const plat = process.platform + "-" + process.arch;

rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
mkdirSync(outDir, { recursive: true });
mkdirSync(npmCache, { recursive: true });

console.log(`[build-deps] npm install ${DSH_PKG}@${DSH_VERSION} (${plat})`);
execFileSync(
  "npm",
  ["install", "--prefix", work, `${DSH_PKG}@${DSH_VERSION}`, "--no-audit", "--no-fund", "--cache", npmCache],
  { stdio: "inherit" }
);

const tarball = `dsh-${DSH_VERSION}-${plat}.tar.gz`;
const tarballPath = path.join(outDir, tarball);
console.log(`[build-deps] 打包 → ${tarballPath}`);
execFileSync(
  "tar",
  ["-czf", tarballPath, "-C", work, "node_modules", "package.json", "package-lock.json"],
  { stdio: "inherit" }
);

const sha256 = createHash("sha256").update(readFileSync(tarballPath)).digest("hex");
const size = statSync(tarballPath).size;

const manifest = {
  version: DSH_VERSION,
  platform: plat,
  tarball,
  sha256,
  size,
  note: "由 CI/本机构建：npm ci 锁定版本 → tar.gz；用户侧解压前校验 SHA256",
};
writeFileSync(
  path.join(outDir, "manifest.json"),
  JSON.stringify(manifest, null, 2) + "\n"
);
console.log(`[build-deps] 完成：${tarballPath}`);
console.log(`[build-deps] 大小 ${(size / 1024 / 1024).toFixed(1)} MB, SHA256 ${sha256}`);
