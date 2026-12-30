// P1 夹级进度离线断言（收取进度对话框-设计-20261228；run_foldermap 风格）：
//   A. parseFolderNm：mock core engine FolderStarted/FolderSynced/Cancelled detail 序列
//      （engine.rs:420-436/474-478 原文格式「文件夹 N/M：…」）
//   B. 夹级 N/M reducer 语义：FolderStarted 换行推进、FolderSynced 计数不回退、
//      running 复位、Cancelled 不动 N/M
//   C. 账号级进度公式：账号段 = (已完成账号 + 夹级占比)/总账号 × 100
//   D. i18n sync.foldersScan 三语键面齐备 + {n}/{m} 插槽
//   E. progress.tsx 0 处硬编码十六进制色值（token 化门禁）
// 桩形状对齐真实事件 DTO（commands.rs SyncEventDto: accountId/kind/folder/detail）。
import { parseFolderNm } from "../src-sync/folderNm";
import { translate } from "../src/i18n";
import { readFileSync } from "node:fs";
import { join } from "node:path";
// 源文件路径经 argv[2] 传根（esbuild bundle 后 import.meta.url 不可用——
// 与 run_0822_wizard_progress 同口径）：node bundle.mjs <Jmail 根>
const root = process.argv[2];
if (!root) {
  console.error("usage: node bundle.mjs <Jmail-root>");
  process.exit(2);
}
const uiRoot = join(root, "windows", "src");

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ── A. parseFolderNm：mock 事件 detail 序列（engine.rs 原文格式） ─────────────
const engineDetails = [
  { kind: "FolderStarted", detail: "文件夹 1/4：开始同步 收件箱", want: { n: 1, m: 4 } },
  { kind: "FolderSynced", detail: "文件夹 1/4：拉新 12", want: { n: 1, m: 4 } },
  { kind: "FolderStarted", detail: "文件夹 2/4：开始同步 INBOX.报表", want: { n: 2, m: 4 } },
  { kind: "FolderSynced", detail: "文件夹 2/4：Noselect 容器，跳过抓取", want: { n: 2, m: 4 } },
  { kind: "FolderStarted", detail: "文件夹 3/4：开始同步 已发送", want: { n: 3, m: 4 } },
  { kind: "FolderSynced", detail: "文件夹 3/4：拉新 0", want: { n: 3, m: 4 } },
  { kind: "FolderStarted", detail: "文件夹 4/4：开始同步 草稿箱", want: { n: 4, m: 4 } },
];
for (const [i, ev] of engineDetails.entries()) {
  const got = parseFolderNm(ev.detail);
  check(
    `A${i + 1} ${ev.kind}「${ev.detail}」→ N=${ev.want.n}/M=${ev.want.m}`,
    got !== null && got.n === ev.want.n && got.m === ev.want.m,
    JSON.stringify(got),
  );
}
check("A8 非夹级 detail（新邮件落库 #42）→ null", parseFolderNm("新邮件落库 #42") === null);
check("A9 空串 → null", parseFolderNm("") === null);
check("A10 零分母「文件夹 0/0」→ null", parseFolderNm("文件夹 0/0：x") === null);
check("A11 N>M 越界 → null", parseFolderNm("文件夹 5/4：x") === null);
check(
  "A12 取消 detail「用户取消（已完成 2/4 文件夹…）」不匹配夹级格式（Cancelled 不动 N/M）",
  parseFolderNm("用户取消（已完成 2/4 文件夹；已拉取数据已落库）") === null,
);

// ── B. reducer 语义（mock progress.tsx 消费循环：foldN/foldM 状态机） ──────────
type Ev = { accountId: number; kind: string; folder: string | null; detail: string };
function reducer(events: Ev[], runStates: string[]) {
  let foldN = 0, foldM = 0, folderLine = "", running = true;
  const history: string[] = [];
  let ri = 0;
  for (const ev of events) {
    if (runStates[ri] === "running" && ev.kind === "__running__") { /* noop */ }
    if (ev.kind === "FolderStarted") {
      const nm = parseFolderNm(ev.detail);
      if (nm) { foldN = nm.n; foldM = nm.m; }
      if (ev.folder) folderLine = ev.folder;
    } else if (ev.kind === "FolderSynced") {
      const nm = parseFolderNm(ev.detail);
      if (nm) { foldN = Math.max(foldN, nm.n); foldM = nm.m; }
    } else if (ev.kind === "Cancelled") {
      // cancelling 置位；N/M 不动（保留已达成的进度读数）
    }
    history.push(`${foldN}/${foldM}:${folderLine}`);
  }
  return { foldN, foldM, folderLine, history };
}
const seq: Ev[] = [
  { accountId: 7, kind: "Started", folder: null, detail: "开始同步" },
  { accountId: 7, kind: "FolderStarted", folder: "INBOX", detail: "文件夹 1/3：开始同步 收件箱" },
  { accountId: 7, kind: "FolderSynced", folder: "INBOX", detail: "文件夹 1/3：拉新 5" },
  { accountId: 7, kind: "FolderStarted", folder: "Sent", detail: "文件夹 2/3：开始同步 已发送" },
  { accountId: 7, kind: "FolderSynced", folder: "Sent", detail: "文件夹 2/3：Noselect 容器，跳过抓取" },
  { accountId: 7, kind: "Cancelled", folder: null, detail: "用户取消：文件夹 已发送 读取中断（已拉取数据已落库）" },
];
const red = reducer(seq, ["running"]);
check(
  "B1 FolderStarted 驱动夹级 N/M 与当前夹名（FolderStarted 为权威事件源）",
  red.foldN === 2 && red.foldM === 3 && red.folderLine === "Sent",
  `n/m=${red.foldN}/${red.foldM} line=${red.folderLine}`,
);
check(
  "B2 FolderSynced 计数不回退（Noselect/FolderSynced 与 FolderStarted 一致推进）",
  red.history.every((h) => !h.startsWith("1/3:Sent")),
  JSON.stringify(red.history),
);

