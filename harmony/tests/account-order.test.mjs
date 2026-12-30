/**
 * Harmony 账号列表长按拖拽排序 Node 静态/纯逻辑测试。
 *
 * 约束同 folder-drawer：Harmony 无 ArkTS 单测基建，采用
 *  1) AccountOrder.ets 纯函数从源文本抽取求值（parse/serialize/merge/remove/move/same）；
 *  2) AccountOrderPrefs.resolveOrder / Index.onAccountsReordered / DrawerContent.finishAccountDrag
 *     方法体抽取 + 假 this 求值（持久化调用、提交顺序、长按未拖动取消、点击抑制）；
 *  3) DrawerContent / Index 接线、无障碍、四语资源结构断言。
 *
 * 运行：node harmony/tests/account-order.test.mjs
 * 结果行：ACCOUNT-ORDER-TEST-RESULT=PASS|FAIL pass=N fail=N
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const ETS = join(ROOT, 'entry/src/main/ets');
const RES = join(ROOT, 'entry/src/main/resources');

let pass = 0;
let fail = 0;
function ok(cond, name, detail) {
  if (cond) { pass++; console.log(`PASS ${name}`); }
  else { fail++; console.log(`FAIL ${name}${detail ? ' ' + detail : ''}`); }
}

const orderSrc = readFileSync(join(ETS, 'commons/AccountOrder.ets'), 'utf8');
const prefsSrc = readFileSync(join(ETS, 'commons/AccountOrderPrefs.ets'), 'utf8');
const drawerSrc = readFileSync(join(ETS, 'components/DrawerContent.ets'), 'utf8');
const indexSrc = readFileSync(join(ETS, 'pages/Index.ets'), 'utf8');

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
    if (mode === 'line') {
      if (c === '\n') mode = 'code';
      i++;
      continue;
    }
    if (mode === 'block') {
      if (c === '*' && n === '/') { mode = 'code'; i += 2; } else i++;
      continue;
    }
    if (c === '\\') { i += 2; continue; }
    if ((mode === 'single' && c === "'") || (mode === 'double' && c === '"') || (mode === 'template' && c === '`')) {
      mode = 'code';
    }
    i++;
  }
  return -1;
}

function extractTopFunction(src, name) {
  const re = new RegExp(`(?:export\\s+)?function ${name}\\(`);
  const m = re.exec(src);
  if (!m) return null;
  const open = src.indexOf('{', m.index);
  const close = findMatchingBrace(src, open);
  if (open < 0 || close < 0) return null;
  return src.slice(m.index, close + 1);
}

function extractMethod(src, name) {
  const re = new RegExp(`(?:^|\\n)[ \\t]*(?:private\\s+)?(?:static\\s+)?(?:async\\s+)?${name}\\(([^\\n]*)\\)[^\\n]*\\{`, 'm');
  const m = re.exec(src);
  if (!m) return null;
  const open = src.indexOf('{', m.index + m[0].length - 1);
  if (open < 0) return null;
  const close = findMatchingBrace(src, open);
  if (close < 0) return null;
  return src.slice(m.index, close + 1);
}

function methodBody(methodSrc) {
  const open = methodSrc.indexOf('{');
  const close = methodSrc.lastIndexOf('}');
  return open >= 0 && close > open ? methodSrc.slice(open + 1, close) : null;
}

function stripTypes(s) {
  return s
    .replace(/\bexport\s+/g, '')
    .replace(/\s+as\s+number\[\]/g, '')
    .replace(/:\s*AccountDto\[\]/g, '')
    .replace(/:\s*AccountDto\b/g, '')
    .replace(/:\s*number\[\]/g, '')
    .replace(/:\s*Promise<[^>]*>/g, '')
    .replace(/:\s*(number|string|boolean|void)\b/g, '');
}

// ─────────────────────────────────────────────────────────────
// 1. AccountOrder.ets 纯逻辑
// ─────────────────────────────────────────────────────────────
const orderFnNames = ['parseAccountOrder', 'serializeAccountOrder', 'mergeAccountOrder',
  'removeAccountFromOrder', 'moveAccountOrder', 'sameAccountOrder'];
const orderFnsSrc = orderFnNames.map((n) => extractTopFunction(orderSrc, n));
ok(orderFnsSrc.every((f) => f !== null), 'AccountOrder：六个纯函数均可抽取');
const orderLib = orderFnsSrc.every((f) => f !== null)
  ? new Function(`${orderFnsSrc.map(stripTypes).join('\n')}; return { ${orderFnNames.join(', ')} };`)()
  : null;
if (orderLib !== null) {
  const { parseAccountOrder, serializeAccountOrder, mergeAccountOrder, removeAccountFromOrder,
    moveAccountOrder, sameAccountOrder } = orderLib;

  // parse / serialize
  ok(JSON.stringify(parseAccountOrder('[3,1,2]')) === '[3,1,2]', 'parse：合法 JSON 数组按原序读出');
  ok(JSON.stringify(parseAccountOrder('[2,2,1]')) === '[2,1]', 'parse：重复 id 去重（保留首次出现）');
  ok(parseAccountOrder('[1,-2,3.5,"4",null,5]').join(',') === '1,5', 'parse：非法/负数/小数/字符串项丢弃');
  ok(parseAccountOrder('not-json').length === 0 && parseAccountOrder('{"a":1}').length === 0 &&
    parseAccountOrder('').length === 0, 'parse：损坏/非数组/空串 → []');
  ok(serializeAccountOrder([3, 1, 2]) === '[3,1,2]' &&
    serializeAccountOrder([1, 1, -1, 2]) === '[1,2]', 'serialize：JSON 数组并过滤重复/非法 id');

  // merge：保存顺序优先 / 新账号追加末尾 / 删除清理
  ok(mergeAccountOrder([3, 1], [1, 2, 3]).join(',') === '3,1,2',
    'merge：已保存顺序优先，新账号 2 追加末尾');
  ok(mergeAccountOrder([3, 1, 9], [1, 2, 3]).join(',') === '3,1,2',
    'merge：已删除账号 9 的 id 被清理，其余顺序不变');
  ok(mergeAccountOrder([], [5, 6]).join(',') === '5,6', 'merge：无保存顺序 → 按核心返回顺序');
  ok(mergeAccountOrder([2, 1], [1, 2, 3, 4]).join(',') === '2,1,3,4',
    'merge：两个新账号按实际顺序追加末尾');
  ok(mergeAccountOrder([2, 2, 1], [1, 2]).join(',') === '2,1', 'merge：保存顺序重复 id 去重');
  ok(mergeAccountOrder([9], []).length === 0, 'merge：账号全部删除 → 空顺序');

  // remove
  ok(removeAccountFromOrder([3, 1, 2], 1).join(',') === '3,2', 'remove：删除指定账号 id');
  const rmBase = [3, 1, 2];
  removeAccountFromOrder(rmBase, 1);
  ok(rmBase.join(',') === '3,1,2', 'remove：不修改入参数组');

  // move
  ok(moveAccountOrder([1, 2, 3, 4], 0, 2).join(',') === '2,3,1,4', 'move：向下移动 0→2 正确重排');
  ok(moveAccountOrder([1, 2, 3, 4], 3, 0).join(',') === '4,1,2,3', 'move：向上移动 3→0 正确重排');
  ok(moveAccountOrder([1, 2, 3], 1, 1).join(',') === '1,2,3', 'move：相同索引为 no-op');
  ok(moveAccountOrder([1, 2, 3], -1, 2).join(',') === '1,2,3' &&
    moveAccountOrder([1, 2, 3], 0, 9).join(',') === '1,2,3', 'move：越界索引为 no-op');
  const mvBase = [1, 2, 3];
  moveAccountOrder(mvBase, 0, 2);
  ok(mvBase.join(',') === '1,2,3', 'move：不修改入参数组（返回新数组）');

  // same
  ok(sameAccountOrder([1, 2], [1, 2]) && !sameAccountOrder([1, 2], [2, 1]) &&
    !sameAccountOrder([1], [1, 2]), 'same：逐项比较长度与元素');
}

// ─────────────────────────────────────────────────────────────
// 2. AccountOrderPrefs：持久化读写与清理调用
// ─────────────────────────────────────────────────────────────
ok(prefsSrc.includes("const STORE: string = 'jmail_account_order';"), 'Prefs：独立 preferences 库 jmail_account_order');
ok(prefsSrc.includes("const KEY_ORDER: string = 'accountOrderV1';"), 'Prefs：键 accountOrderV1');
ok(prefsSrc.includes('preferences.getPreferences(context, STORE)') && prefsSrc.includes('await store.get(KEY_ORDER') &&
  prefsSrc.includes('await store.put(KEY_ORDER') && prefsSrc.includes('await store.flush();'),
  'Prefs：读取/写入/落盘调用齐全');
ok(prefsSrc.includes('parseAccountOrder(') && prefsSrc.includes('serializeAccountOrder('),
  'Prefs：读写经 AccountOrder 纯逻辑解析/序列化');
ok(prefsSrc.includes('fail-silent') && prefsSrc.includes('catch (e)') && prefsSrc.includes('return [];'),
  'Prefs：读失败 fail-silent 回空顺序');

const resolveMethod = extractMethod(prefsSrc, 'resolveOrder');
ok(resolveMethod !== null, 'Prefs.resolveOrder 可抽取');
if (resolveMethod !== null && orderLib !== null) {
  const body = stripTypes(methodBody(resolveMethod));
  const runResolve = new Function('AccountOrderPrefs', 'context', 'actualIds',
    'mergeAccountOrder', 'sameAccountOrder', `return (async () => {${body}})();`);
  const mkPrefs = (saved) => {
    const saves = [];
    const fake = {
      saves,
      async getOrder() { return saved.slice(); },
      async saveOrder(ctx, order) { saves.push(order.slice()); },
      async resolveOrder(ctx, actual) {
        return runResolve.call(fake, fake, ctx, actual, orderLib.mergeAccountOrder, orderLib.sameAccountOrder);
      }
    };
    return fake;
  };
  const p1 = mkPrefs([3, 1, 9]);
  const r1 = await p1.resolveOrder({}, [1, 2, 3]);
  ok(r1.join(',') === '3,1,2', 'Prefs.resolveOrder：按实际账号合并（保存顺序 + 新账号追加 + 删 id 剔除）');
  ok(p1.saves.length === 1 && p1.saves[0].join(',') === '3,1,2',
    'Prefs.resolveOrder：合并结果与已保存不同（含删除清理）→ 写回清理后的顺序');
  const p2 = mkPrefs([3, 1, 2]);
  const r2 = await p2.resolveOrder({}, [1, 2, 3]);
  ok(r2.join(',') === '3,1,2' && p2.saves.length === 0,
    'Prefs.resolveOrder：已保存顺序无变化 → 不重复写盘');
  const p3 = mkPrefs([]);
  const r3 = await p3.resolveOrder({}, [1, 2]);
  ok(r3.join(',') === '1,2' && p3.saves.length === 1 && p3.saves[0].join(',') === '1,2',
    'Prefs.resolveOrder：首次无保存记录 → 写入当前顺序');
}

// ─────────────────────────────────────────────────────────────
// 3. DrawerContent：长按拖拽、浮起/插入反馈、点击抑制、子树归属
// ─────────────────────────────────────────────────────────────
ok(drawerSrc.includes("import { moveAccountOrder } from '../commons/AccountOrder';"), 'Drawer：引入 moveAccountOrder 纯函数');
ok(/const ACCOUNT_LONG_PRESS_MS: number = 500;/.test(drawerSrc), 'Drawer：长按阈值 500ms');
ok(drawerSrc.includes("import { moveAccountOrder }") && drawerSrc.includes('ACCOUNT_DRAG_STEP_VP') &&
  drawerSrc.includes('ACCOUNT_CLICK_SUPPRESS_MS'), 'Drawer：目标位折算与点击抑制时长常量存在');
ok(drawerSrc.includes("import { AccountDto, AccountFolders, FolderDto } from '../commons/core/JmailDtos';"),
  'Drawer：保持 DTO 导入（兼容既有断言）');

const accountRowBuilder = drawerSrc.match(/@Builder\s+accountRow\([\s\S]*?\n  \}/);
ok(accountRowBuilder !== null, 'Drawer：accountRow @Builder 可抽取');
if (accountRowBuilder !== null) {
  const src = accountRowBuilder[0];
  ok(src.includes('.onTouch((event: TouchEvent): void => {') && src.includes('this.handleAccountTouch(accountId, event);'),
    'Drawer：账号行挂 onTouch 状态机（拖拽只从账号行发起）');
  ok(src.includes('.accessibilityText(this.accountA11yText(accountId, label))') &&
    src.includes('.accessibilityDescription(this.resText($r(\'app.string.drawer_account_drag_hint\')))'),
    'Drawer：账号行有无障碍文本与拖拽提示');
  const clickGuardPos = src.indexOf('if (this.consumeAccountClickSuppression())');
  const togglePos = src.indexOf('this.toggleAccountFolders(accountId);');
  ok(clickGuardPos >= 0 && togglePos > clickGuardPos,
    'Drawer：onClick 先检查拖拽点击抑制，命中即 return（不误切换展开/选账号）');
  ok(src.includes('this.onSelectAccountKeepOpen(accountId);') && !src.includes('this.onNavigate('),
    'Drawer：普通点击仍走 onSelectAccountKeepOpen（不关闭抽屉）');
  ok((src.match(/\.onClick\(/g) || []).length === 1, 'Drawer：accountRow 仍仅 1 个 onClick');
  ok(src.includes('this.isAccountFoldersExpanded(accountId)') && src.includes('ForEach(this.accountFolders(accountId)'),
    'Drawer：已展开文件夹列表仍在账号行同一分组 Column 内（随账号整体移动）');
  ok(src.includes('`folder:${accountId}:${f.id}`'), 'Drawer：文件夹 dest 携带所属 accountId（不会串到别账户）');
  ok(src.includes('.translate({ y: this.isAccountDragging(accountId) ? this.dragOffsetY : 0 })') &&
    src.includes('.scale({') && src.includes('.shadow({') && src.includes('this.accountDropEdge(accountId) === 1') &&
    src.includes('this.accountDropEdge(accountId) === 2'),
    'Drawer：拖拽浮起（平移/放大/投影）+ 插入位置指示线（上/下沿）');
}

// 文件夹行不可拖拽：drawerRow 不含 onTouch/拖拽状态
const drawerRowBuilder = drawerSrc.match(/@Builder\s+drawerRow\([\s\S]*?\n  \}/);
ok(drawerRowBuilder !== null, 'Drawer：drawerRow @Builder 可抽取');
if (drawerRowBuilder !== null) {
  const src = drawerRowBuilder[0];
  ok(!src.includes('onTouch') && !src.includes('dragAccountId') && !src.includes('handleAccountTouch') &&
    !src.includes('onReorderAccounts'),
    'Drawer：文件夹/普通行不可发起拖拽（drawerRow 无触摸拖拽接线）');
  ok(src.includes('.onClick(() => this.onNavigate(dest))'), 'Drawer：文件夹行点击仍关闭抽屉（onNavigate）');
}

// 展开态按 accountId 独立存储，不因重排丢失
ok(drawerSrc.includes('@Local expandedFolderAccounts: number[] = [];') &&
  drawerSrc.includes('return this.expandedFolderAccounts.indexOf(accountId) >= 0;'),
  'Drawer：账号展开态仍按 accountId 数组保存');
ok(!(extractMethod(drawerSrc, 'finishAccountDrag') || '').includes('expandedFolderAccounts'),
  'Drawer：拖拽提交不触碰 expandedFolderAccounts（展开态随 accountId 保留）');
ok(drawerSrc.includes('.enableScrollInteraction(this.dragAccountId < 0)'), 'Drawer：拖拽期间关闭滚动以免手势被吞');

// 行为级：finishAccountDrag 提交顺序 / 长按未拖动取消
const finishDrag = extractMethod(drawerSrc, 'finishAccountDrag');
ok(finishDrag !== null, 'Drawer.finishAccountDrag 可抽取');
if (finishDrag !== null && orderLib !== null) {
  const body = stripTypes(methodBody(finishDrag));
  const runFinish = new Function('moveAccountOrder', body);
  const mkCtx = (from, to) => ({
    accounts: [{ id: 1 }, { id: 2 }, { id: 3 }],
    dragAccountId: 1 + from,
    dragFromIndex: from,
    dragToIndex: to,
    dragOffsetY: 0,
    expandedFolderAccounts: [2],
    moved: [],
    released: 0,
    resetAccountDragState() { this.dragAccountId = -1; this.dragFromIndex = -1; this.dragToIndex = -1; this.dragOffsetY = 0; },
    releaseAccountClickSuppression() { this.released++; },
    onReorderAccounts(ids, movedId) { this.moved.push({ ids, movedId }); }
  });
  const c1 = mkCtx(0, 2);
  runFinish.call(c1, orderLib.moveAccountOrder);
  ok(c1.moved.length === 1 && c1.moved[0].ids.join(',') === '2,3,1' && c1.moved[0].movedId === 1,
    '交互：松手位置变化 → 提交新顺序 [2,3,1] 与被移动账号 id=1');
  ok(c1.expandedFolderAccounts.join(',') === '2', '交互：提交后账号展开态（按 accountId）不变');
  ok(c1.released === 1, '交互：松手后进入点击抑制窗口（releaseAccountClickSuppression 被调用）');
  const c2 = mkCtx(1, 1);
  runFinish.call(c2, orderLib.moveAccountOrder);
  ok(c2.moved.length === 0, '交互：长按但未拖动（from === to）→ 取消、不提交、不改顺序');
  ok(c2.released === 1 && c2.dragAccountId === -1, '交互：长按未拖动结束后清理拖拽态并抑制本次松手点击');
}

// 行为级：点击抑制消费一次
const consumeSuppress = extractMethod(drawerSrc, 'consumeAccountClickSuppression');
ok(consumeSuppress !== null, 'Drawer.consumeAccountClickSuppression 可抽取');
if (consumeSuppress !== null) {
  const body = stripTypes(methodBody(consumeSuppress));
  const runConsume = new Function(body);
  let cleared = 0;
  const ctx = { suppressAccountClick: true, clearAccountClickTimer() { cleared++; } };
  ok(runConsume.call(ctx) === true && ctx.suppressAccountClick === false && cleared === 1,
    '交互：拖拽后首次 onClick 被抑制并立即解除抑制');
  ok(runConsume.call(ctx) === false, '交互：后续正常点击不再被抑制');
}

// 行为级：账号归属的 folder 分组不随账号移动串组
const accountFolders = extractMethod(drawerSrc, 'accountFolders');
ok(accountFolders !== null, 'Drawer.accountFolders 可抽取');
if (accountFolders !== null && orderLib !== null) {
  const body = stripTypes(methodBody(accountFolders));
  const lookup = new Function('accountId', body);
  const ctx = {
    foldersByAccount: [
      { accountId: 1, folders: [{ id: 11 }, { id: 12 }], error: '' },
      { accountId: 2, folders: [{ id: 21 }], error: '' },
      { accountId: 3, folders: [{ id: 31 }], error: '' }
    ]
  };
  const reordered = orderLib.moveAccountOrder([1, 2, 3], 2, 0); // [3,1,2]
  const groups = reordered.map((id) => ({ accountId: id, folders: lookup.call(ctx, id).map((f) => f.id) }));
  ok(groups[0].accountId === 3 && groups[0].folders.join(',') === '31' &&
    groups[1].accountId === 1 && groups[1].folders.join(',') === '11,12' &&
    groups[2].accountId === 2 && groups[2].folders.join(',') === '21',
    '子树归属：重排后每个账号仍只取到自己的 folders（不串到别的账号下）');
  ok(ctx.foldersByAccount.length === 3 && ctx.foldersByAccount[0].accountId === 1,
    '子树归属：foldersByAccount 本身不重排（按 accountId 查找）');
}

// ─────────────────────────────────────────────────────────────
// 4. Index：加载合并、重排提交、持久化、两处 Drawer 接线
// ─────────────────────────────────────────────────────────────
ok(indexSrc.includes("import { AccountOrderPrefs } from '../commons/AccountOrderPrefs';") &&
  indexSrc.includes("import { mergeAccountOrder, sameAccountOrder } from '../commons/AccountOrder';"),
  'Index：引入 AccountOrderPrefs 与顺序纯函数');

const orderAccountsFn = extractTopFunction(indexSrc, 'orderAccounts');
ok(orderAccountsFn !== null, 'Index.orderAccounts 纯函数可抽取');
if (orderAccountsFn !== null) {
  const fn = new Function(`${stripTypes(orderAccountsFn)}; return orderAccounts;`)();
  const accounts = [{ id: 1, name: 'a' }, { id: 2, name: 'b' }, { id: 3, name: 'c' }];
  const ordered = fn(accounts, [3, 1, 2]);
  ok(ordered.map((a) => a.id).join(',') === '3,1,2', 'Index.orderAccounts：按顺序重排账号对象');
  ok(fn(accounts, [2]).map((a) => a.id).join(',') === '2,1,3', 'Index.orderAccounts：缺失账号按原序补末尾（双保险）');
  ok(ordered !== accounts && accounts[0].id === 1, 'Index.orderAccounts：返回新数组不改入参');
}

const loadAccounts = extractMethod(indexSrc, 'loadAccounts');
ok(loadAccounts !== null, 'Index.loadAccounts 可抽取');
if (loadAccounts !== null) {
  ok(loadAccounts.includes('const rawAccounts = await JmailRepository.listAccounts();'),
    'Index.loadAccounts：先取核心返回的原始账号列表');
  ok(loadAccounts.includes('AccountOrderPrefs.resolveOrder(orderCtx, actualIds)'),
    'Index.loadAccounts：加载后按已保存顺序合并（resolveOrder）');
  ok(loadAccounts.includes('this.accounts = orderAccounts(rawAccounts, accountOrder);'),
    'Index.loadAccounts：按合并结果重排 accounts');
  ok(loadAccounts.includes('!this.accounts.some((a: AccountDto): boolean => a.id === this.currentAccountId)') &&
    loadAccounts.includes('this.currentAccountId = -1;') && loadAccounts.includes('this.activeDest = \'aggregate\';'),
    'Index.loadAccounts：保留当前账户/文件夹失效清理逻辑');
  ok(loadAccounts.includes('this.pruneFoldersByAccount();') && loadAccounts.includes('await this.loadFoldersOf(folderOwner);') &&
    loadAccounts.includes('await this.loadAllAccountFolders(folderOwner);'),
    'Index.loadAccounts：保留 foldersByAccount 清理与按账户 folders 加载');
}

const reordered = extractMethod(indexSrc, 'onAccountsReordered');
ok(reordered !== null, 'Index.onAccountsReordered 可抽取');
if (reordered !== null && orderLib !== null && orderAccountsFn !== null) {
  const orderAccounts = new Function(`${stripTypes(orderAccountsFn)}; return orderAccounts;`)();
  const body = stripTypes(methodBody(reordered));
  const runReorder = new Function('orderedIds', 'movedAccountId', 'mergeAccountOrder', 'sameAccountOrder',
    'orderAccounts', 'toast', '$r', body);
  const mkCtx = () => ({
    accounts: [{ id: 1 }, { id: 2 }, { id: 3 }],
    currentAccountId: 2,
    currentFolderId: 7,
    currentDest: 'folder:2:7',
    expandedFolderAccounts: [1],
    persisted: [],
    toasts: [],
    persistAccountOrder(order) { this.persisted.push(order.slice()); },
    resStr(res, arg) { return '已移动至第 ' + arg + ' 位'; }
  });
  const c = mkCtx();
  const fakeToast = function (msg) { c.toasts.push(msg); };
  const fakeR = function () { return {}; };
  runReorder.call(c, [2, 3, 1], 1, orderLib.mergeAccountOrder, orderLib.sameAccountOrder,
    orderAccounts, fakeToast, fakeR);
  ok(c.accounts.map((a) => a.id).join(',') === '2,3,1', 'Index.onAccountsReordered：accounts 重排为 [2,3,1]');
  ok(c.persisted.length === 1 && c.persisted[0].join(',') === '2,3,1',
    'Index.onAccountsReordered：提交后写偏好（persistAccountOrder 收到新顺序）');
  ok(c.toasts.length === 1 && c.toasts[0].includes('已移动至第 3 位'), 'Index.onAccountsReordered：给出“已移动至第 N 位”提示');
  ok(c.currentAccountId === 2 && c.currentFolderId === 7 && c.currentDest === 'folder:2:7',
    'Index.onAccountsReordered：当前选中账号/文件夹保持不变');
  ok(c.expandedFolderAccounts.join(',') === '1', 'Index.onAccountsReordered：各账号展开态不受影响');
  const c2 = mkCtx();
  runReorder.call(c2, [1, 2, 3], 1, orderLib.mergeAccountOrder, orderLib.sameAccountOrder,
    orderAccounts, fakeToast, fakeR);
  ok(c2.accounts.map((a) => a.id).join(',') === '1,2,3' && c2.persisted.length === 0 && c2.toasts.length === 0,
    'Index.onAccountsReordered：顺序未变（无效提交）→ 不写盘、不提示');
}

const persist = extractMethod(indexSrc, 'persistAccountOrder');
ok(persist !== null && persist.includes('AccountOrderPrefs.saveOrder(ctx, order);'),
  'Index.persistAccountOrder：调用 AccountOrderPrefs.saveOrder 持久化顺序');
ok(reordered !== null && !reordered.includes('loadAccounts(') && !reordered.includes('loadFoldersOf(') &&
  !reordered.includes('this.currentAccountId =') && !reordered.includes('this.currentFolderId ='),
  'Index.onAccountsReordered：仅重排+持久化，不重载 folders、不改当前选中');

ok((indexSrc.match(/onReorderAccounts: \(orderedIds: number\[\], movedAccountId: number\): void => \{\s*this\.onAccountsReordered\(orderedIds, movedAccountId\);\s*\}/g) || []).length === 2,
  'Index：两处 DrawerContent（sm/md 抽屉 + lg 常驻左树）均接入 onReorderAccounts');
ok((indexSrc.match(/onSelectAccountKeepOpen: \(accountId: number\): void => \{\s*this\.selectAccountKeepDrawerOpen\(accountId\);\s*\}/g) || []).length === 2,
  'Index：两处 DrawerContent 的 onSelectAccountKeepOpen 接线保持不变');
ok(indexSrc.includes('toast(this.resStr($r(\'app.string.drawer_account_moved_fmt\'), `${pos + 1}`));'),
  'Index：复用 moved_fmt 资源做位置提示');

// ─────────────────────────────────────────────────────────────
// 5. 四语言资源
// ─────────────────────────────────────────────────────────────
const locales = ['base', 'zh_TW', 'en_US', 'ko_KR'];
const localeStrings = {};
for (const loc of locales) {
  const json = JSON.parse(readFileSync(join(RES, loc, 'element/string.json'), 'utf8'));
  localeStrings[loc] = json.string;
}
for (const loc of locales) {
  const names = localeStrings[loc].map((s) => s.name);
  ok(names.filter((n) => n === 'drawer_account_drag_hint').length === 1 &&
    names.filter((n) => n === 'drawer_account_drag_active').length === 1 &&
    names.filter((n) => n === 'drawer_account_moved_fmt').length === 1,
    `${loc}：新增 3 个拖拽资源键且不重复`);
  const map = Object.fromEntries(localeStrings[loc].map((s) => [s.name, s.value]));
  ok(typeof map.drawer_account_drag_hint === 'string' && map.drawer_account_drag_hint.length > 0 &&
    typeof map.drawer_account_drag_active === 'string' && map.drawer_account_drag_active.length > 0 &&
    typeof map.drawer_account_moved_fmt === 'string' && map.drawer_account_moved_fmt.includes('%1$s'),
    `${loc}：拖拽提示/状态非空，位置提示含 %1$s 占位符`);
}
ok(new Set(locales.map((l) => localeStrings[l].map((s) => s.name).join('|'))).size === 1,
  '四语言：string.json 键集合完全一致（新增键四语齐备）');

console.log(`\nACCOUNT-ORDER-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
