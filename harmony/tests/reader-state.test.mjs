/**
 * Harmony 阅读区残留修复（0.8.25）Node 静态/纯逻辑测试。
 * 覆盖：clearReading、loadThreads/账户/刷新/批量调用、readSeq/thread/account 晚到丢弃、
 * openThreadDto / ensureBodies 晚到写回保护、selectedIndex 渲染兜底。
 * 运行：node harmony/tests/reader-state.test.mjs
 * 结果行：READER-STATE-TEST-RESULT=PASS|FAIL pass=N fail=N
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

const indexSrc = readFileSync(join(ETS, 'pages/Index.ets'), 'utf8');

/** 找到与 openIdx 处 '{' 匹配的 '}'（跳过字符串/模板/注释）。 */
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

/** 按签名抽方法体（签名出现的第一个 '{' 到匹配 '}'）。 */
function methodSrc(src, signature) {
  const start = src.indexOf(signature);
  if (start < 0) return null;
  const open = src.indexOf('{', start + signature.length);
  if (open < 0) return null;
  const close = findMatchingBrace(src, open);
  return close < 0 ? null : src.slice(start, close + 1);
}

/** ArkTS 方法体 → 可作为 JS 对象方法的文本（去类型标注；测试专用）。 */
function toJsMethod(src) {
  return src
    .replace(/^private\s+async\s+/, 'async ')
    .replace(/^private\s+/, '')
    .replace(/\)\s*:\s*Promise<void>\s*\{/, ') {')
    .replace(/\)\s*:\s*boolean\s*=>/g, ') =>')
    .replace(/\)\s*:\s*void\s*=>/g, ') =>')
    .replace(/\)\s*:\s*boolean\s*\{/g, ') {')
    .replace(/\)\s*:\s*void\s*\{/g, ') {')
    .replace(/\b(const|let)\s+(\w+)\s*:\s*MessageDto\[\]/g, '$1 $2')
    .replace(/\b(const|let)\s+(\w+)\s*:\s*number/g, '$1 $2')
    .replace(/\b(const|let)\s+(\w+)\s*:\s*string/g, '$1 $2')
    .replace(/\b(const|let)\s+(\w+)\s*:\s*boolean/g, '$1 $2')
    .replace(/:\s*MessageDto\[\]/g, '')
    .replace(/:\s*ThreadDto/g, '')
    .replace(/:\s*number/g, '')
    .replace(/:\s*string/g, '')
    .replace(/:\s*boolean/g, '')
    .replace(/:\s*Error/g, '')
    .replace(/\s+as\s+Error/g, '');
}

// ─────────────────────────────────────────────────────────────
// 1. clearReading 定义与纯逻辑行为（源文本抽取 + 假 this）
// ─────────────────────────────────────────────────────────────
const clearSrc = methodSrc(indexSrc, 'private clearReading(): void');
ok(clearSrc !== null, 'Index.clearReading 可抽取');

let readerProto = null;
if (clearSrc !== null) {
  try {
    readerProto = new Function(`return { ${toJsMethod(clearSrc)} };`)();
  } catch (e) {
    ok(false, 'clearReading 转 JS 失败', String(e && e.message));
  }
}
ok(readerProto !== null && typeof readerProto.clearReading === 'function', 'clearReading 可执行');

function freshCtx(overrides = {}) {
  return {
    readSeq: 3,
    readThreadId: 22,
    readAccountId: 7,
    selectedIndex: 4,
    readMessages: [{ id: 1 }],
    readSubject: '旧主题',
    readCount: 1,
    readLoading: true,
    readBodyError: 'old error',
    extraSheetVisible: true,
    imagesAllowed: true,
    threadLabelIds: [1, 2],
    seenTimer: -1,
    clearedSeen: 0,
    clearSeenTimer() { this.clearedSeen++; },
    ...overrides,
  };
}

