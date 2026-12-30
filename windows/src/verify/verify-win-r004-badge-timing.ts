// 2026-12-27 相关改进 Windows 前端离线行为断言：失败回滚后 Notes 未读徽章时序/清零。
// 运行：scripts/verify-win-r004-badge-timing.ps1
//   （stage store.ts → ui_0821_stub；tsc 主检查 + runner tsc；esbuild → node；不启动 exe/Tauri）
//
// 被测链路（真实 store 行为，非源码正则）：
//   handleWinMoveAsyncResult → set({err}) → await api.folderUnreadCounts(accountId)
//     → set({folderUnread: mergeFolderUnread(prev, rows)}) → Sidebar 徽章
//     (Sidebar.tsx:517-525: (s.folderUnread[f.id] ?? 0) > 0 && render)
//
// 2026-12-27 修复（后端 jmail-api folder_unread_counts_json 改 folder LEFT JOIN message）：
//   真实后端口径 = 该账号全部文件夹都出行，未读 0 也返回 {"folderId":..,"unread":0}。
//   本文件 C 组即按修复后的真实口径（含零行）断言；数据库层零行由 Rust 测试
//   tests/win_account_drag_async_test.rs 的 folder_unread_counts_* 两个用例覆盖。
//
// 用例：
//   A 顺序：调用后立刻读（await 未完成）err 已呈现、徽章仍旧值；await 后归零
//   B 延迟 200/500/1000ms：延迟中=旧值，延迟结束后=新值
//   C 相关改进 真实口径（含零行）+ 二次刷新仍 0 + 另一账户徽章不被清
//   D loadThreads 汇聚点（移动/标已读后的列表刷新）含零行 → 归零 + 多账户互不清
//   E 打开邮件后未读归 0（本地增量）+ 4s 对账 merge 清零
//   F 跨账号复制刷新 targetAccountId（目标账户未展开/无 accountFolders 也成立）+ 源账户不动
import { api } from "./ui_0821_stub";
import { useStore } from "../src/_store.verify_r004_badge_timing";
import type {
  CrossAccountCopyResult,
  FolderDto,
  MessageView,
  ThreadSummaryDto,
  WinMoveAsyncEvent,
} from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  if (ok) pass++;
  else fail++;
};

const ACCOUNT = 1;
// 选中账户设为 2（不同于事件 accountId）：跳过 handler 末尾的 loadThreads 分支，
// 该分支会 fire-and-forget 再发一次 folderUnreadCounts，跨用例延迟解析会污染下一用例状态。
// 徽章刷新（folderUnreadCounts → mergeFolderUnread）与选中账户无关。
const SELECTED_ACCOUNT = 2;
const INBOX = 11;
const NOTES = 12;
const OTHER_INBOX = 21;

type UnreadRow = { folderId: number; unread: number };

