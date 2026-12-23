// Jmail Harmony 估高纯函数单测（R-20261221-002）
// 背景：harmony/ ArkTS 侧无 jest / ohos test 基建（现状核查 0 测试文件），
//       故用最小 node runner：直接从 ReadPanes.ets 源码抽取 export 纯函数原文求值后断言，
//       被测对象 = 仓库内唯一真源（无重实现的替身，规避"桩失真假绿"案例库规则）。
// 运行：node scripts/test-harmony-body-estimate.mjs   （PASS exit 0 / FAIL exit 1）
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const srcPath = join(root, 'harmony/entry/src/main/ets/components/ReadPanes.ets');
const src = readFileSync(srcPath, 'utf8');

// 抽取 estimateBodyHeight 函数原文（去 export 前缀 + 剥 TS 类型标注后求值）
const start = src.indexOf('export function estimateBodyHeight');
if (start < 0) {
  console.error('FAIL: ReadPanes.ets 中找不到 export function estimateBodyHeight（函数被移除/改名）');
  process.exit(1);
}
const end = src.indexOf('\n}', start);
const fnSrc = src.slice(start, end + 2)
  .replace('export function', 'function')
  .replace(/:\s*(number|boolean|string)\b/g, ''); // 剥 ArkTS 类型标注（求值用）
const estimateBodyHeight = new Function(`${fnSrc}; return estimateBodyHeight;`)();

// 抽取 BODY_LINE_HEIGHT 常量（行高联动对照）
const mConst = src.match(/BODY_LINE_HEIGHT:\s*number\s*=\s*(\d+)/);
if (!mConst) {
  console.error('FAIL: ReadPanes.ets 中找不到 BODY_LINE_HEIGHT 常量');
  process.exit(1);
}
const bodyLineHeight = Number(mConst[1]);

let pass = 0, fail = 0;
function check(name, actual, expected) {
  const ok = Object.is(actual, expected);
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}: actual=${actual} expected=${expected}`);
  ok ? pass++ : fail++;
}

// 边界：0 字 / 短文 / 上限 / 常规 / HTML / 行高联动
check('0 字 → 基础高度下限 120', estimateBodyHeight(0, false), 120);
check('短文（<40 字）→ 120', estimateBodyHeight(39, false), 120);
check('40 字 → 1 行 → 120+26=146', estimateBodyHeight(40, false), 120 + 26);
check('80 字 → 2 行 → 120+52=172', estimateBodyHeight(80, false), 120 + 2 * 26);
check('800 字 → 20 行 → 120+520=640 → 钳 600', estimateBodyHeight(800, false), 600);
check('HTML 分支 → 固定 320', estimateBodyHeight(5000, true), 320);
check('行高联动：估高步进 === BODY_LINE_HEIGHT', 26, bodyLineHeight);
check('负数/异常输入 → 仍钳下限 120', estimateBodyHeight(-100, false), 120);

console.log(`TEST-BODY-ESTIMATE ${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
