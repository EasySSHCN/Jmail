// 相关改进 前端行为验证：文件夹映射缺陷修复
//   A. mUTF-7 显示解码（wire 名 → 可读名）
//   B. selectAccount 无 specialUse:inbox 时回退 remoteName 精确 INBOX（不是 folders[0]）
//   C. syncAccount 失败（编排上抛）后 finally 仍刷新 folders + threads
//   D. syncAllAccounts 失败（编排上抛）后 finally 仍刷新 folders + threads
// 桩形状对齐真实门面类型（FolderDto / ThreadSummaryDto / fmtError）。
import { useStore } from "../src/_store.verify";
import { calls, state } from "./stub";
import { decodeImapUtf7 } from "../src/components/format";
import {
  buildFolderTree,
  decodeFolderPath,
  folderDisplayLabel,
  folderLeafName,
  folderPathLabel,
  isSelectableFolder,
  otherGroupLayout,
} from "../src/components/folderTree";
import type { FolderDto, ThreadSummaryDto } from "../src/api/types";

const ACCT = 1;
const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

const folder = (
  id: number,
  remoteName: string,
  displayName = remoteName,
  specialUse: FolderDto["specialUse"] = null,
  parentId: number | null = null,
  delimiter: string | null = ".",
  isSelectable = true,
  isNoInferiors = false,
): FolderDto => ({
  id,
  accountId: ACCT,
  remoteName,
  displayName,
  specialUse,
  uidvalidity: 1,
  lastUid: 0,
  isSynced: true,
  parentId,
  isProtected: false,
  delimiter,
  isSelectable,
  isNoInferiors,
});

const thread = (id: number): ThreadSummaryDto => ({
  threadId: id,
  accountId: ACCT,
  lastMessageId: id,
  subject: `t${id}`,
  fromText: "from",
  snippet: "snippet",
  lastAt: id,
  unreadCount: 0,
  messageCount: 1,
  isPinned: false,
  isMuted: false,
  flags: 0,
  hasAttachments: false,
  totalSize: 0,
});

const reset = () => {
  calls.length = 0;
  state.syncShouldFail = false;
  (globalThis as any).__lastErr = undefined;
};

useStore.setState({
  showError: ((e: unknown) => {
    (globalThis as any).__lastErr = e;
  }) as never,
  showToast: (() => {}) as never,
});

// ── A. 显示层 mUTF-7 解码 ────────────────────────────────────────────────────
check(
  "A1 wire 名 INBOX.&YqWIaA- → INBOX.报表",
  decodeImapUtf7("INBOX.&YqWIaA-") === "INBOX.报表",
  decodeImapUtf7("INBOX.&YqWIaA-"),
);
check(
  "A2 wire 名 &kBp35Q- → 通知",
  decodeImapUtf7("INBOX.&kBp35Q-") === "INBOX.通知",
  decodeImapUtf7("INBOX.&kBp35Q-"),
);
check("A3 &- 转义 → 字面 &", decodeImapUtf7("A&-B") === "A&B", decodeImapUtf7("A&-B"));
check(
  "A4 宽容 + 形态 &d+1P4ZAad+U- → 短信通知",
  decodeImapUtf7("&d+1P4ZAad+U-") === "短信通知",
  decodeImapUtf7("&d+1P4ZAad+U-"),
);

// ── B. selectAccount：无 inbox 属性时精确匹配 INBOX ──────────────────────────
reset();
state.folders = [
  folder(100, "INBOX.&YqWIaA-", "报表"), // folders[0]：自定义夹（可能为空）
  folder(101, "INBOX", "INBOX", null), // 无 specialUse 属性，仅 remoteName 精确 INBOX
];
state.threads = [];
useStore.setState({
  selectedAccountId: null,
  selectedFolderId: null,
  folders: [],
  threads: [],
  syncActive: false,
  err: null,
});
await useStore.getState().selectAccount(ACCT);
let st = useStore.getState();
check(
  "B1 无 specialUse:inbox → selectedFolderId = 精确 INBOX(101)，不是 folders[0](100)",
  st.selectedFolderId === 101,
  `selected=${st.selectedFolderId}`,
);

