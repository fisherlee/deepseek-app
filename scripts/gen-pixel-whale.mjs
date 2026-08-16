// 生成像素风鲸鱼 App 图标（app-icon.svg）
// 24x24 像素网格：自动为鲸鱼描边，渐变圆角底，可反复迭代
// 用法：node scripts/gen-pixel-whale.mjs
import { writeFileSync } from "node:fs";

// 像素字符 → 颜色
const PALETTE = {
  C: "#22d3ee", // 鲸鱼主体（亮青）
  c: "#0ea5e9", // 背部（深一档青，用于头顶渐变）
  W: "#f8fafc", // 肚皮（白）
  E: "#0b1220", // 瞳孔（深蓝黑）
  G: "#ffffff", // 眼神光（白）
  m: "#0e7490", // 嘴（深青）
  S: "#a5f3fc", // 喷水（浅青）
  B: "#67e8f9", // 气泡
  T: "#22d3ee", // 尾巴
  O: "#083344", // 描边（深蓝青）
};

// 24 行 × 24 列；"." 为透明
const MAP = [
  "........................",
  "..B.............SSSSS...",
  "..B.............SSSS....",
  "...........ccccSSSS.....",
  "..........cccccSSSS.....",
  ".........ccccccccccccc..",
  ".TT......cccccccccccccc.",
  ".TTT.....cccccccccccccc.",
  "..TTT....cCCCCCCCCCEE...",
  "..TTTT...cCCCCCCCCCEG...",
  "...TTTTTTCCCCCCCCCCCCC..",
  "...TTTTTTCCCCCCCCCCCCC..",
  "...TTTTTTCCCCCCCCCCCCmm.",
  "...TTTTTTCCCCCCCCCCCCCC.",
  "..TTTT...CCCCCCCCCCCCCC.",
  "..TTT....CCCCCCCCCCCCCC.",
  ".TTT.....CCCCCCCCCCCCCC.",
  ".TT......CCCCCCCCCCCCC..",
  ".........CCCCCCCCCCCC...",
  "........CCCCCWWWWWWCC...",
  ".......CCCCCWWWWWWWCC...",
  "......CCCCCCWWWWWWWCC...",
  ".....CCCCCCCWWWWWWCCC...",
  "........................",
];

// ---- 校验 ----
for (const [i, row] of MAP.entries()) {
  if (row.length !== 24) throw new Error(`第 ${i} 行长度 ${row.length} != 24`);
}

const get = (r, c) => (MAP[r]?.[c] ?? ".");
const isSolid = (r, c) => MAP[r]?.[c] && MAP[r][c] !== ".";

// 4 邻域
const NEI = [
  [-1, 0],
  [1, 0],
  [0, -1],
  [0, 1],
];

// 收集像素矩形：{x, y, color}
const rects = [];
for (let r = 0; r < 24; r++) {
  for (let c = 0; c < 24; c++) {
    const ch = MAP[r][c];
    if (ch === ".") continue;
    // 喷水/气泡：浮动细节，不参与描边
    if (ch === "S" || ch === "B") {
      rects.push({ x: c, y: r, color: PALETTE[ch] });
      continue;
    }
    const neighborSolid = NEI.every(([dr, dc]) => isSolid(r + dr, c + dc));
    if (neighborSolid) {
      rects.push({ x: c, y: r, color: PALETTE[ch] });
    } else {
      rects.push({ x: c, y: r, color: PALETTE.O }); // 描边
    }
  }
}

const cells = rects
  .map(
    (p) =>
      `<rect x="${p.x}" y="${p.y}" width="1" height="1" fill="${p.color}"/>`
  )
  .join("\n  ");

const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 24 24" shape-rendering="crispEdges">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#0b1220"/>
      <stop offset="0.55" stop-color="#1e3a8a"/>
      <stop offset="1" stop-color="#0ea5e9"/>
    </linearGradient>
  </defs>
  <rect width="24" height="24" rx="5" fill="url(#bg)"/>
  ${cells}
</svg>
`;

writeFileSync(new URL("../app-icon.svg", import.meta.url), svg);
console.log("app-icon.svg 已生成（24x24 像素鲸鱼）");
