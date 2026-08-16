// dsh 更新技能脚本：由 agent（bash 工具）调用。
// 职责：读取发布清单 → 校验目标版本 → 与当前版本比较 → 写入更新信号文件（update-pending.json）。
// 实际的下载/解压/回滚/重启由 App 壳（Rust）执行。
// 用法：DSH_ENV_FILE=<env.json 路径> node dsh-update.mjs [版本号|latest]
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import path from "node:path";

const envPath = process.env.DSH_ENV_FILE;
if (!envPath) {
  console.log("错误：缺少 DSH_ENV_FILE 环境变量（技能配置异常）");
  process.exit(1);
}

let env;
try {
  env = JSON.parse(readFileSync(envPath, "utf8"));
} catch (e) {
  console.log(`错误：无法读取运行环境信息 ${envPath}：${e.message}`);
  process.exit(1);
}

const want = process.argv[2] || "latest";

// 1. 拉取发布清单（release 文档版本）
let manifest;
try {
  const res = await fetch(env.manifestUrl, { signal: AbortSignal.timeout(20000) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  manifest = await res.json();
} catch (e) {
  console.log(`错误：获取版本清单失败：${e.message}（请检查网络或发布清单地址）`);
  process.exit(1);
}
if (!Array.isArray(manifest.versions) || manifest.versions.length === 0) {
  console.log("错误：发布清单为空");
  process.exit(1);
}

// 2. 版本解析与排序（降序；正式版 > 预发布版）
function parseVersion(s) {
  const m = /^(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?$/.exec(String(s).trim());
  if (!m) return null;
  return { nums: m[1].split(".").map(Number), pre: m[2] ? m[2].split(".") : [] };
}
function cmp(a, b) {
  const pa = parseVersion(a), pb = parseVersion(b);
  if (!pa || !pb) return 0;
  for (let i = 0; i < Math.max(pa.nums.length, pb.nums.length); i++) {
    const x = pa.nums[i] || 0, y = pb.nums[i] || 0;
    if (x !== y) return x - y;
  }
  if (pa.pre.length === 0 && pb.pre.length === 0) return 0;
  if (pa.pre.length === 0) return 1;
  if (pb.pre.length === 0) return -1;
  for (let i = 0; i < Math.max(pa.pre.length, pb.pre.length); i++) {
    const x = pa.pre[i] ?? "", y = pb.pre[i] ?? "";
    if (x === y) continue;
    const nx = /^\d+$/.test(x), ny = /^\d+$/.test(y);
    if (nx && ny) return Number(x) - Number(y);
    if (nx) return -1;
    if (ny) return 1;
    return x < y ? -1 : 1;
  }
  return 0;
}
const sorted = [...manifest.versions].sort((a, b) => cmp(b.version, a.version));
const available = sorted.map((v) => v.version);

// 3. 确定目标版本
let target;
if (want === "latest") {
  target = sorted[0].version;
} else if (available.includes(want)) {
  target = want;
} else {
  console.log(
    `错误：版本 ${want} 不在发布清单中（仅支持 release 已发布版本）。可用版本：${available.join("、")}`
  );
  process.exit(1);
}

// 4. 与当前版本比较
const markerPath = path.join(env.runtimeDir, ".dsh-runtime.json");
let current = env.dshVersion;
try {
  if (existsSync(markerPath)) current = JSON.parse(readFileSync(markerPath, "utf8")).version;
} catch {}
if (target === current) {
  console.log(`当前已是最新版本 ${current}，无需更新`);
  process.exit(0);
}

// 5. 写入更新信号，交给 App 壳执行
const pending = path.join(env.dataDir, "update-pending.json");
try {
  writeFileSync(pending, JSON.stringify({ version: target, requestedAt: Date.now() }));
  console.log(
    `已请求更新 DeepSeek Harness 到 ${target}（当前 ${current}），服务将自动重启，请稍候…`
  );
} catch (e) {
  console.log(`错误：写入更新请求失败：${e.message}`);
  process.exit(1);
}