reset();
state.folders = [folder(100, "INBOX.&YqWIaA-", "报表"), folder(102, "Other")];
state.threads = [];
useStore.setState({ selectedAccountId: null, selectedFolderId: null, folders: [], threads: [] });
await useStore.getState().selectAccount(ACCT);
st = useStore.getState();
check(
  "B2 仅 INBOX.* / 普通夹 → 不误选（selectedFolderId=null，不落 folders[0]）",
  st.selectedFolderId === null,
  `selected=${st.selectedFolderId}`,
);

// ── C. syncAccount 失败后 finally 刷新 folders + threads ─────────────────────
reset();
const oldFolders = [folder(100, "INBOX.&YqWIaA-", "报表")];
const fullFolders = [
  folder(1, "INBOX", "收件箱", "inbox"),
  folder(2, "INBOX.npm", "INBOX.npm"),
  folder(3, "Sent Messages", "已发送", "sent"),
];
state.folders = fullFolders;
state.threads = [thread(9)];
state.syncShouldFail = true;
useStore.setState({
  selectedAccountId: ACCT,
  selectedFolderId: 1,
  folders: oldFolders,
  threads: [],
  syncActive: false,
});
await useStore.getState().syncAccount(ACCT);
st = useStore.getState();
const idxSyncC = calls.findIndex((c) => c.fn === "syncAllSequential");
const idxFoldersC = calls.findIndex((c) => c.fn === "listFolders");
const idxThreadsC = calls.findIndex((c) => c.fn === "listThreads");
check(
  "C1 sync 编排失败后 listFolders 仍执行（且在 sync 之后）",
  idxSyncC >= 0 && idxFoldersC > idxSyncC,
  JSON.stringify(calls.map((c) => c.fn)),
);
check(
  "C2 失败后 store.folders 已更新为全量新列表（3 条）",
  st.folders.length === fullFolders.length && st.folders.some((f) => f.id === 1),
  `folders=${st.folders.map((f) => f.id).join(",")}`,
);
check(
  "C3 失败后 listThreads 仍执行且 threads 已刷新（threadId=9）",
  // 相关改进 后默认 flatMode：刷新走 listThreadsFlat（同一刷新语义，端点名不同）
  (calls.findIndex((c) => c.fn === "listThreads") > idxSyncC ||
    calls.findIndex((c) => c.fn === "listThreadsFlat") > idxSyncC) &&
    st.threads.length === 1 &&
    st.threads[0].threadId === 9,
  `threads=${st.threads.map((t) => t.threadId).join(",")}`,
);
check(
  "C4 失败态保留：syncHuman.kind=failed 且 showError 已浮出",
  st.syncHuman.kind === "failed" && (globalThis as any).__lastErr != null,
  `kind=${st.syncHuman.kind}`,
);

// ── D. syncAllAccounts 失败后 finally 刷新 folders + threads ─────────────────
reset();
state.folders = fullFolders;
state.threads = [thread(11)];
state.syncShouldFail = true;
useStore.setState({
  selectedAccountId: ACCT,
  selectedFolderId: 1,
  folders: oldFolders,
  threads: [],
  accounts: [{ id: ACCT, email: "me@local.test", displayName: "me" } as never],
  syncActive: false,
});
await useStore.getState().syncAllAccounts();
st = useStore.getState();
const idxSyncD = calls.findIndex((c) => c.fn === "syncAllSequential");
const idxFoldersD = calls.findIndex((c) => c.fn === "listFolders");
const idxThreadsD = calls.findIndex((c) => c.fn === "listThreads");
check(
  "设计项 全账号 sync 编排失败后 listFolders 仍执行",
  idxSyncD >= 0 && idxFoldersD > idxSyncD && st.folders.length === fullFolders.length,
  JSON.stringify(calls.map((c) => c.fn)),
);
check(
  "设计项 全账号 sync 失败后 threads 已刷新（threadId=11）",
  (idxThreadsD > idxSyncD ||
    calls.findIndex((c) => c.fn === "listThreadsFlat") > idxSyncD) &&
    st.threads.length === 1 &&
    st.threads[0].threadId === 11,
  `threads=${st.threads.map((t) => t.threadId).join(",")}`,
);

