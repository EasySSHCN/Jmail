/**
 * Harmony 文件夹状态缺陷修复（0.8.24 候选）Node 侧源抽取/纯逻辑测试。
 *
 * 工程现状同 applock-hotfix / ota-m3：harmony 无 ArkTS 单测基建，所以
 *  1) 纯函数（isFolderTargetCurrent / isFolderLoadCurrent / folderErrorSummary）
 *     直接从 Index.ets 源文本抽取求值；
 *  2) MailActions 的 folderCache / foldersOf / invalidateFolders / resolveSpecialFolder
 *     从源文本抽取，注入 JmailRepository 桩求值（被测是仓库同一份源文本，不写逻辑镜像）；
 *  3) Index / AccountWizardPane / SettingsSubPanes 的状态接线做静态结构断言。
 *
 * 运行：node Jmail/harmony/tests/folder-state.test.mjs
 * 结果行：FOLDER-STATE-TEST-RESULT=PASS|FAIL pass=N fail=N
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
const wizardSrc = readFileSync(join(ETS, 'components/AccountWizardPane.ets'), 'utf8');
const actionsSrc = readFileSync(join(ETS, 'commons/MailActions.ets'), 'utf8');
const settingsSrc = readFileSync(join(ETS, 'components/SettingsSubPanes.ets'), 'utf8');

/** 抽取 Index.ets 顶层 function（含块体，按行首 } 结束）。 */
function extractTopFunction(src, name) {
  const m = src.match(new RegExp(`function ${name}\\([\\s\\S]*?\\n\\}`));
  return m ? m[0] : null;
}

// ─────────────────────────────────────────────────────────────
// 1. 纯函数：文件夹加载目标校验 / 请求序号校验 / 错误摘要
// ─────────────────────────────────────────────────────────────
const pureNames = ['isFolderTargetCurrent', 'isFolderLoadCurrent', 'folderErrorSummary'];
const pureSrc = [];
for (const name of pureNames) {
  const fn = extractTopFunction(indexSrc, name);
  ok(fn !== null, `Index.${name} 可抽取`);
  if (fn !== null) {
    pureSrc.push(fn.replace(/:\s*(number|string|boolean)\b/g, ''));
  }
}
const folderLogic = new Function(`${pureSrc.join('\n')}
  return { isFolderTargetCurrent, isFolderLoadCurrent, folderErrorSummary };`)();

const targetCurrent = folderLogic.isFolderTargetCurrent;
ok(targetCurrent(2, 2, 1) === true, '目标校验：单账户当前账户匹配 → 接受');
ok(targetCurrent(1, 2, 1) === false, '目标校验：A 的结果在选中 B 后 → 丢弃');
ok(targetCurrent(1, -1, 1) === true, '目标校验：聚合态（-1）首账户预取 → 接受');
ok(targetCurrent(2, -1, 1) === false, '目标校验：聚合态非首账户旧请求 → 丢弃');
ok(targetCurrent(1, -1, -1) === false, '目标校验：无账户拒绝');

const loadCurrent = folderLogic.isFolderLoadCurrent;
ok(loadCurrent(3, 3, 2, 2, 1) === true, '序号校验：最新序号 + 当前账户 → 接受');
ok(loadCurrent(2, 3, 2, 2, 1) === false, '序号校验：旧序号晚到 → 丢弃');
ok(loadCurrent(3, 3, 1, 2, 1) === false, '序号校验：序号相同但账号已切换 → 丢弃');
ok(loadCurrent(3, 3, 1, -1, 1) === true, '序号校验：聚合态首账户预取 → 接受');

const summary = folderLogic.folderErrorSummary;
const longErr = 'x'.repeat(300);
ok(summary('a\n b\r\n c') === 'a b c', '错误摘要：折叠换行/空白为单行');
ok(summary(longErr).length === 160, '错误摘要：截断到 160 字符');
ok(summary('  listFolders failed  ') === 'listFolders failed', '错误摘要：trim');

