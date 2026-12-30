/**
 * Harmony 抽屉按账户文件夹列表（0.8.24 候选）Node 静态/纯逻辑测试。
 *
 * 约束与 folder-state 同：harmony 无 ArkTS 单测基建，采用
 *  1) 纯函数从源文本抽取求值（toggledCollapsedAccounts / parseFolderDest）；
 *  2) 方法体抽取 + 假 this 求值（setFoldersOfAccount 只替换匹配账户、pruneFoldersByAccount 剔除已删账户）；
 *  3) DrawerContent / Index / SettingsSubPanes 的接线与结构断言。
 *
 * 运行：node harmony/tests/folder-drawer.test.mjs
 * 结果行：FOLDER-DRAWER-TEST-RESULT=PASS|FAIL pass=N fail=N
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
const drawerSrc = readFileSync(join(ETS, 'components/DrawerContent.ets'), 'utf8');
const dtosSrc = readFileSync(join(ETS, 'commons/core/JmailDtos.ets'), 'utf8');
const settingsSrc = readFileSync(join(ETS, 'components/SettingsSubPanes.ets'), 'utf8');

function extractTopFunction(src, name) {
  const m = src.match(new RegExp(`function ${name}\\([\\s\\S]*?\\n\\}`));
  return m ? m[0] : null;
}

/** 找到与 openIdx 处 '{' 匹配的 '}'（跳过字符串/模板/注释，避免模板字面量里的 ${} 干扰）。 */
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
    // 字符串/模板：处理转义与结束引号；模板内 ${} 成对且忽略不影响外层花括号深度
    if (c === '\\') { i += 2; continue; }
    if ((mode === 'single' && c === "'") || (mode === 'double' && c === '"') || (mode === 'template' && c === '`')) {
      mode = 'code';
    }
    i++;
  }
  return -1;
}

function extractMethod(src, name) {
  // 仅匹配方法定义行（行首 + 可选 private/async），避免命中调用点
  const re = new RegExp(`(?:^|\\n)[ \\t]*(?:private\\s+)?(?:async\\s+)?${name}\\(([^\\n]*)\\)[^\\n]*\\{`, 'm');
  const m = re.exec(src);
  if (!m) return null;
  const open = src.indexOf('{', m.index + m[0].length - 1);
  if (open < 0) return null;
  const close = findMatchingBrace(src, open);
  if (close < 0) return null;
  return src.slice(m.index, close + 1);
}

function stripTypes(s) {
  return s
    .replace(/:\s*number\[\]/g, '')
    .replace(/:\s*AccountFolders\[\]/g, '')
    .replace(/:\s*FolderDto\[\]/g, '')
    .replace(/:\s*Promise<[^>]*>/g, '')
    .replace(/:\s*(number|string|boolean|void)\b/g, '');
}

function methodBody(methodSrc, signaturePattern) {
  const m = methodSrc.match(signaturePattern);
  if (!m) return null;
  // 取方法签名后的第一个 '{' 到末尾 '}' 的内容
  const open = methodSrc.indexOf('{');
  const close = methodSrc.lastIndexOf('}');
  return open >= 0 && close > open ? methodSrc.slice(open + 1, close) : null;
}

// ─────────────────────────────────────────────────────────────
// 1. DTO / 状态：按账户 folders 状态存在，兼容 folders 保留
// ─────────────────────────────────────────────────────────────
ok(/export interface AccountFolders \{[\s\S]*?accountId: number;[\s\S]*?folders: FolderDto\[\];[\s\S]*?error: string;[\s\S]*?\}/.test(dtosSrc),
  'JmailDtos：AccountFolders { accountId, folders, error }');
ok(indexSrc.includes('@Local foldersByAccount: AccountFolders[] = [];'),
  'Index：foldersByAccount 按账户分组状态（数组）');
const keepOpen = extractMethod(indexSrc, 'selectAccountKeepDrawerOpen');
ok(keepOpen !== null, 'Index.selectAccountKeepDrawerOpen 存在');
if (keepOpen !== null) {
  ok(keepOpen.includes('this.activeDest = `account:${accountId}`;') &&
    keepOpen.includes('this.listTitle = this.accountLabel(accountId);') &&
    keepOpen.includes('this.selectAccount(accountId);'),
    '账户行选择：更新 activeDest/listTitle 并 selectAccount（加载 folders/会话、当前账户更新）');
  ok(!keepOpen.includes('drawerOpen') && !keepOpen.includes('navigateDrawer'),
    '账户行选择：不触发关抽屉（不调用 navigateDrawer、不改 drawerOpen）');
}
ok((indexSrc.match(/onSelectAccountKeepOpen: \(accountId: number\): void => \{\s*this\.selectAccountKeepDrawerOpen\(accountId\);\s*\}/g) || []).length === 2,
  'Index：两处 DrawerContent（sm/md 抽屉 + lg 常驻树）均接入 onSelectAccountKeepOpen');
