/**
 * Harmony 未读邮件点击无反应回归（相关改进）。
 *
 * 根因：ThreadRow 点击回调使用 LazyForEach 行创建时捕获的位置 idx；当行被稳定
 * threadId key 复用/重排后，旧 idx 可能越界或指向旧位置。Index.openThread 对越界
 * idx 直接静默 return，因此“识别到点击但无任何后续/无 Notifier.cancel/无导航”。
 *
 * 修复：点击改传稳定 threadId，在列表组件当前数据源 snapshot 中解析为最新 idx，
 * 再走原有 handleTap / onSelect（含多选态勾选）路径。
 *
 * 验证方式：直接从源码文本抽取方法体求值 + 静态点击接线断言，避免手写逻辑镜像。
 * 运行：node Jmail/harmony/tests/unread-click.test.mjs
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const ETS = join(ROOT, 'entry/src/main/ets');

let pass = 0;
let fail = 0;
function ok(cond, name, detail) {
  if (cond) { pass++; console.log(`PASS ${name}`); }
  else { fail++; console.log(`FAIL ${name}${detail ? ' ' + detail : ''}`); }
}

const listSrc = readFileSync(join(ETS, 'components/ThreadListPane.ets'), 'utf8');
const indexSrc = readFileSync(join(ETS, 'pages/Index.ets'), 'utf8');

/** 找到与 openIdx 匹配的 '}'（跳过字符串/模板/注释）。 */
function findMatchingBrace(src, openIdx) {
  let depth = 0;
  let i = openIdx;
  let mode = 'code';
  while (i < src.length) {
    const c = src[i];
    const n = src[i + 1];
    if (mode === 'code') {
      if (c === '/' && n === '/') { mode = 'line'; i += 2; continue; }
      if (c === '/' && n === '*') { mode = 'block'; i += 2; continue; }
      if (c === "'") { mode = 'single'; i++; continue; }
      if (c === '"') { mode = 'double'; i++; continue; }
      if (c === '`') { mode = 'template'; i++; continue; }
      if (c === '{') depth++;
      else if (c === '}') {
        depth--;
        if (depth === 0) return i;
      }
      i++;
      continue;
    }
    if (mode === 'line') { if (c === '\n') mode = 'code'; i++; continue; }
    if (mode === 'block') { if (c === '*' && n === '/') { mode = 'code'; i += 2; } else i++; continue; }
    if (mode === 'single') {
      if (c === '\\') { i += 2; continue; }
      if (c === "'") mode = 'code';
      i++;
      continue;
    }
    if (mode === 'double') {
      if (c === '\\') { i += 2; continue; }
      if (c === '"') mode = 'code';
      i++;
      continue;
    }
    if (mode === 'template') {
      if (c === '\\') { i += 2; continue; }
      if (c === '`') mode = 'code';
      i++;
      continue;
    }
  }
  return -1;
}

/** 从 fromPos 起按签名抽方法体。 */
function methodSrc(src, signature, fromPos = 0) {
  const start = src.indexOf(signature, fromPos);
  if (start < 0) return null;
  const open = src.indexOf('{', start + signature.length);
  if (open < 0) return null;
  const close = findMatchingBrace(src, open);
  return close < 0 ? null : src.slice(start, close + 1);
}

/** ArkTS 方法体 → 可执行 JS（仅为本测试的简单类型标注去除）。 */
function toJsMethod(src) {
  return src
    .replace(/^private\s+async\s+/, 'async ')
    .replace(/^private\s+/, '')
    .replace(/\)\s*:\s*Promise<void>\s*\{/, ') {')
    .replace(/:\s*ThreadItem\s*\)\s*:\s*boolean\s*=>/g, ') =>')
    .replace(/\(threadId:\s*number\)/g, '(threadId)')
    .replace(/\(idx:\s*number\)/g, '(idx)')
    .replace(/\)\s*:\s*boolean\s*=>/g, ') =>')
    .replace(/\)\s*:\s*void\s*\{/g, ') {')
    .replace(/:\s*number/g, '')
    .replace(/:\s*string/g, '')
    .replace(/:\s*boolean/g, '');
}

function runMethod(src, signature, fromPos = 0) {
  const body = methodSrc(src, signature, fromPos);
  if (body === null) throw new Error(`method not found: ${signature}`);
  const js = toJsMethod(body).replace(/^function\s+/, '');
  return new Function(`return { ${js} };`)();
}

// ── 1. 源码接线：ThreadRow 点击必须走稳定 threadId，不能再读位置 idx ──
const rowStart = listSrc.indexOf('struct ThreadRow');
const rowSrc = rowStart >= 0 ? listSrc.slice(rowStart) : '';
ok(!rowSrc.includes('.onClick(() => this.onSelect(this.idx))'),
  'ThreadRow：点击不再使用会过期的位置 idx');
ok(rowSrc.includes('.onClick(() => this.onOpen(this.item.threadId))'),
  'ThreadRow：点击传当前行稳定 threadId');
ok(rowSrc.includes('@Param onOpen: (threadId: number) => void'),
  'ThreadRow：新增 onOpen(threadId) 参数');
ok(!rowSrc.includes('@Param onSelect'), 'ThreadRow：移除位置 onSelect 点击参数');
ok((listSrc.match(/onOpen:\s*\(threadId: number\): void => this\.handleOpenByThread\(threadId\)/g) || []).length === 2,
  'ThreadListPane + ThreadListView：两处 rowContent 均接入 handleOpenByThread');