// ─────────────────────────────────────────────────────────────
// 2. Index.ets：loadFoldersOf 序号/账号校验 + 错误与 loadThreads 分离
// ─────────────────────────────────────────────────────────────
const lf = indexSrc.match(/private async loadFoldersOf\([\s\S]*?\n  \}/);
ok(lf !== null, 'Index.loadFoldersOf 存在');
if (lf !== null) {
  const src = lf[0];
  ok(src.includes('const seq = this.folderLoadSeq + 1;') && src.includes('this.folderLoadSeq = seq;'),
    'loadFoldersOf：发起请求即递增 folderLoadSeq');
  ok(/await JmailRepository\.listFolders\(accountId\);[\s\S]{0,200}if \(!this\.folderRequestCurrent\(seq, accountId\)\)/.test(src),
    'loadFoldersOf：listFolders 返回后先做 seq+账号校验');
  ok((src.match(/if \(!this\.folderRequestCurrent\(seq, accountId\)\)/g) || []).length >= 2,
    'loadFoldersOf：成功与失败路径都丢弃过期返回');
  const guardPos = src.indexOf('this.folderRequestCurrent(seq, accountId)');
  ok(guardPos > 0 && guardPos < src.indexOf('this.folders = rows;'),
    'loadFoldersOf：校验不通过不会覆盖 folders');
  ok(src.includes("hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'loadFoldersOf failed account=%{public}d: %{public}s',")
    && src.includes('accountId, msg'), 'loadFoldersOf：hilog.warn 仅记 accountId + 错误摘要');
  ok(!/hilog\.warn\([^;]*(this\.syncText|secret|password|body)/.test(src),
    'loadFoldersOf：hilog.warn 不含凭据/正文');
  ok(src.includes('this.foldersError = msg;'), 'loadFoldersOf：失败写入独立 foldersError');
  ok(src.includes('this.folders = [];'), 'loadFoldersOf：失败清空 folders');
}
ok(indexSrc.includes('@Local foldersError: string = \'\';'),
  'Index：foldersError 为独立状态（与 syncState/syncText 分开）');
ok(indexSrc.includes('private folderLoadSeq: number = 0;') && indexSrc.includes('private foldersOwnerId: number = -1;'),
  'Index：folderLoadSeq / foldersOwnerId 字段存在');
const lfErrHelper = indexSrc.match(/private folderErrorMessage\([\s\S]*?\n  \}/);
ok(lfErrHelper !== null && lfErrHelper[0].includes('folderErrorSummary(raw)'),
  'folderErrorMessage 走纯函数摘要（单行截断）');

const loadThreadsStart = indexSrc.indexOf('private async loadThreads(reset: boolean)');
const loadThreadsEnd = indexSrc.indexOf('/** 下拉刷新（Refresh 组件回调）。 */');
const loadThreadsSrc = loadThreadsStart >= 0 && loadThreadsEnd > loadThreadsStart
  ? indexSrc.slice(loadThreadsStart, loadThreadsEnd) : '';
ok(loadThreadsSrc !== '', 'Index.loadThreads 可抽取');
ok(loadThreadsSrc.includes("if (this.foldersError !== '')") &&
  loadThreadsSrc.includes('this.syncText = this.foldersError;'),
  'loadThreads 成功分支：foldersError 非空时保留错误为 failed/syncText');
ok(!/this\.foldersError\s*=\s*''/.test(loadThreadsSrc),
  'loadThreads 不会清空 foldersError（成功加载线程不清文件夹错误）');

// ─────────────────────────────────────────────────────────────
// 3. 新增账户：向导返回 accountId → 选中新账户并加载 folders
// ─────────────────────────────────────────────────────────────
ok(wizardSrc.includes('@Param onFinished: (accountId: number) => void') &&
  wizardSrc.includes('this.onFinished(accountId);'),
  'AccountWizardPane：onFinished 携带 accountId 调用');
ok(indexSrc.includes('onFinished: (accountId: number): void =>') &&
  indexSrc.includes('this.onAccountAdded(accountId);'),
  'Index wizard.onFinished：接收 accountId 调 onAccountAdded');
const added = indexSrc.match(/private async onAccountAdded\([\s\S]*?\n  \}/);
ok(added !== null, 'Index.onAccountAdded 存在');
if (added !== null) {
  const src = added[0];
  ok(src.includes('invalidateFolders(accountId)'), 'onAccountAdded：新账户 folder 缓存失效');
  ok(src.includes('await this.loadAccounts();'), 'onAccountAdded：刷新账户列表');
  ok(src.includes('this.activeDest = `account:${accountId}`;') &&
    src.includes('this.listTitle = this.accountLabel(accountId);'),
    'onAccountAdded：activeDest/listTitle 指向新账户');
  ok(src.includes('await this.selectAccount(accountId);'), 'onAccountAdded：选中新账户（selectAccount）');
}
const selectAccount = indexSrc.match(/private async selectAccount\([\s\S]*?\n  \}/);
ok(selectAccount !== null && selectAccount[0].includes('await this.loadFoldersOf(accountId);'),
  'selectAccount：选中后加载目标账户 folders');
const loadAccounts = indexSrc.match(/private async loadAccounts\([\s\S]*?\n  \}/);
ok(loadAccounts !== null, 'Index.loadAccounts 存在');
if (loadAccounts !== null) {
  const src = loadAccounts[0];
  ok(src.includes('!this.accounts.some((a: AccountDto): boolean => a.id === this.currentAccountId)') &&
    src.includes('this.currentAccountId = -1;'),
    'loadAccounts：当前账户不在列表（失效）→ 回聚合态');
  ok(src.includes('this.folderLoadSeq = this.folderLoadSeq + 1;') &&
    src.includes('this.foldersOwnerId = -1;'), 'loadAccounts：账户失效时作废旧文件夹请求并清 owner');
  ok(src.includes('this.foldersOwnerId !== -1 && this.foldersOwnerId !== folderOwner') &&
    src.includes('this.folders = [];'),
    'loadAccounts：owner 变更先清旧 folders，首账户旧列表不混入其他账户');
}

// ─────────────────────────────────────────────────────────────
// 4. runSync：同步前 stopIdle；完成后按偏好恢复 IDLE；写缓存失效
// ─────────────────────────────────────────────────────────────
const runSyncMatch = indexSrc.match(/private async runSync\([\s\S]*?\n  \}/);
ok(runSyncMatch !== null, 'Index.runSync 存在');
if (runSyncMatch !== null) {
  const src = runSyncMatch[0];
  const stopPos = src.indexOf('await JmailRepository.stopIdle(a.id);');
  const syncPos = src.indexOf('await JmailRepository.syncAccount(a.id');
  ok(stopPos >= 0 && syncPos > stopPos, 'runSync：syncAccount 前先 stopIdle（避免 full_sync + IDLE 互斥）');
  const loopStart = src.indexOf('for (const a of targets)');
  ok(loopStart >= 0 && stopPos > loopStart, 'runSync：stopIdle 位于目标账户循环内（逐目标账户）');
  const finallyPos = src.indexOf('} finally {');
  const finallySrc = finallyPos >= 0 ? src.slice(finallyPos) : '';
  ok(finallySrc.includes('if (realtimeOn)') && finallySrc.includes('await JmailRepository.startIdle(a.id'),
    'runSync：finally 按 realtime 偏好恢复 IDLE');
  ok(!finallySrc.includes('JmailRepository.stopIdle(') && !finallySrc.includes('BackgroundSync.stopLongTask('),
    'runSync：finally 不再停掉刚恢复的 IDLE/长时任务');
  ok(src.includes('const realtimeOn = this.notifySettings.realtimeEnabled;'),
    'runSync：按 notifySettings.realtimeEnabled 原偏好恢复');
  ok((src.match(/invalidateFolders\(a\.id\)/g) || []).length >= 2,
    'runSync：同步成功与 finally 均使目标账户 folder 缓存失效');

  // 行为级抽取：以文本顺序模拟“先 stopIdle → syncAccount → 恢复 startIdle”
  const ops = [...src.matchAll(/JmailRepository\.(stopIdle|syncAccount|startIdle)\(a\.id/g)]
    .map((m) => m[1]);
  const firstSync = ops.indexOf('syncAccount');
  ok(firstSync >= 0 && ops.slice(0, firstSync).includes('stopIdle'),
    'runSync 调用序：stopIdle 早于 syncAccount');
  ok(ops.lastIndexOf('startIdle') > firstSync,
    'runSync 调用序：startIdle 恢复晚于 syncAccount');
}
ok(settingsSrc.includes('await JmailRepository.deleteAccount(a.id);') &&
  /await JmailRepository\.deleteAccount\(a\.id\);[\s\S]{0,120}invalidateFolders\(a\.id\);/.test(settingsSrc),
  'SettingsSubPanes.removeAccount：删除账户成功后 invalidateFolders');
ok(/import \{[^}]*invalidateFolders[^}]*\} from '\.\.\/commons\/MailActions'/.test(settingsSrc) &&
  /import \{[^}]*invalidateFolders[^}]*\} from '\.\.\/commons\/MailActions'/.test(indexSrc),
  'Index/SettingsSubPanes 已 import invalidateFolders');