// ── E. 相关改进 层级文件夹（parent_id 建树 / delimiter / Noselect）────────────
const inbox = folder(1, "INBOX", "收件箱", "inbox");
const github = folder(2, "INBOX.GitHub", "GitHub", null, 1);
const npm = folder(3, "INBOX.npm", "npm", null, 1);
const deepC = folder(4, "INBOX.a.b.c", "c", null, 5);
const ab = folder(5, "INBOX.a.b", "b", null, 6);
const a = folder(6, "INBOX.a", "a", null, 1);

const tree6xm = buildFolderTree([inbox, github, npm, deepC, ab, a]);
check(
  "E1 parent_id 建树：INBOX.GitHub/npm 挂 INBOX，深链 a.b.c 逐级挂",
  tree6xm.roots.length === 1 &&
    tree6xm.roots[0].id === 1 &&
    (tree6xm.childrenOf.get(1) ?? []).map((f) => f.id).join(",") === "2,3,6" &&
    tree6xm.childrenOf.get(6)?.[0].id === 5 &&
    tree6xm.childrenOf.get(5)?.[0].id === 4,
  JSON.stringify([...tree6xm.childrenOf.entries()].map(([k, v]) => [k, v.map((f) => f.id)])),
);

const alphaShared = folder(11, "Alpha.Shared", "Shared", null, 12);
const betaShared = folder(13, "Beta.Shared", "Shared", null, 14);
const treeSameLeaf = buildFolderTree([alphaShared, betaShared]);
check(
  "E2 同名异父的 Shared 各自保留且父不同（parent_id 区分）",
  alphaShared.id !== betaShared.id &&
    alphaShared.displayName === betaShared.displayName &&
    alphaShared.parentId !== betaShared.parentId &&
    treeSameLeaf.roots.length === 2,
);

const folderNamedOther = folder(20, "其他文件夹", "其他文件夹", null, null);
const childOfNamedOther = folder(21, "其他文件夹/222", "222", null, 20, "/");
const fakeInbox = folder(22, "INBOX.Fake", "Fake", null, null);
const treeNoHardcode = buildFolderTree([folderNamedOther, childOfNamedOther, fakeInbox]);
check(
  "E3 不按组名/INBOX 前缀归类：名为其他文件夹的节点仅按 parent_id 挂子；INBOX.Fake 独立根",
  treeNoHardcode.roots.some((f) => f.id === 20) &&
    treeNoHardcode.childrenOf.get(20)?.[0].id === 21 &&
    treeNoHardcode.roots.some((f) => f.id === 22) &&
    !treeNoHardcode.childrenOf.get(20)?.some((f) => f.id === 22),
);

const container = folder(30, "&UXZO1mWHTvZZOQ-", "其他文件夹", null, null, "/", false);
const note = folder(31, "&UXZO1mWHTvZZOQ-/&dtFjpw-", "通知", null, 30, "/");
const treeSlash = buildFolderTree([container, note]);
check(
  "E4 delimiter=/ 账号层级 + Noselect 容器仅作容器（不可选）",
  treeSlash.roots[0].id === 30 &&
    treeSlash.childrenOf.get(30)?.[0].id === 31 &&
    !isSelectableFolder(container) &&
    isSelectableFolder(note),
);

const cyclicA = folder(40, "A", "A", null, 41);
const cyclicB = folder(41, "B", "B", null, 40);
const treeCycle = buildFolderTree([cyclicA, cyclicB]);
check("E5 parent_id 成环保护：回退为根，不无限递归", treeCycle.roots.length === 2);

check(
  "E6 账号 delimiter 路径/叶名解码：. 账号不切 /，/ 账号切段解码",
  decodeFolderPath("INBOX.&YqWIaA-", ".") === "INBOX.报表" &&
    decodeFolderPath("INBOX.&YqWIaA-", "/") === "INBOX.报表" &&
    folderLeafName("INBOX.&YqWIaA-", ".") === "报表" &&
    folderLeafName("&UXZO1mWHTvZZOQ-/&dtFjpw-", "/") === "监控" &&
    folderLeafName("Flat.Child", null) === "Flat.Child",
);

// Noselect 容器在 store.selectFolder 层也不可被选中
reset();
state.folders = [inbox, container];
useStore.setState({ selectedAccountId: ACCT, selectedFolderId: 1, folders: state.folders, threads: [] });
await useStore.getState().selectFolder(30);
st = useStore.getState();
check(
  "E7 selectFolder(Noselect 容器) 不改变 selectedFolderId",
  st.selectedFolderId === 1,
  `selected=${st.selectedFolderId}`,
);