if (readerProto !== null) {
  const ctx = freshCtx();
  readerProto.clearReading.call(ctx);
  ok(ctx.readSeq === 4, 'clearReading：readSeq 递增（作废旧请求）');
  ok(ctx.readThreadId === -1 && ctx.readAccountId === -1, 'clearReading：清 readThreadId/readAccountId');
  ok(ctx.selectedIndex === -1, 'clearReading：selectedIndex = -1');
  ok(Array.isArray(ctx.readMessages) && ctx.readMessages.length === 0, 'clearReading：清空 readMessages');
  ok(ctx.readSubject === '', 'clearReading：清空 readSubject');
  ok(ctx.readCount === 0, 'clearReading：readCount = 0');
  ok(ctx.readLoading === false, 'clearReading：readLoading = false');
  ok(ctx.readBodyError === '', 'clearReading：清 readBodyError');
  ok(ctx.extraSheetVisible === false, 'clearReading：关 extraSheetVisible');
  ok(ctx.imagesAllowed === false, 'clearReading：imagesAllowed 复位');
  ok(Array.isArray(ctx.threadLabelIds) && ctx.threadLabelIds.length === 0, 'clearReading：清 threadLabelIds');
  ok(ctx.clearedSeen === 1, 'clearReading：取消延迟已读定时器');
}

// ─────────────────────────────────────────────────────────────
// 2. 调用点静态断言：所有文件夹/账户/刷新/同步/批量/列表清空路径
// ─────────────────────────────────────────────────────────────
const loadThreadsSrc = methodSrc(indexSrc, 'private async loadThreads(reset: boolean)');
ok(loadThreadsSrc !== null, 'Index.loadThreads 可抽取');
if (loadThreadsSrc !== null) {
  const clearPos = loadThreadsSrc.indexOf('this.clearReading()');
  const awaitPos = loadThreadsSrc.indexOf('await ');
  const resetPos = loadThreadsSrc.indexOf('if (reset)');
  ok(clearPos > 0 && clearPos < awaitPos, 'loadThreads：clearReading 位于任何 await 之前');
  ok(resetPos >= 0 && resetPos < clearPos, 'loadThreads：仅在 reset=true 分支清阅读区');
}

const callSites = [
  ['private async selectAccount(accountId: number): Promise<void>', 'selectAccount'],
  ['private async openFolder(accountId: number, folderId: number, folderName: string): Promise<void>', 'openFolder'],
  ['private async onRefreshList(): Promise<void>', 'onRefreshList'],
  ['private async runSync(): Promise<void>', 'runSync'],
  ['private async afterMove(): Promise<void>', 'afterMove'],
];
for (const [sig, name] of callSites) {
  const src = methodSrc(indexSrc, sig);
  ok(src !== null, `Index.${name} 可抽取`);
  if (src !== null) {
    const clearPos = src.indexOf('this.clearReading()');
    const firstAwait = src.indexOf('await ');
    ok(clearPos > 0, `${name}：调用 clearReading()`);
    ok(firstAwait < 0 || clearPos < firstAwait, `${name}：clearReading 在任何 await 之前（即时清 UI）`);
  }
}

const loadAccountsSrc = methodSrc(indexSrc, 'private async loadAccounts(): Promise<void>');
ok(loadAccountsSrc !== null, 'Index.loadAccounts 可抽取');
if (loadAccountsSrc !== null) {
  const elsePos = loadAccountsSrc.indexOf('} else {');
  const clearPos = loadAccountsSrc.indexOf('this.clearReading()');
  ok(elsePos >= 0 && clearPos > elsePos, 'loadAccounts：无账户（列表清空）分支 clearReading');
}

const batchSrc = methodSrc(indexSrc, 'private async onBatchAction(action: string): Promise<void>');
ok(batchSrc !== null, 'Index.onBatchAction 可抽取');
if (batchSrc !== null) {
  ok(batchSrc.includes('await this.loadThreads(true);'), 'onBatchAction：批量删除/移动后走 loadThreads(true)（内含 clearReading）');
  ok(/if \(action === 'move'\)[\s\S]{0,200}this\.clearReading\(\);[\s\S]{0,120}this\.selectedIndex = this\.checkedIdx\[0\];/.test(batchSrc),
    'onBatchAction move：先 clearReading 再临时选中目标行');
  ok(batchSrc.indexOf('await this.loadThreads(true);') > batchSrc.indexOf('await moveThreadTo('),
    'onBatchAction：批量删除/归档移动完成后才重载列表并清阅读区');
}
const archiveAt = methodSrc(indexSrc, 'private async onArchiveAt(idx: number): Promise<void>');
const deleteAt = methodSrc(indexSrc, 'private async onDeleteAt(idx: number): Promise<void>');
ok(archiveAt !== null && /this\.clearReading\(\);[\s\S]{0,120}this\.selectedIndex = idx;/.test(archiveAt),
  'onArchiveAt：先清阅读区再设置操作行');