// ── C. 账号级进度公式（progress.tsx 折算口径） ───────────────────────────────
function accountProgress(index: number, total: number, state: string, foldN: number, foldM: number, allDone: boolean): number {
  const foldRatio = foldM > 0 && foldN > 0 ? Math.min(foldN / foldM, 1) : 0.5;
  return allDone ? 100 : Math.round(((index + (state === "done" ? 1 : foldRatio)) / Math.max(total, 1)) * 100);
}
check(
  "C1 第 1/2 账号 · 夹 3/4 → 25+37.5≈38%",
  accountProgress(0, 2, "running", 3, 4, false) === 38,
  String(accountProgress(0, 2, "running", 3, 4, false)),
);
check("C2 第 1/2 账号 · 夹级未知 → 原 0.5 兜底 = 25%", accountProgress(0, 2, "running", 0, 0, false) === 25);
check("C3 第 2/2 账号 done → 100%", accountProgress(1, 2, "done", 4, 4, false) === 100);
check("C4 all_done → 100%", accountProgress(0, 3, "done", 0, 0, true) === 100);
check("C5 夹级占比封顶 1（N=M 不越界）", accountProgress(0, 4, "running", 4, 4, false) === 25);

// ── D. i18n sync.foldersScan 三语 ────────────────────────────────────────────
const zh = translate("zh", "sync.foldersScan", { n: 3, m: 8 });
const tw = translate("zh-TW", "sync.foldersScan", { n: 3, m: 8 });
const en = translate("en", "sync.foldersScan", { n: 3, m: 8 });
check("设计项 zh「检查所有文件夹（第 3 个/共 8 个）」", zh === "检查所有文件夹（第 3 个/共 8 个）", zh);
check("设计项 zh-TW「檢查所有資料夾（第 3 個/共 8 個）」", tw === "檢查所有資料夾（第 3 個/共 8 個）", tw);
check("设计项 en「Checking all folders (3 of 8)」", en === "Checking all folders (3 of 8)", en);
check("设计项 未知键回退键名（不抛异常）", translate("zh", "sync.foldersScan.missing") === "sync.foldersScan.missing");

// ── E. token 化门禁：progress.tsx 0 处硬编码十六进制色值 ─────────────────────
const src = readFileSync(join(uiRoot, "src-sync", "progress.tsx"), "utf8");
const hexHits = src.match(/#[0-9a-fA-F]{3,8}\b/g) ?? [];
check("E1 progress.tsx 0 处硬编码十六进制色值（全部走 tokens）", hexHits.length === 0, JSON.stringify(hexHits));
check(
  "E2 progress.tsx 引用 tokens.color（design/tokens.json v0.3.0）",
  src.includes("tokens.color[theme]") && src.includes('from "../src/tokens"'),
);
check(
  "E3 i18n 三处键面落盘（zh/zh-TW/en 各含 sync.foldersScan）",
  (() => {
    const i18n = readFileSync(join(uiRoot, "src", "i18n.ts"), "utf8");
    return (i18n.match(/"sync\.foldersScan"/g) ?? []).length === 3;
  })(),
);
check(
  "E4 FolderStarted 驱动当前夹名（不再用 FolderSynced 换行）",
  src.includes('ev.kind === "FolderStarted"') &&
    !src.includes('if (ev.kind === "FolderSynced") {\n          if (ev.folder) setFolderLine'),
);
check(
  "E5 成功自动关闭 1500ms / 失败不自动关（现有行为保持）",
  src.includes("}, 1500);") && src.includes("!allDone || failSummary"),
);

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