// 追加（协调方 20:59）：无属性 INBOX 作父、INBOX.npm 层级、非 INBOX 前缀不误挂
const inboxNoAttr = folder(60, "INBOX", "收件箱", null);
const npmChild = folder(61, "INBOX.npm", "npm", null, 60);
const otherRoot = folder(62, "Other", "Other", null, null);
const otherChild = folder(63, "Other.Child", "Child", null, 62);
const treeLead = buildFolderTree([inboxNoAttr, npmChild, otherRoot, otherChild]);
check(
  "E8 无属性 INBOX 仍作父（精确名称）；INBOX.npm 挂 INBOX，Other.Child 挂 Other 不误挂",
  treeLead.roots.map((f) => f.id).join(",") === "60,62" &&
    treeLead.childrenOf.get(60)?.map((f) => f.id).join(",") === "61" &&
    treeLead.childrenOf.get(62)?.map((f) => f.id).join(",") === "63" &&
    !treeLead.childrenOf.get(60)?.some((f) => f.id === 63),
);
check(
  "E9 映射候选路径显示层级叶名，folder.id/remoteName 仍是完整绑定",
  folderPathLabel([inboxNoAttr, npmChild], npmChild) === "收件箱 / npm" &&
    npmChild.remoteName === "INBOX.npm",
  folderPathLabel([inboxNoAttr, npmChild], npmChild),
);