ok(deleteAt !== null && /this\.clearReading\(\);[\s\S]{0,120}this\.selectedIndex = idx;/.test(deleteAt),
  'onDeleteAt：先清阅读区再设置操作行');

// 其它会重载列表的入口最终都走 loadThreads(true)
for (const sig of [
  'private async resolveFirstConflict(keepLocal: boolean): Promise<void>',
  'private async runUndo(): Promise<void>',
  'private async applyMove(target: FolderDto): Promise<void>',
  'private async moveThreadToUse(t: ThreadDto, use: string): Promise<void>',
]) {
  const src = methodSrc(indexSrc, sig);
  ok(src !== null && (src.includes('await this.loadThreads(true);') || src.includes('await this.afterMove();')),
    `${sig.slice(0, 40)}… 最终走 loadThreads(true)/afterMove`);
}
const navigateSrc = methodSrc(indexSrc, 'private navigateDrawer(dest: string): void');
ok(navigateSrc !== null && navigateSrc.includes('this.loadThreads(true);'), 'navigateDrawer 聚合入口 loadThreads(true) 清阅读区');
const backupHook = indexSrc.match(/onRestored: \(\): void => \{[\s\S]{0,220}\}/);
ok(backupHook !== null && backupHook[0].includes('this.loadThreads(true);'), '备份恢复 onRestored → loadThreads(true) 清阅读区');

// ─────────────────────────────────────────────────────────────
// 3. readSeq / thread / account 晚到丢弃（源方法抽取 + 可控 Promise）
// ─────────────────────────────────────────────────────────────
const openSrc = methodSrc(indexSrc, 'private async openThreadDto(t: ThreadDto, knownIdx: number = -1): Promise<void>');
ok(openSrc !== null, 'Index.openThreadDto 可抽取');
const ensureSrc = methodSrc(indexSrc, 'private async ensureBodies(): Promise<void>');
ok(ensureSrc !== null, 'Index.ensureBodies 可抽取');