const navKeep = extractMethod(indexSrc, 'navigateDrawer');
ok(navKeep !== null && /if \(this\.bp !== 'lg'\) \{\s*this\.drawerOpen = false;\s*\}/.test(navKeep),
  'navigateDrawer：文件夹/其它导航仍保持原逻辑关闭抽屉（sm/md）');
ok(indexSrc.includes('@Local folders: FolderDto[] = [];'),
  'Index：保留 folders 兼容状态（其他调用点）');
ok(indexSrc.includes('currentFolderName') && /currentFolderName\(\)[\s\S]*?this\.folders\.find/.test(indexSrc),
  'Index：currentFolderName 仍走兼容 folders');
ok(indexSrc.includes('private folderAccountSeq: Map<number, number> = new Map<number, number>();'),
  'Index：folderAccountSeq 按账户请求序号');
ok(indexSrc.includes('private nextFolderAccountSeq(') &&
  /nextFolderAccountSeq\(accountId: number\)[\s\S]*?this\.folderAccountSeq\.get\(accountId\)[\s\S]*?this\.folderAccountSeq\.set\(accountId, next\)/.test(indexSrc),
  'Index：nextFolderAccountSeq 递增并写回');
ok(/folderAccountRequestCurrent\(seq: number, accountId: number\)[\s\S]*?this\.hasAccount\(accountId\)[\s\S]*?this\.folderAccountSeq\.get\(accountId\)/.test(indexSrc),
  'Index：folderAccountRequestCurrent 做序号 + 账户存在双校验');

// ─────────────────────────────────────────────────────────────
// 2. DrawerContent：每账户行下渲染该账户 folders + 每账户独立展开
// ─────────────────────────────────────────────────────────────
ok(drawerSrc.includes("import { AccountDto, AccountFolders, FolderDto } from '../commons/core/JmailDtos';"),
  'Drawer：引入 AccountFolders');
ok(drawerSrc.includes('@Param foldersByAccount: AccountFolders[] = [];'),
  'Drawer：@Param foldersByAccount');
ok(drawerSrc.includes('@Param onSelectAccountKeepOpen: (accountId: number) => void'),
  'Drawer：账户行选择使用独立 onSelectAccountKeepOpen 回调（不关抽屉）');
ok(drawerSrc.includes('.onClick(() => this.onNavigate(dest))'),
  'Drawer：文件夹行仍走 onNavigate(dest)（保持原关抽屉路径）');
ok(!drawerSrc.includes('@Param folders: FolderDto[]'),
  'Drawer：不再接收全局单一 folders 数组');
ok(!drawerSrc.includes('ForEach(this.folders'),
  'Drawer：不再直接 ForEach 全局 folders');
ok(!drawerSrc.includes('foldersCollapsed'),
  'Drawer：移除全局 foldersCollapsed 单布尔');

const accountsForEach = drawerSrc.match(/ForEach\(this\.accounts, \(a: AccountDto\) => \{[\s\S]*?\}, \(a: AccountDto\) => `account-\$\{a\.id\}`\)/);
ok(accountsForEach !== null, 'Drawer：按账户遍历 accounts');
ok(accountsForEach !== null && accountsForEach[0].includes('this.accountRow(a.id,'),
  'Drawer：每个账户行渲染 accountRow（该账户文件夹列表）');
