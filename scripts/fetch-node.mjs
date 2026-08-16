// 下载并校验 Node 官方 prebuilt 二进制（按平台），解压到 src-tauri/node/
// 支持：macOS arm64/x64（tar.gz）、Windows x64（zip）
// 用法：node scripts/fetch-node.mjs
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import {
  createWriteStream,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
} from "node:fs";
import { pipeline } from "node:stream/promises";
import path from "node:path";

const VERSION = "v22.20.0";

const PLATFORM_MAP = {
  "darwin-arm64": "darwin-arm64",
  "darwin-x64": "darwin-x64",
  "win32-x64": "win-x64",
};

const plat = process.platform + "-" + process.arch;
const dist = PLATFORM_MAP[plat];
if (!dist) {
  console.error(`[fetch-node] 暂不支持的平台：${plat}`);
  process.exit(1);
}

const isWin = process.platform === "win32";
const base = `https://nodejs.org/dist/${VERSION}`;
const file = `node-${VERSION}-${dist}.${isWin ? "zip" : "tar.gz"}`;
const destDir = path.resolve("src-tauri", "node");
const dest = path.join(destDir, file);
const nodeBin = isWin
  ? path.join(destDir, "node.exe")
  : path.join(destDir, "bin", "node");

if (existsSync(nodeBin)) {
  console.log(`[fetch-node] 已存在 ${nodeBin}，跳过`);
  process.exit(0);
}

mkdirSync(destDir, { recursive: true });

console.log(`[fetch-node] 下载 ${base}/${file}`);
const res = await fetch(`${base}/${file}`);
if (!res.ok || !res.body) throw new Error(`下载失败：HTTP ${res.status}`);
await pipeline(res.body, createWriteStream(dest));

const shasRes = await fetch(`${base}/SHASUMS256.txt`);
const shasText = await shasRes.text();
const expected = shasText
  .split("\n")
  .find((l) => l.includes(file))
  ?.split(/\s+/)[0];
if (!expected) throw new Error(`SHASUMS256.txt 中找不到 ${file}`);

const actual = createHash("sha256").update(readFileSync(dest)).digest("hex");
if (actual !== expected) {
  console.error(`[fetch-node] SHA256 不匹配！\n  期望 ${expected}\n  实际 ${actual}`);
  process.exit(1);
}
console.log(`[fetch-node] SHA256 校验通过：${actual}`);

if (isWin) {
  // Windows 发行包是 zip：PowerShell Expand-Archive 解压后把内层目录内容上移
  const tmp = path.join(destDir, ".tmp-extract");
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  execFileSync(
    "powershell",
    ["-NoProfile", "-Command", `Expand-Archive -Path '${dest}' -DestinationPath '${tmp}' -Force`],
    { stdio: "inherit" }
  );
  const inner = readdirSync(tmp).find((f) => f.startsWith("node-")) || ".";
  const innerDir = path.join(tmp, inner);
  for (const f of readdirSync(innerDir)) {
    renameSync(path.join(innerDir, f), path.join(destDir, f));
  }
  rmSync(tmp, { recursive: true, force: true });
} else {
  execFileSync("tar", ["-xzf", dest, "-C", destDir, "--strip-components=1"], {
    stdio: "inherit",
  });
}

// 清理下载的压缩包（避免打进 App 造成体积浪费）
rmSync(dest, { force: true });
console.log(`[fetch-node] 完成：${nodeBin}`);
console.log(`[fetch-node] 版本：${VERSION}（${dist}），已清理下载包`);