// ─────────────────────────────────────────────────────────────
// 5. MailActions.folderCache 行为（源文本抽取 + JmailRepository 桩）
// ─────────────────────────────────────────────────────────────
const cacheStart = actionsSrc.indexOf('const folderCache');
const cacheEnd = actionsSrc.indexOf('/** 会话内全部消息');
const bridge = { calls: 0, rows: [] };
let mailActions = null;
if (cacheStart >= 0 && cacheEnd > cacheStart) {
  const block = actionsSrc.slice(cacheStart, cacheEnd)
    .replace(/export\s+/g, '')
    .replace(/new Map<[^>]+>\(\)/g, 'new Map()')
    .replace(/:\s*Map<[^>]+>/g, '')
    .replace(/:\s*Promise<[^>]+>/g, '')
    .replace(/:\s*FolderDto\[\]/g, '')
    .replace(/:\s*FolderDto \| null/g, '')
    .replace(/:\s*string\[\]/g, '')
    .replace(/:\s*(string|number|boolean|void)\b/g, '');
  const stub = {
    listFolders: async () => {
      bridge.calls++;
      return bridge.rows.map((r) => ({ ...r }));
    }
  };
  mailActions = new Function('JmailRepository', `${block}
    return { foldersOf, invalidateFolders, findSpecial, resolveSpecialFolder };`)(stub);
} else {
  ok(false, 'MailActions folderCache 段可抽取');
}