// ── F. 相关改进 QQ 根夹「其他文件夹」形态（项目负责人 0.8.14 截图）──────────────
const qqRoot = folder(70, "&UXZO1mWHTvZZOQ-", "其他文件夹", null, null, "/", false);
const qqKeep = folder(71, "&UXZO1mWHTvZZOQ-/&T911WQ-", "保留", null, 70, "/");
const qqSub = folder(72, "&UXZO1mWHTvZZOQ-/QQ&kK5O9ouilgU-", "QQ邮件订阅", null, 70, "/");
const qqSms = folder(73, "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "短信通知", null, 70, "/");
const qqMon = folder(74, "&UXZO1mWHTvZZOQ-/&dtFjpw-", "监控", null, 70, "/");
const qqMail = folder(75, "&UXZO1mWHTvZZOQ-/oksmtp@example.test", "oksmtp@example.test", null, 70, "/");
const qqFolders = [qqRoot, qqKeep, qqSub, qqSms, qqMon, qqMail];
const qqTree = buildFolderTree(qqFolders);
const qqLayout = otherGroupLayout(qqTree, qqTree.roots, "其他文件夹");
check(
  "F1 QQ 根「其他文件夹」作父：子显叶名，根充当组头不重复（entries 不含根）",
  qqLayout.headerRoot?.id === 70 &&
    qqLayout.entries.map((f) => f.id).join(",") === "71,72,73,74,75" &&
    qqLayout.entries.every((f) => f.displayName !== "其他文件夹" && !f.displayName.includes("/")) &&
    qqTree.childrenOf.get(70)?.length === 5,
  JSON.stringify(qqLayout.entries.map((f) => f.displayName)),
);
check(
  "F2 旧库全路径 display 兜底取叶名（QQ 中文+delimiter /）；remoteName 原样保留",
  folderDisplayLabel(folder(76, "&UXZO1mWHTvZZOQ-/&T911WQ-", "其他文件夹/保留", null, 70, "/")) === "保留" &&
    folderDisplayLabel(folder(77, "&UXZO1mWHTvZZOQ-/QQ&kK5O9ouilgU-", "其他文件夹/QQ邮件订阅", null, 70, "/")) === "QQ邮件订阅" &&
    qqKeep.remoteName === "&UXZO1mWHTvZZOQ-/&T911WQ-",
);
check(
  "F3 映射候选路径按 parent_id 显叶名不重复：其他文件夹 / 保留",
  (() => {
    const stale = folder(78, "&UXZO1mWHTvZZOQ-/&T911WQ-", "其他文件夹/保留", null, 70, "/");
    return folderPathLabel([qqRoot, stale], stale) === "其他文件夹 / 保留";
  })(),
);
const qqA = folder(81, "&UXZO1mWHTvZZOQ-/A", "A", null, 70, "/");
const qqB = folder(82, "&UXZO1mWHTvZZOQ-/A/B", "B", null, 81, "/");
const qqDeepTree = buildFolderTree([qqRoot, qqA, qqB]);
const qqDeepLayout = otherGroupLayout(qqDeepTree, qqDeepTree.roots, "其他文件夹");
check(
  "F4 多级「其他文件夹/A/B」：逐级 parent_id 树 + 组内入口仅 A，B 挂 A",
  qqDeepLayout.headerRoot?.id === 70 &&
    qqDeepLayout.entries.map((f) => f.id).join(",") === "81" &&
    qqDeepTree.childrenOf.get(81)?.[0].id === 82 &&
    folderPathLabel([qqRoot, qqA, qqB], qqB) === "其他文件夹 / A / B",
);
const plainOther = folder(90, "Other", "Other", null, null, "/");
const plainTree = buildFolderTree([plainOther]);
const plainLayout = otherGroupLayout(plainTree, plainTree.roots, "其他文件夹");
check(
  "F5 无同名真实根夹时沿用虚拟组头（entries=根夹，行为不回退）",
  plainLayout.headerRoot === null && plainLayout.entries.map((f) => f.id).join(",") === "90",
);

// ── G. 相关改进 Bug② 组头计数与组内条目同源（6xm 形态：2 根夹 + 5 个 INBOX.* 子夹）
// 修复前：Sidebar 组头数 = acctFolders.filter(!specialUse).length = 7（把收件箱下
//   5 个 INBOX.* 子夹也计入），组内渲染 = otherGroupLayout.entries = 2 → 7≠2。
// 修复后：组头数 = otherLayout.entries.length（单一来源）。
const gInbox = folder(110, "INBOX", "收件箱", "inbox");
const gA1 = folder(111, "JmailTestA1", "JmailTestA1", null, null, ".");
const gA2 = folder(112, "JmailTestA2", "JmailTestA2", null, null, ".");
const gChildren = [1, 2, 3, 4, 5].map((n) =>
  folder(120 + n, `INBOX.JmailTestA${n}`, `JmailTestA${n}`, null, 110, "."),
);
const gFolders = [gInbox, gA1, gA2, ...gChildren];
const gTree = buildFolderTree(gFolders);
// 复刻 Sidebar 侧栏两种口径（修复前 / 修复后）：
const gSpecialRootIds = new Set(gTree.roots.filter((f) => f.specialUse).map((f) => f.id));
const gOtherRoots = gTree.roots.filter((f) => !gSpecialRootIds.has(f.id));
const gOldCount = gFolders.filter((f) => !f.specialUse).length; // 修复前口径（缺陷）
const gLayout = otherGroupLayout(gTree, gOtherRoots, "其他文件夹");
const gNewCount = gLayout.entries.length; // 修复后口径（单一来源）
check(
  "G1 修复前口径复现缺陷：全量 non-special 计数 7（2 根夹+5 收件箱子夹）≠ 组内条目 2",
  gOldCount === 7 &&
    gLayout.entries.map((f) => f.id).join(",") === "111,112" &&
    gOldCount !== gLayout.entries.length,
  `old=${gOldCount} entries=${gLayout.entries.length}`,
);
check(
  "G2 修复后口径：组头数 == 组内条目数（otherGroupLayout.entries.length，单一来源）",
  gNewCount === gLayout.entries.length && gNewCount === 2,
  `new=${gNewCount}`,
);
check(
  "G3 收件箱子夹不进组：5 个 INBOX.JmailTestA* 挂 INBOX 下且不在 entries",
  gTree.childrenOf.get(110)?.length === 5 &&
    gLayout.entries.every((f) => !f.remoteName.startsWith("INBOX.")),
  JSON.stringify([...gTree.childrenOf.get(110) ?? []].map((f) => f.remoteName)),
);
// QQ 形态（真实「其他文件夹」根夹作组头）同口径：组头数=entries（其子夹+其余根夹）
const gQqLayout = otherGroupLayout(qqTree, qqTree.roots, "其他文件夹");
check(
  "G4 QQ 根夹形态组头数 == 组内条目数（entries=5 子夹）",
  gQqLayout.headerRoot?.id === 70 && gQqLayout.entries.length === 5,
  `entries=${gQqLayout.entries.length}`,
);

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
