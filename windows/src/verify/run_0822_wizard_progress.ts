// R-20261221-001 项目协调 16:37 补充指令：向导首同步进度条——纯函数 + 组件状态推进断言。
// 状态推进用「从 AccountWizard.tsx 源码抽取事件→state 映射关键字面」的源级断言
// （无 React 渲染测试基建；组件行为以源码事实为证，进度数值以真源纯函数为证）。
// @ts-ignore 工作区无 @types/node；esbuild 打包时解析 node 内置模块
import * as assert from "node:assert";
// @ts-ignore
import { readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import { wizardProgress } from "../src/wizardProgress";

declare const process: { argv: string[]; exit(code: number): never };
const root = process.argv[2] ?? "";
const wizardSrc = readFileSync(
  join(root, "windows", "src", "src", "components", "AccountWizard.tsx"),
  "utf8",
);

let pass = 0, fail = 0;
function ok(name: string, cond: boolean): void {
  console.log(`${cond ? "PASS" : "FAIL"} ${name}`);
  cond ? pass++ : fail++;
}

// ── 纯函数（数值真源） ─────────────────────────────────────────────
{
  const p = wizardProgress(0, 6);
  ok("0/6 → determinate 0%", !p.indeterminate && p.percent === 0);
}
{
  const p = wizardProgress(3, 6);
  ok("3/6 → determinate 50%", !p.indeterminate && p.percent === 50);
}
{
  const p = wizardProgress(6, 6);
  ok("6/6 → determinate 100%", !p.indeterminate && p.percent === 100);
}
{
  const p = wizardProgress(2, null);
  ok("total=null → 半确定条", p.indeterminate);
}
{
  const p = wizardProgress(2, 0);
  ok("total=0 → 半确定条（除零防护）", p.indeterminate);
}
{
  const p = wizardProgress(2, -3);
  ok("total<0 → 半确定条", p.indeterminate);
}
{
  const p = wizardProgress(8, 6);
  ok("done>total（事件/快照竞态）→ 钳 100% 不回退", !p.indeterminate && p.percent === 100);
}
{
  const p = wizardProgress(-1, 6);
  ok("done<0 → 半确定条（异常输入防护）", p.indeterminate);
}
{
  const p = wizardProgress(1, 3);
  ok("1/3 → 33%（四舍五入口径）", !p.indeterminate && p.percent === 33);
}

// ── AccountWizard.tsx 源级推进断言（事件 → state） ────────────────
ok(
  "FolderSynced → foldersDone+1（逐夹完成计数）",
  /FolderSynced"\)\s*\{[\s\S]{0,200}setFoldersDone\(\(n\) => n \+ 1\)/.test(wizardSrc),
);
ok(
  "添加成功后取总夹数 listFolders → foldersTotal",
  /api\.listFolders\(accountId\)\.then\(\(fs\) => setFoldersTotal\(fs\.length\)\)\.catch\(\(\) => setFoldersTotal\(null\)\)/.test(wizardSrc),
);
ok(
  "提交时进度状态清零（foldersDone/foldersTotal）",
  /setFoldersDone\(0\);\s*\n\s*setFoldersTotal\(null\);/.test(wizardSrc),
);
ok(
  "进度条渲染走 wizardProgress 纯函数",
  /wizardProgress\(foldersDone,\s*foldersTotal\)/.test(wizardSrc),
);
ok(
  "半确定条走 is-indeterminate 类（无 width 内联）",
  /p\.indeterminate \? "is-indeterminate" : ""/.test(wizardSrc) &&
    /style=\{p\.indeterminate \? undefined : \{ width: `\$\{p\.percent\}%` \}\}/.test(wizardSrc),
);
ok(
  "进度条仅在 connecting/syncing 阶段可见",
  /stage === "connecting" \|\| stage === "syncing"\)\s*&&\s*\(\(\) => \{\s*\n\s*const p = wizardProgress\(/.test(wizardSrc),
);
ok(
  "progressbar 无障碍属性在位（aria-valuenow 仅确定态）",
  /aria-valuenow=\{p\.indeterminate \? undefined : p\.percent\}/.test(wizardSrc),
);

// ── styles.css 源级断言（token 复用、零新色值） ───────────────────
const cssSrc = readFileSync(join(root, "windows", "src", "src", "styles.css"), "utf8");
ok(
  ".wizard-progress 与 updatebanner-progress 同规则组（复用同组 token）",
  /\.updatebanner-progress,\s*\n\.wizard-progress \{/.test(cssSrc) &&
    /\.updatebanner-progress-fill,\s*\n\.wizard-progress-fill \{/.test(cssSrc),
);
{
  // 进度条视觉块内不得出现新 hex 色值
  const block = cssSrc.slice(cssSrc.indexOf(".updatebanner-progress,"), cssSrc.indexOf("@keyframes updIndet"));
  ok("进度条视觉块 0 新色值（全 var()/color-mix）", !/#[0-9a-fA-F]{3,8}\b/.test(block));
}

console.log(`\nVERIFY-0822-WIZARD-PROGRESS ${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
if (fail > 0) process.exit(1);
