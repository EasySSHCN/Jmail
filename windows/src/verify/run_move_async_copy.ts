// 2026-12-27 相关改进 Windows 前端行为断言：
//   相关改进 同账号移动本地先行（立即刷新/不等后台；失败事件按 batchId 去重 + message 展示 + 本地刷新）
//   相关改进 跨账号拖拽：同账号 move / 跨账号 IMAP 确认后 copy / POP 拒绝 / 取消不执行 / N 封文案 / 源保留
// 运行：scripts/verify-win-move-async-copy.ps1（stage store.ts + ui_0821_stub；tsc → esbuild → node）。
// 不启动 exe/Tauri。
import { translate } from "../src/i18n";
import { api } from "./ui_0821_stub";
import { useStore } from "../src/_store.verify_move_async_copy";
import type {
  AccountIndexEntry,
  CrossAccountCopyResult,
  FolderDto,
  MessageView,
  ThreadSummaryDto,
  WinMoveAccepted,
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
const eq = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

const ACCOUNTS: AccountIndexEntry[] = [
  { id: 1, email: "a@test", displayName: "A", color: null, provider: "imap" },
  { id: 2, email: "b@test", displayName: "B", color: null, provider: "imap" },
  { id: 3, email: "c@test", displayName: "C", color: null, provider: "pop3" },
];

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

const A_FOLDERS = [FOLDER(11, 1, "INBOX", "inbox"), FOLDER(12, 1, "Archive", null)];
const B_FOLDERS = [FOLDER(21, 2, "INBOX", "inbox"), FOLDER(22, 2, "Projects", null)];
const C_FOLDERS = [FOLDER(31, 3, "INBOX", "inbox")];

const mkThread = (threadId: number, accountId: number, lastMessageId: number, subject: string): ThreadSummaryDto => ({
  threadId,
  accountId,
  lastMessageId,
  subject,
  fromText: "x@test",
  snippet: "",
  lastAt: threadId,
  unreadCount: 0,
  messageCount: 1,
  isPinned: false,
  isMuted: false,
  flags: 0,
  hasAttachments: false,
  totalSize: 0,
});
const THREADS: ThreadSummaryDto[] = [
  mkThread(1, 1, 1001, "A"),
  mkThread(2, 1, 1002, "B"),
  mkThread(3, 1, 1003, "C"),
];
let messageFolder: Record<number, number> = {};

type Calls = {
  localFirst: Array<{ messageIds: number[]; targetFolderId: number; requestId?: string }>;
  oldMoveMessage: unknown[];
  oldMoveMessages: unknown[];
  copyMessagesToAccount: Array<{ messageIds: number[]; targetFolderId: number }>;
  folderUnreadCounts: number[];
  listThreadsFlat: number;
};
let calls: Calls = {
  localFirst: [],
  oldMoveMessage: [],
  oldMoveMessages: [],
  copyMessagesToAccount: [],
  folderUnreadCounts: [],
  listThreadsFlat: 0,
};
let localReject: Error | null = null;
let copyImpl: (input: { messageIds: number[]; targetFolderId: number }) => Promise<CrossAccountCopyResult> = async (input) => ({
  targetAccountId: 2,
  targetFolderId: input.targetFolderId,
  copied: [...input.messageIds],
  skipped: [],
  failed: [],
});
let unreadByAccount: Record<number, Array<{ folderId: number; unread: number }>> = {
  1: [{ folderId: 11, unread: 2 }],
  2: [{ folderId: 22, unread: 1 }],
  3: [],
};
let batchSeq = 0;

const realApi = api as unknown as {
  moveMessagesLocalFirst: (input: { messageIds: number[]; targetFolderId: number; requestId?: string }) => Promise<WinMoveAccepted>;
  moveMessage: (id: number, target: number) => Promise<void>;
  moveMessages: (ids: number[], target: number) => Promise<unknown>;
  copyMessagesToAccount: (input: { messageIds: number[]; targetFolderId: number }) => Promise<CrossAccountCopyResult>;
  copyMessage: (id: number, target: number) => Promise<void>;
  listMessages: (folderId: number, offset: number, limit: number) => Promise<Array<{ id: number; subject: string | null; flags?: number }>>;
  listThreadsFlat: (aid: number, fid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  listThreadsFlatCount: (aid: number, fid: number | null) => Promise<number>;
  listThreads: (aid: number, fid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  listThreadsCount: (aid: number, fid: number | null) => Promise<number>;
  searchThreadsFlat: (q: string, aid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  searchThreadsFlatCount: (q: string, aid: number | null) => Promise<number>;
  searchThreads: (q: string, aid: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  searchThreadsCount: (q: string, aid: number | null) => Promise<number>;
  folderUnreadCounts: (aid: number) => Promise<string>;
  listFolders: (aid: number) => Promise<FolderDto[]>;
  getMessage: (id: number) => Promise<MessageView>;
  setMessageFlags: (id: number, flags: number) => Promise<void>;
};

function installApi() {
  realApi.moveMessagesLocalFirst = async (input) => {
    calls.localFirst.push({ ...input, messageIds: [...input.messageIds] });
    if (localReject) throw localReject;
    for (const mid of input.messageIds) messageFolder[mid] = input.targetFolderId;
    batchSeq++;
    return { batchId: `local-${batchSeq}`, moved: [...input.messageIds], alreadyInTarget: [] };
  };
  realApi.moveMessage = async (id, target) => {
    calls.oldMoveMessage.push({ id, target });
  };
  realApi.moveMessages = async (ids, target) => {
    calls.oldMoveMessages.push({ ids, target });
    return { moved: [...ids], failed: [] };
  };
  realApi.copyMessagesToAccount = async (input) => {
    calls.copyMessagesToAccount.push({ ...input, messageIds: [...input.messageIds] });
    return copyImpl(input);
  };
  realApi.copyMessage = async () => undefined;
  realApi.listMessages = async (folderId) => {
    return THREADS.filter((t) => messageFolder[t.lastMessageId] === folderId).map((t) => ({
      id: t.lastMessageId,
      subject: t.subject,
      flags: 0,
    }));
  };
  const rowsFor = (aid: number, fid: number | null) =>
    THREADS.filter(
      (t) => t.accountId === aid && (fid == null || messageFolder[t.lastMessageId] === fid),
    );
  realApi.listThreadsFlat = async (aid, fid, offset, limit) => {
    calls.listThreadsFlat++;
    return rowsFor(aid, fid).slice(offset, offset + limit);
  };
  realApi.listThreadsFlatCount = async (aid, fid) => rowsFor(aid, fid).length;
  realApi.listThreads = async (aid, fid, offset, limit) => rowsFor(aid, fid).slice(offset, offset + limit);
  realApi.listThreadsCount = async (aid, fid) => rowsFor(aid, fid).length;
  realApi.searchThreadsFlat = async () => [];
  realApi.searchThreadsFlatCount = async () => 0;
  realApi.searchThreads = async () => [];
  realApi.searchThreadsCount = async () => 0;
  realApi.folderUnreadCounts = async (aid) => {
    calls.folderUnreadCounts.push(aid);
    return JSON.stringify(unreadByAccount[aid] ?? []);
  };
  realApi.listFolders = async (aid) => (aid === 1 ? A_FOLDERS : aid === 2 ? B_FOLDERS : C_FOLDERS);
  realApi.getMessage = async (id) =>
    ({
      record: { id, accountId: 1, folderId: messageFolder[id] ?? 11, flags: 0 },
      plainHtml: "",
      safeHtml: null,
      links: [],
    }) as unknown as MessageView;
  realApi.setMessageFlags = async () => undefined;
}

function resetWorld() {
  messageFolder = { 1001: 11, 1002: 11, 1003: 11 };
  calls = {
    localFirst: [],
    oldMoveMessage: [],
    oldMoveMessages: [],
    copyMessagesToAccount: [],
    folderUnreadCounts: [],
    listThreadsFlat: 0,
  };
  localReject = null;
  copyImpl = async (input) => ({
    targetAccountId: 2,
    targetFolderId: input.targetFolderId,
    copied: [...input.messageIds],
    skipped: [],
    failed: [],
  });
  unreadByAccount = {
    1: [{ folderId: 11, unread: 2 }],
    2: [{ folderId: 22, unread: 1 }],
    3: [],
  };
  installApi();
  useStore.setState({
    accounts: ACCOUNTS,
    selectedAccountId: 1,
    selectedFolderId: 11,
    folders: A_FOLDERS,
    accountFolders: { 1: A_FOLDERS, 2: B_FOLDERS, 3: C_FOLDERS },
    expandedAccountIds: [1],
    expandedAccountId: 1,
    threads: THREADS,
    threadsTotal: THREADS.length,
    threadsLoading: false,
    threadsDone: true,
    threadPage: 0,
    threadPerPage: 50,
    threadGroupOn: false,
    searchActive: false,
    searchQuery: "",
    markReadOnOpen: false,
    multiSelectedIds: [1, 2, 3],
    shiftAnchor: 1,
    message: null,
    selectedThreadId: null,
    messageLoading: false,
    rawView: false,
    toast: null,
    toastVars: null,
    err: null,
    crossCopyAsk: null,
    dropAskTarget: null,
    moveAsk: false,
    moveAskMode: "move",
    moveAskThreadId: null,
    winMoveHandledBatchIds: [],
    folderUnread: {},
    readSet: {},
    newArrivedIds: [],
  } as never);
}
const st = () => useStore.getState();
const flush = () => new Promise<void>((r) => setTimeout(r, 5));

async function run() {
  // ── 相关改进：local-first 立即刷新 / 不走旧路径 ───────────────────────────────
  resetWorld();
  useStore.setState({ multiSelectedIds: [1, 2], shiftAnchor: 1 } as never);
  await st().moveThreadsTo([1, 2], 12);
  await flush();
  check(
    "A1 同账号批量移动单次 moveMessagesLocalFirst（本地先行、requestId、不等事件）",
    calls.localFirst.length === 1 &&
      eq(calls.localFirst[0].messageIds, [1001, 1002]) &&
      calls.localFirst[0].targetFolderId === 12 &&
      typeof calls.localFirst[0].requestId === "string" &&
      calls.localFirst[0].requestId!.length > 0 &&
      calls.oldMoveMessage.length === 0 &&
      calls.oldMoveMessages.length === 0,
    JSON.stringify(calls.localFirst),
  );
  check(
    "A2 受理后立即按本地库刷新源列表（已移出 [1,2]）且 toast.moveDone",
    st().threads.length === 1 &&
      st().threads[0].threadId === 3 &&
      st().toast === "toast.moveDone" &&
      calls.listThreadsFlat > 0,
    `threads=${st().threads.map((t) => t.threadId).join(",")} toast=${String(st().toast)}`,
  );
  check(
    "A3 批量成功后多选清空、锚点清空",
    st().multiSelectedIds.length === 0 && st().shiftAnchor === null,
  );

  resetWorld();
  messageFolder[1002] = 11;
  await st().openThread(THREADS[1]);
  calls.listThreadsFlat = 0;
  await st().moveMessageTo(12);
  await flush();
  check(
    "A4 单封 moveMessageTo 走本地先行（[1002]→12），详情清空并刷新",
    calls.localFirst.length === 1 &&
      eq(calls.localFirst[0].messageIds, [1002]) &&
      calls.oldMoveMessage.length === 0 &&
      st().message === null &&
      st().selectedThreadId === null &&
      st().toast === "folder.moved",
  );

  resetWorld();
  st().setMoveAsk(true, "move");
  await st().runMoveAsk(12);
  await flush();
  check(
    "A5 runMoveAsk(move) 多选批量单次本地先行（[1001,1002,1003]→12），不走旧移动",
    calls.localFirst.length === 1 &&
      eq(calls.localFirst[0].messageIds, [1001, 1002, 1003]) &&
      calls.oldMoveMessage.length === 0 &&
      calls.oldMoveMessages.length === 0 &&
      st().multiSelectedIds.length === 0 &&
      st().toast === "folder.moved",
  );

  // 失败事件：message 展示 + 本地刷新 + 去重
  resetWorld();
  await st().moveThreadsTo([1], 12);
  await flush();
  // 模拟后台失败回滚完成：本地库已把 1001 移回源夹 11
  messageFolder[1001] = 11;
  const ev1: WinMoveAsyncEvent = {
    batchId: "evt-1",
    accountId: 1,
    targetFolderId: 12,
    state: "failed_rolled_back",
    failed: [{ messageId: 1001, error: "[OVERQUOTA] Mailbox is full" }],
    rolledBack: [1001],
    rollbackFailed: [],
    movedCount: 1,
    cleanupErrors: [],
    message: "移动失败：[OVERQUOTA] Mailbox is full。已自动将 1 封邮件移回原文件夹，请稍后重试。",
  };
  const loadBefore = calls.listThreadsFlat;
  await st().handleWinMoveAsyncResult(ev1);
  await flush();
  // 2026-12-30 R8：failed_rolled_back（全部已自动移回）＝信息性通知 → 非阻塞 toast
  // （10s 自动消失），不再弹常驻模态 err（r8 实测 21.2s 常驻 + 「确定」UIA 未命中）。
  check(
    "B1 失败事件（全部已移回）：非阻塞 toast（folder.moveRolledBack 承载后端 message），不弹常驻模态 err",
    st().toast === "folder.moveRolledBack" &&
      st().toastVars?.message === ev1.message &&
      st().err === null,
    `toast=${String(st().toast)} vars=${JSON.stringify(st().toastVars)} err=${JSON.stringify(st().err)}`,
  );
  check(
    "B2 失败事件：按本地库刷新回滚后的源/目标视图（1001 回到列表）+ 未读重读",
    st().threads.some((t) => t.lastMessageId === 1001) &&
      calls.listThreadsFlat > loadBefore &&
      calls.folderUnreadCounts.includes(1),
    JSON.stringify(st().threads.map((t) => t.lastMessageId)),
  );
  // 去重：再投同一 batchId，必须忽略（不重新提示/不刷新）
  const toastBefore = st().toast;
  const loadAfter = calls.listThreadsFlat;
  await st().handleWinMoveAsyncResult(ev1);
  check(
    "B3 同一 batchId 重复事件被忽略（dedupe）",
    st().toast === toastBefore && calls.listThreadsFlat === loadAfter,
    `toast=${String(st().toast)} loads=${calls.listThreadsFlat - loadAfter}`,
  );
  // 2026-12-30 R8 新增：徽章查询失败不得吞掉列表 reload（旧实现两步同 try，catch 跳过 loadThreads）
  resetWorld();
  await st().moveThreadsTo([1], 12);
  await flush();
  messageFolder[1001] = 11;
  realApi.folderUnreadCounts = async () => {
    throw new Error("badge query failed");
  };
  const loadBeforeD = calls.listThreadsFlat;
  await st().handleWinMoveAsyncResult({ ...ev1, batchId: "evt-d1" });
  await flush();
  check(
    "设计项 徽章查询失败（folderUnreadCounts reject）：列表仍按本地库 reload（回滚邮件回到列表），提示为 toast",
    calls.listThreadsFlat > loadBeforeD &&
      st().threads.some((t) => t.lastMessageId === 1001) &&
      st().toast === "folder.moveRolledBack",
    `loads=${calls.listThreadsFlat - loadBeforeD} threads=${JSON.stringify(st().threads.map((t) => t.lastMessageId))}`,
  );

  resetWorld();
  const ev2: WinMoveAsyncEvent = {
    batchId: "evt-2",
    accountId: 1,
    targetFolderId: 12,
    state: "rollback_partial",
    failed: [{ messageId: 1002, error: "boom-partial" }],
    rolledBack: [1001],
    rollbackFailed: [{ messageId: 1002, error: "用户已再移动该邮件" }],
    movedCount: 2,
    cleanupErrors: ["cleanup failed"],
    message: "移动失败：boom-partial。已自动移回 1 封；另有 1 封未能移回，请手动核对。",
  };
  await st().handleWinMoveAsyncResult(ev2);
  await flush();
  check(
    "B4 rollback_partial：rollbackFailed 明细显示（message 未含原文时追加）且 cleanup 入技术详情",
    (st().err?.user ?? "").includes(ev2.message) &&
      (st().err?.user ?? "").includes("用户已再移动该邮件") &&
      (st().err?.tech ?? "").includes("cleanup failed"),
    JSON.stringify(st().err),
  );

  // ── 相关改进：跨账号拖拽 ────────────────────────────────────────────────
  resetWorld();
  await st().dropThreadsToFolder([1, 2], 22); // A→B(IMAP)
  await flush();
  const ask = st().crossCopyAsk;
  check(
    "C1 跨账号 IMAP drop：弹确认上下文（源 A→目标 B、所选 N=2），尚未 copy/move",
    !!ask &&
      eq(ask.messageIds, [1001, 1002]) &&
      ask.targetFolderId === 22 &&
      ask.sourceAccountId === 1 &&
      ask.targetAccountId === 2 &&
      ask.sourceLabel === "A" &&
      ask.targetLabel === "B" &&
      calls.copyMessagesToAccount.length === 0 &&
      calls.localFirst.length === 0,
    JSON.stringify({ ask, copy: calls.copyMessagesToAccount.length, local: calls.localFirst.length }),
  );
  st().cancelCrossCopy();
  check(
    "C2 取消确认：不执行 copy（调用数 0）、上下文清空",
    st().crossCopyAsk === null && calls.copyMessagesToAccount.length === 0,
  );

  // 重新 drop → 确认复制
  await st().dropThreadsToFolder([1, 2], 22);
  await st().runCrossCopy();
  await flush();
  check(
    "C3 确认后调用 copyMessagesToAccount（N=2、目标 22）",
    calls.copyMessagesToAccount.length === 1 &&
      eq(calls.copyMessagesToAccount[0].messageIds, [1001, 1002]) &&
      calls.copyMessagesToAccount[0].targetFolderId === 22,
    JSON.stringify(calls.copyMessagesToAccount),
  );
  check(
    "C4 结果 copied/skipped 提示 + 源保留（源列表仍有 3 封，未走 move）",
    st().toast === "folder.crossCopyDone" &&
      st().toastVars?.copied === "2" &&
      st().toastVars?.skipped === "0" &&
      st().threads.length === 3 &&
      calls.localFirst.length === 0 &&
      calls.oldMoveMessage.length === 0,
    `${String(st().toast)} / ${JSON.stringify(st().toastVars)}`,
  );
  check(
    "C5 复制后刷新目标账号未读投影",
    calls.folderUnreadCounts.includes(2),
  );

  // 部分失败：copied/skipped/failed 计数 + failed 逐项原文
  resetWorld();
  copyImpl = async (input) => ({
    targetAccountId: 2,
    targetFolderId: input.targetFolderId,
    copied: [1001],
    skipped: [1002],
    failed: [{ messageId: 1003, error: "[OVERQUOTA] Mailbox is full" }],
  });
  await st().dropThreadsToFolder([1, 2, 3], 22);
  const ask3 = st().crossCopyAsk;
  check(
    "C6 批量 N=3 文案上下文：确认含全部 3 封",
    !!ask3 && ask3.messageIds.length === 3,
    JSON.stringify(ask3?.messageIds),
  );
  await st().runCrossCopy();
  await flush();
  check(
    "C7 部分失败：err.user 含 copied/skipped/failed 计数与逐项原文，tech 亦含原文",
    (st().err?.user ?? "").includes("成功 1 封") &&
      (st().err?.user ?? "").includes("跳过 1 封") &&
      (st().err?.user ?? "").includes("失败 1 封") &&
      (st().err?.user ?? "").includes("[OVERQUOTA] Mailbox is full") &&
      (st().err?.tech ?? "").includes("[OVERQUOTA] Mailbox is full"),
    JSON.stringify(st().err),
  );

  // POP 目标：前端直接拒绝提示，不弹确认、不调用 copy
  resetWorld();
  await st().dropThreadsToFolder([1, 2], 31); // A→C(POP3)
  await flush();
  check(
    "C8 跨账号 POP 目标：前端直接拒绝提示（具体账号），不弹确认/不调 copy",
    st().crossCopyAsk === null &&
      st().toast === "folder.dropForbiddenNotImap" &&
      st().toastVars?.account === "C" &&
      calls.copyMessagesToAccount.length === 0 &&
      calls.localFirst.length === 0,
    `${String(st().toast)} / ${JSON.stringify(st().toastVars)}`,
  );

  // 同账号 drop 仍走移动（local-first），不弹跨账号确认
  resetWorld();
  await st().dropThreadsToFolder([1], 12);
  await flush();
  check(
    "C9 同账号 drop：走 local-first move（[1001]→12），不开跨账号确认/copy",
    calls.localFirst.length === 1 &&
      eq(calls.localFirst[0].messageIds, [1001]) &&
      st().crossCopyAsk === null &&
      calls.copyMessagesToAccount.length === 0,
    JSON.stringify(calls.localFirst),
  );

  // 后端调用级拒绝（如 OAuth2/缺凭据）原文透传
  resetWorld();
  copyImpl = async () => {
    throw new Error("配置缺失或非法: 目标账号「b@test」为 POP3 邮箱，不是 IMAP 账号：仅 IMAP 账号支持拖拽复制到文件夹");
  };
  await st().dropThreadsToFolder([1], 22);
  await st().runCrossCopy();
  await flush();
  check(
    "C10 copy 调用级 reject：后端原文展示（用户可读）",
    (st().err?.user ?? "").includes("POP3 邮箱，不是 IMAP 账号"),
    JSON.stringify(st().err),
  );

  // 三语 i18n 新 key + N/from/to 占位符
  for (const lang of ["zh", "zh-TW", "en"] as const) {
    const body = translate(lang, "folder.crossCopyBody", { from: "A", to: "B", n: 3 });
    check(
      `C11 i18n ${lang}: crossCopyBody 含 from/to/N 与仅复制/不移除语义`,
      body.includes("A") && body.includes("B") && body.includes("3") && !body.includes("{n}") &&
        translate(lang, "folder.crossCopyTitle") !== "folder.crossCopyTitle" &&
        translate(lang, "folder.crossCopyConfirm") !== "folder.crossCopyConfirm" &&
        translate(lang, "folder.dropForbiddenNotImap") !== "folder.dropForbiddenNotImap",
      body,
    );
  }

  console.log(results.join("\n"));
  console.log(`MOVE-ASYNC-COPY-TEST=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
  if (fail > 0 || pass === 0) throw new Error(`MOVE-ASYNC-COPY-TEST FAIL pass=${pass} fail=${fail}`);
}

void run().catch((e) => {
  console.log(results.join("\n"));
  console.log(`MOVE-ASYNC-COPY-TEST=FAIL pass=${pass} fail=${fail}`);
  throw e;
});