ok(/this\.accountRow\(/.test(drawerSrc) && /ForEach\(this\.accountFolders\(accountId\), \(f: FolderDto\) => \{/.test(drawerSrc),
  'Drawer：accountRow 内按账户取 accountFolders(accountId) 并遍历');

const accountRowBuilder = drawerSrc.match(/@Builder\s+accountRow\([\s\S]*?\n  \}/);
ok(accountRowBuilder !== null, 'Drawer：accountRow @Builder 可抽取');
if (accountRowBuilder !== null) {
  const src = accountRowBuilder[0];
  const rowClick = src.match(/\.onClick\(\(\) => \{([\s\S]*?)\}\)/);
  ok(rowClick !== null &&
    rowClick[1].includes('this.toggleAccountFolders(accountId);') &&
    rowClick[1].includes('this.onSelectAccountKeepOpen(accountId);') &&
    !rowClick[1].includes('this.onNavigate('),
    'Drawer：账户行整行 onClick 同时 toggleAccountFolders(本账户) + onSelectAccountKeepOpen（不触发关抽屉导航）');
  ok((src.match(/\.onClick\(/g) || []).length === 1,
    'Drawer：accountRow 仅 1 个 onClick（右侧 ▾/▸ 不独立触发，避免双折叠）');
  ok(src.includes("Text(this.isAccountFoldersExpanded(accountId) ? '▾' : '▸')"),
    'Drawer：右侧 ▾/▸ 仅作展开状态指示');
  ok(src.includes('this.isAccountFoldersExpanded(accountId)'),
    'Drawer：展开态按 accountId 独立判断');
  ok(src.includes('this.folderIcon(f)') && src.includes('`folder:${accountId}:${f.id}`'),
    'Drawer：文件夹行保留 specialUse 图标，dest 携带 accountId + folderId');
  ok(src.includes('this.drawerRow(this.folderIcon(f), f.displayName, `folder:${accountId}:${f.id}`, \'\', true, false)'),
    'Drawer：文件夹行缩进与行高沿用 drawerRow');
  ok(src.includes("this.accountFolderError(accountId) !== ''") &&
    src.includes('Text(this.accountFolderError(accountId))'),
    'Drawer：该账户 error 非空时在账户行下展示错误');
  ok(src.indexOf('accountFolderError(accountId)') < src.indexOf('ForEach(this.accountFolders(accountId)'),
    'Drawer：错误行渲染在文件夹列表前（不隐藏分组）');
}
ok(drawerSrc.includes('private accountFolders(accountId: number): FolderDto[]') &&
  /accountFolders\(accountId: number\)[\s\S]*?if \(section\.accountId === accountId\) \{\s*return section\.folders;/.test(drawerSrc),
  'Drawer：accountFolders 按 accountId 精确取分组（不混入其他账户）');
ok(/accountFolderError\(accountId: number\)[\s\S]*?if \(section\.accountId === accountId\) \{\s*return section\.error;/.test(drawerSrc),
  'Drawer：accountFolderError 按 accountId 取独立错误');

// 每账户独立展开态（默认折叠 = expanded 列表为空；未选中首次点击先选中并展开；多账户可同时展开）
ok(drawerSrc.includes('@Local expandedFolderAccounts: number[] = [];'),
  'Drawer：expandedFolderAccounts 初始为空（默认全部折叠）');
ok(drawerSrc.includes('this.expandedFolderAccounts = toggledExpandedAccounts(this.expandedFolderAccounts, accountId);'),
  'Drawer：展开态切换走纯函数返回新数组');
ok(drawerSrc.includes('return this.expandedFolderAccounts.indexOf(accountId) >= 0;'),
  'Drawer：仅被记录的 accountId 展开');

let toggleExpanded = null;
const toggleFn = extractTopFunction(drawerSrc, 'toggledExpandedAccounts');
ok(toggleFn !== null, 'Drawer：toggledExpandedAccounts 纯函数可抽取');
if (toggleFn !== null) {
  toggleExpanded = new Function(`${stripTypes(toggleFn)}; return toggledExpandedAccounts;`)();
  const fn = toggleExpanded;
  ok(Array.isArray(fn([], 1)) && fn([], 1).length === 1 && fn([], 1)[0] === 1,
    '展开纯函数：默认全折叠 → 点一次账户 1 变为展开');
  ok(fn([1], 1).length === 0, '展开纯函数：再点账户 1 收起');
  const two = fn(fn([], 1), 2);
  ok(two.includes(1) && two.includes(2) && two.length === 2,
    '展开纯函数：账户 1 与账户 2 可同时展开（互不覆盖）');
  ok(fn(two, 1).length === 1 && fn(two, 1)[0] === 2,
    '展开纯函数：取消账户 1 不影响账户 2 的展开');
  ok(fn([], 1).length === 1 && fn([], 2).length === 1,
    '展开纯函数：不同账户初始各自独立');
}

const selectedOfDestFn = extractTopFunction(drawerSrc, 'selectedAccountOfDest');
ok(selectedOfDestFn !== null, 'Drawer：selectedAccountOfDest 纯函数可抽取');
let selectedOfDest = null;
if (selectedOfDestFn !== null) {
  selectedOfDest = new Function(`${stripTypes(selectedOfDestFn)}; return selectedAccountOfDest;`)();
  ok(selectedOfDest('account:2') === 2 && selectedOfDest('folder:2:15') === 2,
    '选中账户解析：account:<id> / folder:<accountId>:<folderId> 均识别为该账户');
  ok(selectedOfDest('aggregate') === -1 && selectedOfDest('') === -1 && selectedOfDest('folder:bad') === -1,
    '选中账户解析：聚合/非法 dest 返回 -1（未选中任意账户）');
}

// 行为级：抽取 toggleAccountFolders 方法体 + 假 this，验证首点展开/二次收起/切换保留/多账号同展
const toggleAccountMethod = extractMethod(drawerSrc, 'toggleAccountFolders');
ok(toggleAccountMethod !== null, 'Drawer.toggleAccountFolders 方法可抽取');
if (toggleAccountMethod !== null && toggleExpanded !== null && selectedOfDest !== null) {
  const body = methodBody(toggleAccountMethod, /toggleAccountFolders/);
  const runToggle = new Function('accountId', 'toggledExpandedAccounts', stripTypes(body));
  const mkCtx = (activeDest, expanded) => ({
    activeDest,
    expandedFolderAccounts: expanded.slice(),
    accountSelected(id) { return selectedOfDest(this.activeDest) === id; },
    isAccountFoldersExpanded(id) { return this.expandedFolderAccounts.indexOf(id) >= 0; }
  });

  const ctx1 = mkCtx('aggregate', []);
  runToggle.call(ctx1, 1, toggleExpanded);
  ok(ctx1.expandedFolderAccounts.length === 1 && ctx1.expandedFolderAccounts[0] === 1,
    '交互：未选中账号首次点击（默认全折叠）→ 展开该账号');
  ctx1.activeDest = 'account:1'; // 模拟 onNavigate 选中后再次点击
  runToggle.call(ctx1, 1, toggleExpanded);
  ok(ctx1.expandedFolderAccounts.length === 0, '交互：同一账号再点 → 收起');

  const ctx2 = mkCtx('account:1', [1]);
  runToggle.call(ctx2, 2, toggleExpanded);
  ok(ctx2.expandedFolderAccounts.includes(1) && ctx2.expandedFolderAccounts.includes(2) &&
    ctx2.expandedFolderAccounts.length === 2,
    '交互：点另一个账号只切换该账号，保留前一个账号展开（多账号同展）');

  const ctx3 = mkCtx('account:2', [1, 2]);
  runToggle.call(ctx3, 1, toggleExpanded);
  ok(ctx3.expandedFolderAccounts.includes(1) && ctx3.expandedFolderAccounts.includes(2),
    '交互：未选中账号首次点击即使此前已展开也保持展开（不误收起）');
  ctx3.activeDest = 'account:1';
  runToggle.call(ctx3, 1, toggleExpanded);
  ok(!ctx3.expandedFolderAccounts.includes(1) && ctx3.expandedFolderAccounts.includes(2),
    '交互：选中后再点收起该账号，不影响账号 2 的展开状态');

  const ctx4 = mkCtx('folder:2:22', [2]);
  runToggle.call(ctx4, 2, toggleExpanded);
  ok(ctx4.expandedFolderAccounts.length === 0,
    '交互：当前选中该账号下文件夹时点账号行 → 收起该账号');
}

// 原有入口/图标保留
ok(drawerSrc.includes("this.drawerRow('⚙', $r('app.string.drawer_settings'), 'settings', '', false, false)"),
  'Drawer：设置入口保留');
ok(drawerSrc.includes("this.drawerRow('＋', $r('app.string.drawer_add_account'), 'wizard', '', false, false)"),
  'Drawer：添加账户入口保留');
ok(drawerSrc.includes('if (this.showAggregate)') && drawerSrc.includes("'aggregate'"),
  'Drawer：聚合收件箱入口保留（受 showAggregate 控制）');
for (const use of ['inbox', 'sent', 'drafts', 'trash', 'junk']) {
  ok(drawerSrc.includes(`f.specialUse === '${use}'`), `Drawer：specialUse=${use} 图标保留`);
}
ok(drawerSrc.includes('.backgroundColor(this.rowBg(`account:${accountId}`))') &&
  drawerSrc.includes('this.rowTextColor(`account:${accountId}`, false)'),
  'Drawer：账户选中高亮逻辑保留（surfaceAlt + primary）');

// ─────────────────────────────────────────────────────────────
// 2.1 账户分组头数量：@Builder 内直接读取 this.accounts.length（值参不刷新缺陷）
// 条件渲染语义：数量始终渲染（无 if 包裹/无空串判断），accounts 为 0 时显示 "0"，
// 为 2 时显示 "2"；账号加载/新增/删除/排序后 accounts 引用变化，Builder 内读取
// this.accounts.length 应随之重新求值（动态刷新效果待 hvigor/真机验证）。
// ─────────────────────────────────────────────────────────────
const groupRowSrc = extractMethod(drawerSrc, 'groupRow');
ok(groupRowSrc !== null, 'Drawer：groupRow @Builder 可抽取');
if (groupRowSrc !== null) {
  ok(!/count\s*:\s*string/.test(groupRowSrc), 'groupRow：签名不再接收 count: string 值参');
  ok(!groupRowSrc.includes('Text(count)') && !groupRowSrc.includes('count !=='),
    'groupRow：不再用传入 count 渲染/判空');
  ok(groupRowSrc.includes('Text(this.accounts.length.toString())'),
    'groupRow：数量直接读取 this.accounts.length.toString()');
  ok(groupRowSrc.includes("Text(collapsed ? '▸' : '▾')") &&
    groupRowSrc.includes('.onClick(() => this.toggleGroup(group))'),
    'groupRow：保留 icon/label/collapsed/group 与折叠切换布局');
}
const groupRowCall = drawerSrc.match(/this\.groupRow\([\s\S]*?'accounts'\)/);
ok(groupRowCall !== null, 'Drawer：groupRow 调用点可定位');
if (groupRowCall !== null) {
  ok(!groupRowCall[0].includes('accounts.length'), 'build 调用 groupRow 不传 accounts.length 值参');
  ok(groupRowCall[0].includes("this.accountsCollapsed, 'accounts')"),
    'groupRow 调用保留 accountsCollapsed 与 group=accounts');
}
ok((drawerSrc.match(/this\.groupRow\(/g) || []).length === 1,
  'Drawer：仅一处 groupRow 调用（无其他调用点遗漏）');

// ─────────────────────────────────────────────────────────────
// 3. Index：启动/loadAccounts/抽屉打开/同步后加载所有账户 folders
// ─────────────────────────────────────────────────────────────
const loadAll = extractMethod(indexSrc, 'loadAllAccountFolders');
ok(loadAll !== null, 'Index.loadAllAccountFolders 存在');
if (loadAll !== null) {
  ok(loadAll.includes('const ids: number[] = [];') &&
    /for \(let i = 0; i < this\.accounts\.length; i\+\+\) \{\s*ids\.push\(this\.accounts\[i\]\.id\);/.test(loadAll),
    'loadAll：快照全部账户 id');
  ok(/for \(let i = 0; i < ids\.length; i\+\+\)[\s\S]*?if \(!this\.hasAccount\(accountId\)\) \{\s*continue;/.test(loadAll),
    'loadAll：逐 id 前检查账户仍存在（删除后跳过）');
  ok(loadAll.includes('await this.loadFoldersOf(accountId);') &&
    loadAll.includes('await this.loadFoldersOfAccount(accountId);'),
    'loadAll：owner 走 loadFoldersOf、其余走 loadFoldersOfAccount');
  ok(loadAll.indexOf('await this.loadFoldersOfAccount(accountId);') >
    loadAll.indexOf('await this.loadFoldersOf(accountId);'),
    'loadAll：串行 await（不并发 N 个 listFolders）');
  ok(!loadAll.includes('Promise.all'), 'loadAll：无 Promise.all 并发');
  ok(loadAll.includes('if (accountId === skipAccountId)') && loadAll.includes('continue;'),
    'loadAll：skipAccountId 避免与 owner 加载重复');
  ok(loadAll.includes('this.pruneFoldersByAccount();'),
    'loadAll：加载前清理已删账户分组');
}

const loadOne = extractMethod(indexSrc, 'loadFoldersOfAccount');
ok(loadOne !== null, 'Index.loadFoldersOfAccount 存在');
if (loadOne !== null) {
  ok(loadOne.includes('const accountSeq = this.nextFolderAccountSeq(accountId);'),
    'loadFoldersOfAccount：发起即递增该账户请求序号');
  ok(loadOne.includes('const rows = await JmailRepository.listFolders(accountId);'),
    'loadFoldersOfAccount：经 JmailRepository.listFolders 读取该账户');
  ok(/if \(!this\.folderAccountRequestCurrent\(accountSeq, accountId\)\)/.test(loadOne) &&
    (loadOne.match(/if \(!this\.folderAccountRequestCurrent\(accountSeq, accountId\)\)/g) || []).length >= 2,
    'loadFoldersOfAccount：成功/失败都丢弃过期（含已删账户）结果');
  ok(loadOne.includes("this.setFoldersOfAccount(accountId, rows, '');"),
    'loadFoldersOfAccount：成功写该账户 folders 分组');
  ok(loadOne.includes('this.setFoldersOfAccount(accountId, [], msg);'),
    'loadFoldersOfAccount：失败写该账户空 folders + 独立 error');
  ok(loadOne.includes('hilog.warn(HILOG_DOMAIN, HILOG_TAG, \'loadFoldersOfAccount failed account=%{public}d: %{public}s\',') &&
    loadOne.includes('accountId, msg'),
    'loadFoldersOfAccount：hilog.warn 仅 accountId + 摘要');
  ok(!loadOne.includes('this.folders ='), 'loadFoldersOfAccount：不覆盖当前 compat folders');
  ok(!loadOne.includes('this.foldersError'), 'loadFoldersOfAccount：不覆盖当前 foldersError（错误按账户隔离）');
}

const loadAccounts = extractMethod(indexSrc, 'loadAccounts');
ok(loadAccounts !== null, 'Index.loadAccounts 存在');
if (loadAccounts !== null) {
  ok(loadAccounts.includes('this.pruneFoldersByAccount();'),
    'loadAccounts：账户列表变化先清理已删账户分组');
  ok(loadAccounts.indexOf('await this.loadFoldersOf(folderOwner);') >= 0 &&
    loadAccounts.indexOf('await this.loadAllAccountFolders(folderOwner);') >
    loadAccounts.indexOf('await this.loadFoldersOf(folderOwner);'),
    'loadAccounts：owner 加载后为其余账户加载 folders（skip owner 不重复）');
  ok(loadAccounts.includes('await this.loadAllAccountFolders(this.accounts[0].id);'),
    'loadAccounts：独立模式首账户 selectAccount 后补齐其余账户');
  ok(loadAccounts.includes('this.foldersByAccount = [];'),
    'loadAccounts：无账户时清空 foldersByAccount');
  // 保留上次修复的失效账户/owner 清理
  ok(loadAccounts.includes('!this.accounts.some((a: AccountDto): boolean => a.id === this.currentAccountId)') &&
    loadAccounts.includes('this.currentAccountId = -1;') && loadAccounts.includes('this.folderLoadSeq = this.folderLoadSeq + 1;'),
    'loadAccounts：保留当前账户失效清理与 folderLoadSeq 作废');
  ok(loadAccounts.includes('this.foldersOwnerId !== -1 && this.foldersOwnerId !== folderOwner'),
    'loadAccounts：保留 owner 变更清理旧 folders');
  const invalidStart = loadAccounts.indexOf('if (this.currentAccountId >= 0 &&');
  const invalidEnd = loadAccounts.indexOf('// 账户列表变化（删除/恢复换库）');
  const invalidBlock = invalidStart >= 0 && invalidEnd > invalidStart
    ? loadAccounts.slice(invalidStart, invalidEnd) : '';
  ok(invalidBlock !== '', 'loadAccounts：当前账户失效分支可定位');
  ok(invalidBlock.includes('this.currentAccountId = -1;') &&
    invalidBlock.includes('this.currentFolderId = -1;'),
    'loadAccounts 失效分支：清 currentAccountId/currentFolderId');
  ok(invalidBlock.includes("this.activeDest = 'aggregate';") &&
    invalidBlock.includes("this.listTitle = $r('app.string.top_bar_title_inbox');"),
    'loadAccounts 失效分支：activeDest/listTitle 重置回聚合态（高亮/路由一致）');
  ok(invalidBlock.includes('this.folders = [];') &&
    invalidBlock.includes("this.foldersError = '';"),
    'loadAccounts 失效分支：清 folders 与 foldersError');
  ok(invalidBlock.includes('this.folderLoadSeq = this.folderLoadSeq + 1;') &&
    invalidBlock.includes('this.foldersOwnerId = -1;'),
    'loadAccounts 失效分支：作废在途 folder 请求并清 owner');
}

const lf = extractMethod(indexSrc, 'loadFoldersOf');
ok(lf !== null, 'Index.loadFoldersOf 存在');
if (lf !== null) {
  ok(lf.includes('const seq = this.folderLoadSeq + 1;') && lf.includes('this.folderLoadSeq = seq;'),
    'loadFoldersOf：保留全局请求序号');
  ok(lf.includes('const accountSeq = this.nextFolderAccountSeq(accountId);'),
    'loadFoldersOf：同时登记按账户序号（与 loadFoldersOfAccount 共用）');
  ok((lf.match(/if \(!this\.folderRequestCurrent\(seq, accountId\)\)/g) || []).length >= 2,
    'loadFoldersOf：保留成功/失败全局 seq+账户校验');
  ok(lf.indexOf('this.folderRequestCurrent(seq, accountId)') < lf.indexOf('this.folders = rows;'),
    'loadFoldersOf：校验不通过不会覆盖 folders');
  ok(lf.includes("this.setFoldersOfAccount(accountId, rows, '');") &&
    lf.includes('this.setFoldersOfAccount(accountId, [], msg);'),
    'loadFoldersOf：成功/失败同步更新该账户抽屉分组');
  ok(lf.includes('this.foldersError = msg;') && lf.includes('this.folders = [];'),
    'loadFoldersOf：保留 foldersError 与失败清空 folders');
}

const runSync = extractMethod(indexSrc, 'runSync');
ok(runSync !== null, 'Index.runSync 存在');
if (runSync !== null) {
  ok(runSync.includes('await this.loadAllAccountFolders();'),
    'runSync：同步完成后加载全部账户 folders（含聚合态）');
  ok(runSync.indexOf('await this.loadAllAccountFolders();') > runSync.indexOf('await JmailRepository.syncAccount(a.id'),
    'runSync：folders 重载位于 syncAccount 之后');
  ok(runSync.indexOf('await JmailRepository.stopIdle(a.id);') <
    runSync.indexOf('await JmailRepository.syncAccount(a.id'),
    'runSync：保留 syncAccount 前 stopIdle');
  const finallyPos = runSync.indexOf('} finally {');
  ok(finallyPos >= 0 && runSync.slice(finallyPos).includes('if (realtimeOn)') &&
    runSync.slice(finallyPos).includes('await JmailRepository.startIdle(a.id'),
    'runSync：保留 finally 按 realtime 偏好恢复 IDLE');
  ok((runSync.match(/invalidateFolders\(a\.id\)/g) || []).length >= 2,
    'runSync：保留 folderCache 失效（成功 + finally）');
  ok(!runSync.includes('await this.loadFoldersOf(this.currentAccountId);'),
    'runSync：不再只重载当前账户 folders');
}

const refreshDrawer = extractMethod(indexSrc, 'refreshDrawerFolders');
ok(refreshDrawer !== null && refreshDrawer.includes('this.loadAllAccountFolders();') &&
  refreshDrawer.includes('if (this.accounts.length === 0)'),
  'Index.refreshDrawerFolders：仅账户非空时加载所有账户 folders');
ok(/toggleDrawer\(\): void \{[\s\S]*?this\.drawerOpen = !this\.drawerOpen;[\s\S]*?if \(this\.drawerOpen\) \{[\s\S]*?this\.refreshDrawerFolders\(\);/.test(indexSrc),
  'Index.toggleDrawer：仅在打开时刷新 folders');
ok(/\.onChange\(\(visible: boolean\) => \{[\s\S]*?const wasOpen = this\.drawerOpen;[\s\S]*?if \(visible && !wasOpen\) \{\s*this\.refreshDrawerFolders\(\);/.test(indexSrc),
  'Index SideBarContainer.onChange：手势打开（false→true）刷新，程序打开不重复');
ok(indexSrc.includes('await this.loadAllAccountFolders();') &&
  indexSrc.includes('await this.loadAllAccountFolders(folderOwner);') &&
  indexSrc.includes('await this.loadAllAccountFolders(this.accounts[0].id);'),
  'Index：启动/loadAccounts/同步均触发按账户加载');
const refreshList = extractMethod(indexSrc, 'onRefreshList');
ok(refreshList !== null && refreshList.includes('await this.loadAllAccountFolders();') &&
  refreshList.indexOf('await this.loadAllAccountFolders();') < refreshList.indexOf('await this.loadThreads(true);'),
  'onRefreshList：下拉刷新先重载所有账户 folders，再 loadThreads');

// 账户增删接线
const added = extractMethod(indexSrc, 'onAccountAdded');
ok(added !== null && added.includes('invalidateFolders(accountId)') && added.includes('await this.loadAccounts();') &&
  added.includes('await this.selectAccount(accountId);'),
  'onAccountAdded：保留 folderCache 失效 + loadAccounts + 选中新账户');
ok(settingsSrc.includes('@Param onAccountsChanged: () => void = () => {') &&
  /await JmailRepository\.deleteAccount\(a\.id\);[\s\S]{0,200}this\.onAccountsChanged\(\);/.test(settingsSrc),
  'SettingsSubPanes：删除账户成功后回调 onAccountsChanged');
ok(/AccountsPane\(\{[\s\S]*?onAccountsChanged: \(\): void => \{[\s\S]*?this\.loadAccounts\(\);/.test(indexSrc),
  'Index：AccountsPane.onAccountsChanged → loadAccounts（重载账户 + folders 分组）');

// ─────────────────────────────────────────────────────────────
// 4. 文件夹点击：选择对应账户 + 文件夹并 loadThreads
// ─────────────────────────────────────────────────────────────
const parseFn = extractTopFunction(indexSrc, 'parseFolderDest');
ok(parseFn !== null, 'Index.parseFolderDest 纯函数可抽取');
if (parseFn !== null) {
  const parse = new Function(`${stripTypes(parseFn)}; return parseFolderDest;`)();
  const good = parse('folder:2:15');
  ok(Array.isArray(good) && good.length === 2 && good[0] === 2 && good[1] === 15,
    'parseFolderDest：folder:2:15 → [2,15]');
  const zero = parse('folder:0:0');
  ok(zero.length === 2 && zero[0] === 0 && zero[1] === 0, 'parseFolderDest：0 号 id 合法');
  for (const bad of ['folder:2', 'folder:2:3:4', 'folder:-1:2', 'folder:2:-3', 'folder:a:2', 'folder:2:1.5', 'account:2', '']) {
    ok(parse(bad).length === 0, `parseFolderDest：非法输入 ${JSON.stringify(bad)} → []`);
  }
}

const nav = extractMethod(indexSrc, 'navigateDrawer');
ok(nav !== null, 'Index.navigateDrawer 存在');
if (nav !== null) {
  const folderBranch = nav.slice(nav.indexOf("dest.startsWith('folder:')"));
  ok(folderBranch.includes('parseFolderDest(dest)'), 'navigateDrawer：folder dest 用 parseFolderDest 解析');
  ok(folderBranch.includes('this.findFolderByAccount(accountId, folderId)'),
    'navigateDrawer：按 accountId+folderId 在对应账户分组查文件夹');
  ok(folderBranch.includes('this.openFolder(accountId, folderId, f.displayName)'),
    'navigateDrawer：命中后调 openFolder(accountId, folderId, displayName)');
  ok(!folderBranch.includes('this.folders.find('),
    'navigateDrawer：不再只在当前 folders 单数组里找（非当前账户文件夹也能点）');
  const aggStart = nav.indexOf("dest === 'aggregate'");
  const folderStart = nav.indexOf("dest.startsWith('folder:')");
  const aggBranch = aggStart >= 0 && folderStart > aggStart ? nav.slice(aggStart, folderStart) : '';
  ok(aggBranch.includes("this.currentAccountId = -1;") &&
    aggBranch.includes("this.foldersError = '';"),
    'navigateDrawer：切聚合态时清 foldersError（旧账户错误不再上浮）');
}

const findFolder = extractMethod(indexSrc, 'findFolderByAccount');
ok(findFolder !== null, 'Index.findFolderByAccount 存在');
if (findFolder !== null) {
  ok(findFolder.includes('if (section.accountId !== accountId)') &&
    findFolder.includes('if (section.folders[j].id === folderId)'),
    'findFolderByAccount：先按 section.accountId 过滤，再按 folderId 命中');
  ok(findFolder.includes('if (this.currentAccountId === accountId)') &&
    findFolder.includes('return this.folders[k];'),
    'findFolderByAccount：保留当前 compat folders 兜底');
}

const openFolder = extractMethod(indexSrc, 'openFolder');
ok(openFolder !== null, 'Index.openFolder 存在');
if (openFolder !== null) {
  ok(openFolder.includes('this.currentAccountId = accountId;'), 'openFolder：选中对应账户');
  ok(openFolder.includes('this.currentFolderId = folderId;'), 'openFolder：选中对应文件夹');
  ok(openFolder.includes('this.activeDest = `folder:${accountId}:${folderId}`;'),
    'openFolder：activeDest 记录账户 + 文件夹（高亮对应行）');
  ok(openFolder.includes('this.listTitle = folderName;'), 'openFolder：标题切文件夹名');
  ok(/if \(accountChanged\) \{\s*await this\.loadFoldersOf\(accountId\);\s*\}/.test(openFolder),
    'openFolder：跨账户先加载目标账户 folders（同步 compat 列表）');
  ok(openFolder.includes('await this.loadThreads(true);'), 'openFolder：最终 loadThreads(true)');
  ok((openFolder.match(/loadThreads\(/g) || []).length === 1,
    'openFolder：只调用一次 loadThreads（不先 selectAccount 再重复加载）');
}

ok((indexSrc.match(/foldersByAccount: this\.foldersByAccount,/g) || []).length === 2,
  'Index：两处 DrawerContent（sm/md 抽屉 + lg 常驻树）均传入 foldersByAccount');

// ─────────────────────────────────────────────────────────────
// 5. 错误状态保留 & 按账户分组隔离
// ─────────────────────────────────────────────────────────────
const loadThreads = extractMethod(indexSrc, 'loadThreads');
ok(loadThreads !== null && loadThreads.includes("if (this.foldersError !== '')") &&
  loadThreads.includes('this.syncText = this.foldersError;'),
  'loadThreads：保留 foldersError 独立错误上浮');
ok(loadThreads !== null && !/this\.foldersError\s*=\s*''/.test(loadThreads),
  'loadThreads：不清空 foldersError');

const setSection = extractMethod(indexSrc, 'setFoldersOfAccount');
ok(setSection !== null, 'Index.setFoldersOfAccount 存在');
if (setSection !== null) {
  const body = methodBody(setSection, /setFoldersOfAccount/);
  const fn = new Function('accountId', 'folders', 'error', stripTypes(body));
  const ctx = {
    foldersByAccount: [
      { accountId: 1, folders: [{ id: 11 }], error: '' },
      { accountId: 2, folders: [{ id: 21 }, { id: 22 }], error: '' }
    ]
  };
  const before = ctx.foldersByAccount;
  fn.call(ctx, 1, [{ id: 12 }, { id: 13 }], '');
  ok(ctx.foldersByAccount !== before, 'setFoldersOfAccount：生成新数组（触发 @Local 刷新）');
  ok(ctx.foldersByAccount.length === 2, 'setFoldersOfAccount：不增减其他账户分组');
  const s1 = ctx.foldersByAccount.find((s) => s.accountId === 1);
  const s2 = ctx.foldersByAccount.find((s) => s.accountId === 2);
  ok(s1 && s1.folders.length === 2 && s1.folders[0].id === 12 && s1.error === '',
    'setFoldersOfAccount：命中账户替换为最新 folders');
  ok(s2 && s2.folders.length === 2 && s2.folders[0].id === 21 && s2.folders[1].id === 22,
    'setFoldersOfAccount：其他账户分组原样保留');
  fn.call(ctx, 1, [], 'boom');
  const s1err = ctx.foldersByAccount.find((s) => s.accountId === 1);
  const s2after = ctx.foldersByAccount.find((s) => s.accountId === 2);
  ok(s1err && s1err.folders.length === 0 && s1err.error === 'boom',
    'setFoldersOfAccount：失败写该账户空 folders + error');
  ok(s2after && s2after.folders.length === 2 && s2after.error === '',
    'setFoldersOfAccount：账户 1 失败不影响账户 2');
  fn.call(ctx, 3, [{ id: 31 }], '');
  const s3 = ctx.foldersByAccount.find((s) => s.accountId === 3);
  ok(ctx.foldersByAccount.length === 3 && s3 && s3.folders[0].id === 31,
    'setFoldersOfAccount：新账户追加分组');
}

const prune = extractMethod(indexSrc, 'pruneFoldersByAccount');
ok(prune !== null, 'Index.pruneFoldersByAccount 存在');
if (prune !== null) {
  const body = methodBody(prune, /pruneFoldersByAccount/);
  const fn = new Function(stripTypes(body));
  const ctx = {
    foldersByAccount: [
      { accountId: 1, folders: [{ id: 11 }], error: '' },
      { accountId: 2, folders: [{ id: 21 }], error: '' }
    ],
    hasAccount(id) { return id !== 2; }
  };
  fn.call(ctx);
  ok(ctx.foldersByAccount.length === 1 && ctx.foldersByAccount[0].accountId === 1,
    'pruneFoldersByAccount：移除已删除账户 folders 分组，保留现存账户');
  const stable = ctx.foldersByAccount;
  fn.call(ctx);
  ok(ctx.foldersByAccount === stable,
    'pruneFoldersByAccount：无变化时不重复赋新数组（避免无谓刷新）');
}

console.log(`\nFOLDER-DRAWER-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