if (mailActions !== null) {
  bridge.rows = [{ id: 1, specialUse: 'sent' }, { id: 2, specialUse: null }];
  const first = await mailActions.foldersOf(7);
  ok(first.length === 2 && bridge.calls === 1, 'folderCache：首次 foldersOf 调 listFolders 一次');
  const second = await mailActions.foldersOf(7);
  ok(second.length === 2 && bridge.calls === 1, 'folderCache：第二次 foldersOf 命中缓存（不再调用）');
  mailActions.invalidateFolders(7);
  await mailActions.foldersOf(7);
  ok(bridge.calls === 2, 'folderCache：invalidateFolders 后重新拉取');
  mailActions.invalidateFolders(999); // 不存在 key 不抛
  ok(true, 'folderCache：invalidateFolders 对不存在账户安全');

  // 未命中时强制重查一次（缓存为旧空数组 → 重新拉取到 sent）
  bridge.calls = 0;
  mailActions.invalidateFolders(8);
  bridge.rows = [];
  await mailActions.foldersOf(8); // 缓存空数组
  ok(bridge.calls === 1, 'folderCache：账户 8 缓存空数组（calls=1）');
  bridge.rows = [{ id: 9, specialUse: 'sent' }];
  const hit = await mailActions.resolveSpecialFolder(8, 'sent');
  ok(hit !== null && hit.id === 9 && bridge.calls === 2,
    'resolveSpecialFolder：未命中强制重查一次并命中新文件夹');
  const miss = await mailActions.resolveSpecialFolder(8, 'trash');
  ok(miss === null && bridge.calls === 3,
    'resolveSpecialFolder：仍未命中只重查一次（无循环，calls+1）');
  const force = await mailActions.foldersOf(8, true);
  ok(force.length === 1 && bridge.calls === 4, 'foldersOf(force=true) 强制重查并更新缓存');
  const cached = await mailActions.foldersOf(8);
  ok(cached.length === 1 && bridge.calls === 4, '强制重查后走新缓存');
  ok(mailActions.findSpecial([{ id: 1, specialUse: 'Sent' }, { id: 2, specialUse: null }], 'sent').id === 1,
    'findSpecial：specialUse 大小写不敏感');
}

console.log(`\nFOLDER-STATE-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