ok((listSrc.match(/private handleOpenByThread\(threadId: number\): void \{/g) || []).length === 2,
  'ThreadListPane + ThreadListView：各有一个稳定身份解析入口');
ok(!rowSrc.includes('onSelect(this.idx)'),
  'ThreadRow：点击路径不再间接使用旧 idx（onLongPress/swipe 仍在行动作路径）');

// ── 2. 方法行为：陈旧 idx=8 在旧路径静默 return；稳定 threadId 解析到当前 idx=0/1 ──
const openThread = runMethod(indexSrc, 'private async openThread(idx: number): Promise<void>');
const paneOpen = runMethod(listSrc, 'private handleOpenByThread(threadId: number): void');
const paneViewPos = listSrc.indexOf('export struct ThreadListView');
ok(paneViewPos > 0, 'ThreadListView 定位成功');
const listViewOpen = runMethod(listSrc, 'private handleOpenByThread(threadId: number): void', paneViewPos);

// 7 行收件箱：行 0/1 为最新未读，行 2/4 为已读（与 测试通道 现象同形）。
const dsItems = Array.from({ length: 7 }, (_, i) => ({
  threadId: 101 + i,
  from: i < 2 ? 'GZ Mail API <ad@example.test>' : `sender-${i}`,
  subject: i < 2 ? 'Jmail每日简报' : `subject-${i}`,
  unread: i < 2
}));
const rawThreads = dsItems.map((x) => ({ threadId: x.threadId, lastMessageId: x.threadId }));

// 旧路径复现：LazyForEach 复用行旧 idx 可能为 7/8（越界）——openThread 静默 return。
const oldOpened = [];
const oldCtx = {
  rawThreads,
  openThreadDto: (t, idx) => { oldOpened.push({ threadId: t.threadId, idx }); }
};
openThread.openThread.call(oldCtx, 8);
openThread.openThread.call(oldCtx, 9);
ok(oldOpened.length === 0, '旧路径复现：行旧 idx=8/9 越界时 openThread 静默 return（无后续）');
openThread.openThread.call(oldCtx, 0);
ok(oldOpened.length === 1 && oldOpened[0].idx === 0 && oldOpened[0].threadId === 101,
  '旧路径基线：合法 idx=0 仍能打开首行（验证抽取的 openThread 工作）');

// 新路径：点击只带稳定 threadId=101/102，由当前 ds 解析到 idx=0/1。
const paneCalls = [];
const paneCtx = {
  ds: { snapshot: () => dsItems },
  handleTap: (idx) => { paneCalls.push(idx); }
};
paneOpen.handleOpenByThread.call(paneCtx, 101);
paneOpen.handleOpenByThread.call(paneCtx, 102);
paneOpen.handleOpenByThread.call(paneCtx, 103);
paneOpen.handleOpenByThread.call(paneCtx, 105);
ok(JSON.stringify(paneCalls) === JSON.stringify([0, 1, 2, 4]),
  'ThreadListPane：未读行 101/102 解析为当前 idx=0/1；已读行 2/4 行为不变', `got=${paneCalls}`);

const newOpened = [];
const newCtx = {
  rawThreads,
  openThreadDto: (t, idx) => { newOpened.push({ threadId: t.threadId, idx }); }
};
for (const idx of paneCalls.slice(0, 2)) {
  openThread.openThread.call(newCtx, idx);
}
ok(newOpened.length === 2 && newOpened[0].idx === 0 && newOpened[0].threadId === 101 &&
  newOpened[1].idx === 1 && newOpened[1].threadId === 102,
  '新路径集成：未读行 101/102 经稳定身份 → 当前 idx=0/1 → openThreadDto（恢复进入阅读页）');

// ── 3. 多选态 / 宽屏 ThreadListView 仍保持原行为 ──
const viewSelectCalls = [];
const viewToggleCalls = [];
const viewCtx = {
  ds: { snapshot: () => dsItems },
  selecting: false,
  onSelect: (idx) => { viewSelectCalls.push(idx); },
  onToggleCheck: (idx) => { viewToggleCalls.push(idx); }
};
listViewOpen.handleOpenByThread.call(viewCtx, 104);
viewCtx.selecting = true;
listViewOpen.handleOpenByThread.call(viewCtx, 101);
ok(JSON.stringify(viewSelectCalls) === JSON.stringify([3]), 'ThreadListView：普通态仍按当前 idx 打开（threadId=104 → idx=3）');
ok(JSON.stringify(viewToggleCalls) === JSON.stringify([0]), 'ThreadListView：多选态仍勾选当前 idx（threadId=101 → idx=0，不误开阅读页）');

// ── 4. 多选态 ThreadListPane 走 handleTap（当前 idx），未知 threadId 有日志不抛 ──
const warnLogs = [];
globalThis.hilog = { warn: (...args) => warnLogs.push(args) };
const paneSelectCtx = {
  ds: { snapshot: () => dsItems },
  selecting: true,
  handleTap: (idx) => { paneCalls.push(`tap:${idx}`); }
};
paneOpen.handleOpenByThread.call(paneSelectCtx, 101);
ok(paneCalls[paneCalls.length - 1] === 'tap:0', 'ThreadListPane：多选态仍经 handleTap 勾选当前 idx=0');

const missingCtx = {
  ds: { snapshot: () => dsItems },
  handleTap: () => { throw new Error('must not open missing thread'); }
};
let missingThrew = false;
try {
  // 未知 threadId：不得抛、不得打开；只记录一条告警（还原原静默失败为可诊断）。
  paneOpen.handleOpenByThread.call(missingCtx, 999);
} catch (e) {
  missingThrew = true;
}
ok(!missingThrew && warnLogs.length === 1, '未知 threadId 记录 1 条告警且不打开会话');

console.log(`\nUNREAD-CLICK-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