const realApi = api as unknown as {
  folderUnreadCounts: (aid: number) => Promise<string>;
  listThreadsFlat: (aid: number, fid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  listThreadsFlatCount: (aid: number, fid: number | null) => Promise<number>;
  searchThreadsFlat: (q: string, aid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  searchThreadsFlatCount: (q: string, aid: number | null) => Promise<number>;
  listThreads: (aid: number, fid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  listThreadsCount: (aid: number, fid: number | null) => Promise<number>;
  searchThreads: (q: string, aid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  searchThreadsCount: (q: string, aid: number | null) => Promise<number>;
  setTrayUnreadState: (unread: boolean, tooltip: string) => Promise<void>;
  appVersion: () => Promise<string>;
  getMessage: (id: number) => Promise<MessageView>;
  setMessageFlags: (id: number, flags: number) => Promise<void>;
  trayBlinkAck: () => Promise<void>;
  copyMessagesToAccount: (input: { messageIds: number[]; targetFolderId: number }) => Promise<CrossAccountCopyResult>;
  listFolders: (aid: number) => Promise<FolderDto[]>;
};

let unreadRows: Record<number, UnreadRow[]> = {};
let unreadDelayMs = 0;
let unreadCalls: Array<{ aid: number; at: number }> = [];
let flagCalls: Array<{ id: number; flags: number }> = [];
let copyCalls: Array<{ messageIds: number[]; targetFolderId: number }> = [];
let messageFolder: Record<number, number> = {};
let messageFlags: Record<number, number> = {};

function installApi() {
  realApi.folderUnreadCounts = async (aid: number) => {
    unreadCalls.push({ aid, at: Date.now() });
    if (unreadDelayMs > 0) await new Promise<void>((r) => setTimeout(r, unreadDelayMs));
    return JSON.stringify(unreadRows[aid] ?? []);
  };
  realApi.listThreadsFlat = async () => [];
  realApi.listThreadsFlatCount = async () => 0;
  realApi.searchThreadsFlat = async () => [];
  realApi.searchThreadsFlatCount = async () => 0;
  realApi.listThreads = async () => [];
  realApi.listThreadsCount = async () => 0;
  realApi.searchThreads = async () => [];
  realApi.searchThreadsCount = async () => 0;
  realApi.setTrayUnreadState = async () => undefined;
  realApi.appVersion = async () => "0.8.25";
  realApi.getMessage = async (id: number) =>
    ({
      record: { id, accountId: ACCOUNT, folderId: messageFolder[id] ?? INBOX, flags: messageFlags[id] ?? 0 },
      plainHtml: "",
      safeHtml: null,
      links: [],
    }) as unknown as MessageView;
  realApi.setMessageFlags = async (id: number, flags: number) => {
    flagCalls.push({ id, flags });
  };
  realApi.trayBlinkAck = async () => undefined;
  realApi.copyMessagesToAccount = async (input) => {
    copyCalls.push({ messageIds: [...input.messageIds], targetFolderId: input.targetFolderId });
    return {
      targetAccountId: 2,
      targetFolderId: input.targetFolderId,
      copied: [...input.messageIds],
      skipped: [],
      failed: [],
    };
  };
  realApi.listFolders = async () => [];
}

type WorldOpts = {
  selectedAccountId: number;
  selectedFolderId: number | null;
  threads: ThreadSummaryDto[];
  folderUnread: Record<number, number>;
  rowsByAccount: Record<number, UnreadRow[]>;
  delayMs: number;
  markReadOnOpen?: boolean;
  folders?: FolderDto[];
  accountFolders?: Record<number, FolderDto[]>;
  messageFolder?: Record<number, number>;
  messageFlags?: Record<number, number>;
};

function resetWorld(opts: WorldOpts) {
  unreadRows = Object.fromEntries(
    Object.entries(opts.rowsByAccount).map(([aid, rows]) => [aid, rows.map((r) => ({ ...r }))]),
  );
  unreadDelayMs = opts.delayMs;
  unreadCalls = [];
  flagCalls = [];
  copyCalls = [];
  messageFolder = opts.messageFolder ?? {};
  messageFlags = opts.messageFlags ?? {};
  installApi();
  useStore.setState({
    accounts: [],
    selectedAccountId: opts.selectedAccountId,
    selectedFolderId: opts.selectedFolderId,
    folders: opts.folders ?? [],
    accountFolders: opts.accountFolders ?? {},
    expandedAccountIds: [],
    expandedAccountId: null,
    threads: opts.threads,
    threadsTotal: opts.threads.length,
    threadsLoading: false,
    threadsDone: true,
    threadPage: 0,
    threadPerPage: 50,
    threadGroupOn: false,
    searchActive: false,
    searchQuery: "",
    markReadOnOpen: opts.markReadOnOpen ?? false,
    multiSelectedIds: [],
    shiftAnchor: null,
    message: null,
    selectedThreadId: null,
    messageLoading: false,
    rawView: false,
    toast: null,
    toastVars: null,
    err: null,
    crossCopyAsk: null,
    winMoveHandledBatchIds: [],
    folderUnread: { ...opts.folderUnread },
    readSet: {},
    newArrivedIds: [],
  } as never);
}

const st = () => useStore.getState();
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
async function waitFor(cond: () => boolean, budgetMs: number): Promise<boolean> {
  const end = Date.now() + budgetMs;
  while (Date.now() < end) {
    if (cond()) return true;
    await sleep(20);
  }
  return cond();
}
/** Sidebar.tsx:518 的徽章取值口径：>0 显示数字，否则隐藏（0） */
const badge = (fid: number) => {
  const n = st().folderUnread[fid] ?? 0;
  return n > 0 ? n : 0;
};

const FOLDER = (id: number, accountId: number, remoteName: string, specialUse: string | null): FolderDto =>
  ({
    id,
    accountId,
    remoteName,
    displayName: remoteName,
    specialUse,
    uidvalidity: 1,
    lastUid: 1,
    isSynced: true,
    parentId: null,
    isProtected: false,
    delimiter: "/",
    isSelectable: true,
  }) as FolderDto;

const mkThread = (threadId: number, lastMessageId: number, subject: string, flags = 0): ThreadSummaryDto => ({
  threadId,
  accountId: ACCOUNT,
  lastMessageId,
  subject,
  fromText: "x@test",
  snippet: "",
  lastAt: threadId,
  unreadCount: 1,
  messageCount: 1,
  isPinned: false,
  isMuted: false,
  flags,
  hasAttachments: false,
  totalSize: 0,
});

let evSeq = 0;
function mkEv(): WinMoveAsyncEvent {
  evSeq++;
  return {
    batchId: `badge-timing-${evSeq}`,
    accountId: ACCOUNT,
    targetFolderId: NOTES,
    state: "failed_rolled_back",
    failed: [
      { messageId: 101, error: "连接 IMAP 服务器失败 (os error 10054)" },
      { messageId: 102, error: "连接 IMAP 服务器失败 (os error 10054)" },
      { messageId: 103, error: "连接 IMAP 服务器失败 (os error 10054)" },
    ],
    rolledBack: [101, 102, 103],
    rollbackFailed: [],
    movedCount: 3,
    cleanupErrors: [],
    message: "移动失败：连接 IMAP 服务器失败 (os error 10054)。已自动将 3 封邮件移回原文件夹，请稍后重试。",
  };
}

// 修复后的真实后端投影：该账号全部文件夹都出行（0 未读也出行）
const ROWS_POSTFIX = (inboxUnread: number, notesUnread: number): UnreadRow[] => [
  { folderId: INBOX, unread: inboxUnread },
  { folderId: NOTES, unread: notesUnread },
];

async function caseA_order() {
  resetWorld({
    selectedAccountId: SELECTED_ACCOUNT,
    selectedFolderId: INBOX,
    threads: [],
    folderUnread: { [INBOX]: 6, [NOTES]: 3 },
    rowsByAccount: { [ACCOUNT]: ROWS_POSTFIX(9, 0) },
    delayMs: 0,
  });
  const ev = mkEv();
  const p = st().handleWinMoveAsyncResult(ev);
  check(
    "A1 调用后立刻读（await 未完成）：R8 口径＝非阻塞 toast（folder.moveRolledBack 承载 message）、不弹常驻模态 err；Notes 徽章仍为旧值 3",
    st().toast === "folder.moveRolledBack" && st().toastVars?.message === ev.message && st().err === null && badge(NOTES) === 3,
    `toast=${String(st().toast)} err=${st().err ? "set" : "null"} notes=${badge(NOTES)}`,
  );
  await p;
  check(
    "A2 await handleWinMoveAsyncResult 完成（folderUnreadCounts 含 Notes 0 行）：Notes 徽章归零；提示保持非模态（err=null）",
    badge(NOTES) === 0 && st().folderUnread[NOTES] === 0 && st().err === null,
    `notes=${badge(NOTES)} raw=${String(st().folderUnread[NOTES])}`,
  );
  check(
    "A3 未读刷新确实调用了 folderUnreadCounts(accountId)",
    unreadCalls.some((c) => c.aid === ACCOUNT),
    `calls=${JSON.stringify(unreadCalls)}`,
  );
}

async function caseB_delays() {
  for (const d of [200, 500, 1000]) {
    resetWorld({
      selectedAccountId: SELECTED_ACCOUNT,
      selectedFolderId: INBOX,
      threads: [],
      folderUnread: { [INBOX]: 6, [NOTES]: 3 },
      rowsByAccount: { [ACCOUNT]: ROWS_POSTFIX(9, 0) },
      delayMs: d,
    });
    const ev = mkEv();
    const t0 = Date.now();
    const p = st().handleWinMoveAsyncResult(ev);
    const immediate = badge(NOTES);
    await sleep(Math.floor(d * 0.4));
    const mid = badge(NOTES);
    await p;
    const elapsed = Date.now() - t0;
    check(
      `B-${d} 延迟 ${d}ms：立即读=${immediate}（旧值 3）、延迟中=${mid}（旧值 3）、await 后=${badge(NOTES)}（新值 0）`,
      immediate === 3 && mid === 3 && badge(NOTES) === 0 && elapsed >= d - 15,
      `elapsed=${elapsed}ms notes=${badge(NOTES)}`,
    );
  }
}

async function caseC_realBackendProjection() {
  // 修复后真实口径：rows 含 Notes 0 行；另一账户 folder 21=5 在 prev 中，rows 不含它。
  resetWorld({
    selectedAccountId: SELECTED_ACCOUNT,
    selectedFolderId: INBOX,
    threads: [],
    folderUnread: { [INBOX]: 6, [NOTES]: 3, [OTHER_INBOX]: 5 },
    rowsByAccount: { [ACCOUNT]: ROWS_POSTFIX(9, 0), 2: [{ folderId: OTHER_INBOX, unread: 5 }] },
    delayMs: 200,
  });
  const ev = mkEv();
  const p = st().handleWinMoveAsyncResult(ev);
  check("C1 真实口径：调用后立刻读 Notes 徽章=3（旧值）", badge(NOTES) === 3, `notes=${badge(NOTES)}`);
  await p;
  check(
    "C2 真实后端口径（0 未读文件夹出行 unread=0）：await 完成后 Notes 徽章归零",
    badge(NOTES) === 0 && st().folderUnread[NOTES] === 0,
    `notes=${badge(NOTES)}`,
  );
  check(
    "C3 真实口径：Inbox 行正常应用（6→9）且另一账户 folder 21 不被清零（相关改进 互不清）",
    st().folderUnread[INBOX] === 9 && st().folderUnread[OTHER_INBOX] === 5,
    `inbox=${String(st().folderUnread[INBOX])} other=${String(st().folderUnread[OTHER_INBOX])}`,
  );
  await sleep(500);
  const ev2 = mkEv();
  await st().handleWinMoveAsyncResult(ev2);
  check(
    "C4 等 500ms 后再完成一轮 folderUnreadCounts 合并：Notes 仍为 0（无回跳）",
    badge(NOTES) === 0 && st().folderUnread[OTHER_INBOX] === 5,
    `notes=${badge(NOTES)} other=${String(st().folderUnread[OTHER_INBOX])}`,
  );
}

async function caseD_loadThreadsMerge() {
  // 移动/批量标已读后的汇聚点：loadThreads 内 fire-and-forget folderUnreadCounts + merge
  resetWorld({
    selectedAccountId: ACCOUNT,
    selectedFolderId: INBOX,
    threads: [],
    folderUnread: { [INBOX]: 6, [NOTES]: 3, [OTHER_INBOX]: 5 },
    rowsByAccount: { [ACCOUNT]: ROWS_POSTFIX(9, 0) },
    delayMs: 0,
  });
  await st().loadThreads(true);
  const ok = await waitFor(() => st().folderUnread[NOTES] === 0, 800);
  check(
    "设计项 loadThreads 汇聚点（列表刷新后 rows 含 Notes 0 行）：Notes 3→0、Inbox 6→9",
    ok && st().folderUnread[INBOX] === 9,
    `notes=${badge(NOTES)} inbox=${String(st().folderUnread[INBOX])}`,
  );
  check(
    "设计项 loadThreads 刷新只更新本账号 folder，另一账户 21=5 不被清（相关改进）",
    st().folderUnread[OTHER_INBOX] === 5,
    `other=${String(st().folderUnread[OTHER_INBOX])}`,
  );
}

async function caseF_crossAccountCopy() {
  // 跨账号复制刷新 targetAccountId：目标账户未展开（accountFolders 无 2），仍靠 rows 的零行清零
  resetWorld({
    selectedAccountId: ACCOUNT,
    selectedFolderId: INBOX,
    threads: [],
    folderUnread: { [INBOX]: 2, [NOTES]: 3, 22: 1 }, // 22 = B 账户 Projects（旧值 1）
    rowsByAccount: {
      [ACCOUNT]: ROWS_POSTFIX(2, 3),
      2: [
        { folderId: OTHER_INBOX, unread: 5 },
        { folderId: 22, unread: 0 },
      ],
    },
    delayMs: 0,
    accountFolders: { [ACCOUNT]: [FOLDER(INBOX, ACCOUNT, "INBOX", "inbox"), FOLDER(NOTES, ACCOUNT, "Notes", null)] },
  });
  useStore.setState({
    crossCopyAsk: {
      messageIds: [1001],
      targetFolderId: 22,
      sourceAccountId: ACCOUNT,
      targetAccountId: 2,
      sourceLabel: "A",
      targetLabel: "B",
    },
  } as never);
  await st().runCrossCopy();
  await sleep(20);
  check(
    "F1 跨账号复制后刷新 targetAccountId(2) 的 folderUnreadCounts",
    copyCalls.length === 1 && unreadCalls.some((c) => c.aid === 2),
    `copy=${JSON.stringify(copyCalls)} unread=${JSON.stringify(unreadCalls.map((c) => c.aid))}`,
  );
  check(
    "F2 目标账户未展开（accountFolders 无 2）也把 Projects(22) 旧值 1 清成 0（依赖后端零行）",
    st().folderUnread[22] === 0 && st().accountFolders[2] === undefined,
    `f22=${String(st().folderUnread[22])} acctFolders2=${String(st().accountFolders[2])}`,
  );
  check(
    "F3 源账户徽章不被目标账户刷新误清（11=2,12=3 保持）",
    st().folderUnread[INBOX] === 2 && st().folderUnread[NOTES] === 3 && st().folderUnread[OTHER_INBOX] === 5,
    JSON.stringify(st().folderUnread),
  );
}

async function caseE_openThreadMarkRead() {
  // 打开邮件后未读归 0：本地增量 -1（Inbox 1→0）+ 4s 对账 merge 清零 Notes（rows 含 0 行）
  resetWorld({
    selectedAccountId: ACCOUNT,
    selectedFolderId: INBOX,
    threads: [mkThread(1, 1001, "S1", 0)],
    folderUnread: { [INBOX]: 1, [NOTES]: 3, [OTHER_INBOX]: 5 },
    rowsByAccount: { [ACCOUNT]: ROWS_POSTFIX(0, 0) },
    delayMs: 0,
    markReadOnOpen: true,
    folders: [FOLDER(INBOX, ACCOUNT, "INBOX", "inbox"), FOLDER(NOTES, ACCOUNT, "Notes", null)],
    messageFolder: { 1001: INBOX },
    messageFlags: { 1001: 0 },
  });
  const t0 = Date.now();
  await st().openThread(st().threads[0]);
  check(
    "E1 打开未读邮件（markReadOnOpen）：setMessageFlags 落库 + Inbox 本地增量 1→0",
    flagCalls.some((c) => c.id === 1001 && c.flags === 1) && badge(INBOX) === 0,
    `flags=${JSON.stringify(flagCalls)} inbox=${badge(INBOX)}`,
  );
  check(
    "E2 打开邮件当即：其他文件夹(Notes=3)与另一账户(21=5)不被提前改动",
    badge(NOTES) === 3 && st().folderUnread[OTHER_INBOX] === 5,
    JSON.stringify(st().folderUnread),
  );
  const ok = await waitFor(() => st().folderUnread[NOTES] === 0, 4800);
  const elapsed = Date.now() - t0;
  check(
    "E3 4s 对账后（openThread 的 folderUnreadCounts merge，rows 含 Notes 0 行）：Notes 3→0，21=5 保持",
    ok && badge(INBOX) === 0 && st().folderUnread[OTHER_INBOX] === 5 && elapsed >= 3800,
    `elapsed=${elapsed}ms notes=${badge(NOTES)} other=${String(st().folderUnread[OTHER_INBOX])}`,
  );
}

async function run() {
  await caseA_order();
  await caseB_delays();
  await caseC_realBackendProjection();
  await caseD_loadThreadsMerge();
  await caseF_crossAccountCopy();
  await caseE_openThreadMarkRead();
  console.log(results.join("\n"));
  console.log(`R004-BADGE-TIMING-TEST=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
  if (fail > 0 || pass === 0) throw new Error(`R004-BADGE-TIMING-TEST FAIL pass=${pass} fail=${fail}`);
}

void run().catch((e) => {
  throw e;
});
