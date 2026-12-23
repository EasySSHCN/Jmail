// Jmail Harmony 向导进度纯函数单测（R-20261221-001 项目协调 16:37 补充指令）
// 背景：harmony/ ArkTS 侧无 jest / ohos test 基建，仿 test-harmony-body-estimate.mjs：
//       从 WizardProgress.ets 源码抽取 export 纯函数原文求值后断言（被测 = 仓库唯一真源，
//       无重实现替身，规避"桩失真假绿"案例库规则）。同时源级断言 AccountWizardPane 接线。
// 运行：node scripts/test-harmony-wizard-progress.mjs   （PASS exit 0 / FAIL exit 1）
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const srcPath = join(root, 'harmony/entry/src/main/ets/commons/WizardProgress.ets');
const src = readFileSync(srcPath, 'utf8');

// 抽取 wizardProgress 函数原文（剥 export/类型标注后求值）
const start = src.indexOf('export function wizardProgress');
if (start < 0) {
  console.error('FAIL: WizardProgress.ets 中找不到 export function wizardProgress');
  process.exit(1);
}
const end = src.indexOf('\n}', start);
const fnSrc = src.slice(start, end + 2)
  .replace('export function', 'function')
  .replace(/:\s*(number|boolean|string|WizardProgressView)\b/g, '')
  .replace(/interface WizardProgressView \{[\s\S]*?\n\}/, ''); // 接口仅类型面，求值剔除
const wizardProgress = new Function(`${fnSrc}; return wizardProgress;`)();

let pass = 0, fail = 0;
function check(name, cond, actual, expected) {
  const ok = !!cond;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${ok ? '' : ` actual=${JSON.stringify(actual)} expected=${JSON.stringify(expected)}`}`);
  ok ? pass++ : fail++;
}

// 数值口径（与 Windows run_0822_wizard_progress.ts / Android WizardProgressTest 对齐）
let r = wizardProgress(0, 6);
check('0/6 → determinate 0%', !r.indeterminate && r.percent === 0, r, { indeterminate: false, percent: 0 });
r = wizardProgress(3, 6);
check('3/6 → determinate 50%', !r.indeterminate && r.percent === 50, r, { indeterminate: false, percent: 50 });
r = wizardProgress(6, 6);
check('6/6 → determinate 100%', !r.indeterminate && r.percent === 100, r, { indeterminate: false, percent: 100 });
r = wizardProgress(1, 3);
check('1/3 → determinate 33%（显示取整口径）', !r.indeterminate && r.percent === 33, r, { indeterminate: false, percent: 33 });
r = wizardProgress(2, -1);
check('total<0（listFolders 失败）→ 半确定', r.indeterminate, r.indeterminate, true);
r = wizardProgress(2, 0);
check('total=0（除零防护）→ 半确定', r.indeterminate, r.indeterminate, true);
r = wizardProgress(-1, 6);
check('done<0（异常输入防护）→ 半确定', r.indeterminate, r.indeterminate, true);
r = wizardProgress(8, 6);
check('done>total（事件/快照竞态）→ 钳 100 不回退', !r.indeterminate && r.percent === 100, r, { indeterminate: false, percent: 100 });

// AccountWizardPane.ets 源级接线断言（进度条可见且随事件推进）
const panePath = join(root, 'harmony/entry/src/main/ets/components/AccountWizardPane.ets');
const pane = readFileSync(panePath, 'utf8');
check('FolderSynced → foldersDone+1（逐夹计数）', /FolderSynced'\) \{[\s\S]{0,200}this\.foldersDone \+= 1;/.test(pane), 'foldersDone+=1', 'present');
check('添加成功后取总夹数 listFolders → foldersTotal', /JmailRepository\.listFolders\(accountId\)\)\.length;/.test(pane), 'listFolders.length', 'present');
check('半确定走 LoadingProgress（token 色）', /LoadingProgress\(\)\r?\n[\s\S]{0,120}app\.color\.c_primary/.test(pane), 'LoadingProgress', 'present');
check('确定态走 Progress Linear（token 色）', /ProgressType\.Linear[\s\S]{0,120}app\.color\.c_primary/.test(pane), 'Progress.Linear', 'present');
check('进度判定走 wizardProgress 纯函数', /wizardProgress\(this\.foldersDone, this\.foldersTotal\)/.test(pane), 'wizardProgress', 'present');
check('提交时进度状态清零', /this\.foldersDone = 0;\s*\n\s*this\.foldersTotal = -1;/.test(pane), 'reset', 'present');

console.log(`TEST-HARMONY-WIZARD-PROGRESS ${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