if (clearSrc !== null && openSrc !== null && ensureSrc !== null) {
  let openProto = null;
  let ensureProto = null;
  try {
    openProto = new Function(`return { ${toJsMethod(openSrc)} };`)();
    ensureProto = new Function(`return { ${toJsMethod(ensureSrc)} };`)();
  } catch (e) {
    ok(false, 'openThreadDto/ensureBodies 转 JS 失败', String(e && e.message));
  }
  ok(openProto !== null && ensureProto !== null, 'openThreadDto / ensureBodies 可执行');

  if (openProto !== null && ensureProto !== null) {
    // 静态序：校验必须早于写回
    ok(openSrc.indexOf('this.clearReading();') > 0 &&
      openSrc.indexOf('this.clearReading();') < openSrc.indexOf('await JmailRepository'),
      'openThreadDto：发起请求前先 clearReading（作废旧 seq + 清旧正文）');
    const openGuardPos = openSrc.indexOf('seq !== this.readSeq');
    ok(openGuardPos > openSrc.indexOf('await JmailRepository') &&
      openGuardPos < openSrc.indexOf('this.readMessages = loaded;'),
      'openThreadDto：await 返回后、写 readMessages 前校验 seq/thread/account');
    ok((openSrc.match(/seq !== this\.readSeq/g) || []).length >= 3,
      'openThreadDto：成功/失败/ensureBodies 后均校验晚到');
    const ensureGuardPos = ensureSrc.indexOf('seq !== this.readSeq');
    ok(ensureSrc.includes('const seq = this.readSeq;') &&
      ensureSrc.includes('const threadId = this.readThreadId;') &&
      ensureSrc.includes('const accountId = this.readAccountId;'),
      'ensureBodies：快照 readSeq/readThreadId/readAccountId');
    ok(ensureGuardPos > ensureSrc.indexOf('await JmailRepository.getMessageBody') &&
      ensureGuardPos < ensureSrc.indexOf('this.readMessages = fixed;'),
      'ensureBodies：写回 fixed 前校验 seq/thread/account');
    const retrySrc = methodSrc(indexSrc, 'private async retryBodies(): Promise<void>');
    ok(retrySrc !== null && retrySrc.includes('seq === this.readSeq'), 'retryBodies：仅当前 seq 才复位 readLoading');

    const makeCtx = (stub) => {
      const ctx = freshCtx({
        readSeq: 0, readThreadId: -1, readAccountId: -1, selectedIndex: -1,
        readMessages: [], readSubject: '', readCount: 0, readLoading: false,
        readBodyError: '', extraSheetVisible: false, imagesAllowed: false, threadLabelIds: [],
        rawThreads: [
          { threadId: 11, accountId: 7, subject: 'A', messageCount: 1 },
          { threadId: 22, accountId: 7, subject: 'B', messageCount: 1 },
        ],
        threadGroupOn: true,
        bp: 'md',
        allowedImageThreads: new Set(),
        navStack: { pushPathByName() {} },
        seenTimer: -1,
        clearSeenTimer() { this.seenTimer = -1; },
        resStr() { return 'res'; },
        currentThread() { return null; },
        markThreadSeen() {},
        ensureBodies: async () => {},
        ...stub,
      });
      ctx.clearReading = () => readerProto.clearReading.call(ctx);
      ctx.__proto__ = openProto;
      return ctx;
    };

    const tick = () => new Promise((r) => setTimeout(r, 0));
    const deferred = () => {
      let resolve;
      const promise = new Promise((r) => { resolve = r; });
      return { promise, resolve };
    };
    const globals = {
      $r: (x) => x,
      Notifier: { cancelNewMail: async () => {} },
      toast: () => {},
      hilog: { warn: () => {}, info: () => {} },
      HILOG_DOMAIN: 0,
      HILOG_TAG: 'T',
      SEEN_DELAY_MS: 1000,
      setTimeout: () => 1,
      clearTimeout: () => {},
      JmailRepository: {},
    };
    const makeFn = (methodName) => {
      const body = new Function(...Object.keys(globals),
        `return { ${toJsMethod(methodName === 'open' ? openSrc : ensureSrc)} };`)(...Object.values(globals));
      return body;
    };

    // 晚到 A 覆盖 B：先从 A 发起，再打开 B，最后 A 返回 → 丢弃 A
    const dA = deferred();
    const dB = deferred();
    globals.JmailRepository = {
      listThreadMessages: (id) => (id === 11 ? dA.promise : dB.promise),
      getMessage: async (id) => ({ id, subject: `m${id}`, fetchState: 'full' }),
      getMessageBody: async (id) => ({ id, subject: `m${id}`, fetchState: 'full' }),
    };
    const openJs = new Function(...Object.keys(globals),
      `return { ${toJsMethod(openSrc)} };`)(...Object.values(globals));
    const ctx = makeCtx({ ensureBodies: async () => {} });
    ctx.__proto__ = openJs;
    const pA = openJs.openThreadDto.call(ctx, ctx.rawThreads[0], 0);
    await tick();
    ok(ctx.selectedIndex === 0 && ctx.readThreadId === 11 && ctx.readSeq === 1,
      'openThreadDto A：先占位选中并记录 thread/seq');
    const pB = openJs.openThreadDto.call(ctx, ctx.rawThreads[1], 1);
    await tick();
    dB.resolve([{ id: 200, subject: 'B body' }]);
    await pB;
    await tick();
    ok(ctx.readMessages.length === 1 && ctx.readMessages[0].id === 200 && ctx.selectedIndex === 1,
      'openThreadDto B：先返回的结果写入 B');
    dA.resolve([{ id: 100, subject: 'A body' }]);
    await pA;
    await tick();
    ok(ctx.readMessages.length === 1 && ctx.readMessages[0].id === 200,
      '晚到丢弃：A 的 listThreadMessages 返回后不覆盖 B 正文');
    ok(ctx.selectedIndex === 1 && ctx.readThreadId === 22 && ctx.readAccountId === 7,
      '晚到丢弃：B 的 selectedIndex/thread/account 不被 A 改写');

    // 文件夹切换/清空后：在途 A 返回必须丢弃，阅读区保持空
    const dC = deferred();
    globals.JmailRepository.listThreadMessages = () => dC.promise;
    const ctx2 = makeCtx({ ensureBodies: async () => {} });
    const pC = openJs.openThreadDto.call(ctx2, ctx2.rawThreads[0], 0);
    await tick();
    ctx2.clearReading(); // 等价 loadThreads(true) 起始调用
    dC.resolve([{ id: 100, subject: 'A body' }]);
    await pC;
    await tick();
    ok(ctx2.readMessages.length === 0 && ctx2.selectedIndex === -1 && ctx2.readThreadId === -1,
      '切文件夹/清空后：在途 openThreadDto 晚到结果不写回');
    ok(ctx2.readSeq === 2, '切文件夹/清空后：readSeq 递增使旧请求作废');

    // ensureBodies 晚到：clearReading 之后才返回 → 不覆盖
    const dBody = deferred();
    globals.JmailRepository.getMessageBody = () => dBody.promise;
    const ensureJs = new Function(...Object.keys(globals),
      `return { ${toJsMethod(ensureSrc)} };`)(...Object.values(globals));
    const ctx3 = makeCtx({
      readSeq: 5, readThreadId: 22, readAccountId: 7,
      readMessages: [{ id: 300, fetchState: 'header_only', subject: 'old' }],
      clearReading() { readerProto.clearReading.call(this); },
    });
    const pEnsure = ensureJs.ensureBodies.call(ctx3);
    await tick();
    readerProto.clearReading.call(ctx3); // 期间切换/清空
    dBody.resolve({ id: 300, fetchState: 'full', subject: 'late body' });
    await pEnsure;
    await tick();
    ok(ctx3.readMessages.length === 0, 'ensureBodies 晚到：clearReading 后不写回旧正文');
    ok(ctx3.readBodyError === '', 'ensureBodies 晚到：不写旧错误/状态');

    // ensureBodies 正常路径仍能写回同一会话正文
    globals.JmailRepository.getMessageBody = async () => ({ id: 301, fetchState: 'full', subject: 'fresh' });
    const ctx4 = makeCtx({
      readSeq: 6, readThreadId: 22, readAccountId: 7,
      readMessages: [{ id: 301, fetchState: 'header_only', subject: 'old' }],
    });
    await ensureJs.ensureBodies.call(ctx4);
    ok(ctx4.readMessages.length === 1 && ctx4.readMessages[0].subject === 'fresh',
      'ensureBodies：同一会话正常补正文写回');
  }
}

// ─────────────────────────────────────────────────────────────
// 4. selectedIndex 渲染兜底（lg 三栏 + md 双栏）
// ─────────────────────────────────────────────────────────────
const msgFallback = (indexSrc.match(/messages: this\.selectedIndex >= 0 \? this\.readMessages : \[\],/g) || []).length;
const subjFallback = (indexSrc.match(/subject: this\.selectedIndex >= 0 \? this\.readSubject : '',/g) || []).length;
ok(msgFallback >= 2, 'lg/md MailThreadView：仅 selectedIndex>=0 才传 readMessages（2 处）', `got=${msgFallback}`);
ok(subjFallback >= 2, 'lg/md MailThreadView：仅 selectedIndex>=0 才传 readSubject（2 处）', `got=${subjFallback}`);
ok(!/MailThreadView\(\{\s*messages: this\.readMessages,\s*subject: this\.readSubject/.test(indexSrc),
  'lg/md 不再无条件渲染旧 readMessages/readSubject');

console.log(`\nREADER-STATE-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
