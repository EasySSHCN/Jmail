// Windows 阅读区残留修复（2026-12-24）验证：
//   A. readerState 纯函数单测
//   B. staged store + ui_0821_stub（形状对齐真实门面）集成测试：
//      切空文件夹 / 切有邮件文件夹不自动选中 / 切账户 / 打开竞态 / 刷新 /
//      删除当前邮件 / 批量删除 / 列表清空。
// 运行：scripts/verify-win-reader-clear.ps1（esbuild bundle → node）；不启动 exe/Tauri。
import {
  clearReaderIfMessageDeleted,
  clearReaderPatch,
  reconcileReaderAfterList,
  resolveReaderView,
  selectedThreadIn,
  type ReaderStateSlice,
} from "../src/readerState";
import { api } from "./ui_0821_stub";
import { useStore } from "../src/_store.verify_reader";
import type { FolderDto, MessageView, ThreadSummaryDto } from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ─────────────────────────── A. 纯函数 ───────────────────────────
const mv = (id: number): MessageView => ({
  record: { id } as never,
  plainHtml: "",
  safeHtml: null,
  links: [],
});
const t = (threadId: number, lastMessageId: number) => ({ threadId, lastMessageId });
const emptyReader: ReaderStateSlice = {
  selectedThreadId: null,
  message: null,
  messageLoading: false,
  rawView: false,
};

{
  const p = clearReaderPatch();
  check("A1 空态补丁字段齐全", p.selectedThreadId === null && p.message === null && p.messageLoading === false && p.rawView === false);

  check("A2 无选中但残留 message → empty", resolveReaderView({ selectedThreadId: null, message: mv(1), messageLoading: false, threads: [t(10, 1)] }) === "empty");
  check("A3 选中会话不在当前列表 → empty", resolveReaderView({ selectedThreadId: 10, message: mv(1), messageLoading: false, threads: [t(11, 2)] }) === "empty");
  check("A4 详情与当前行 lastMessageId 不匹配 → empty", resolveReaderView({ selectedThreadId: 10, message: mv(9), messageLoading: false, threads: [t(10, 1)] }) === "empty");
  check("A5 加载中且会话在列表 → loading", resolveReaderView({ selectedThreadId: 10, message: null, messageLoading: true, threads: [t(10, 1)] }) === "loading");
  check("A6 有效选择+匹配详情 → message", resolveReaderView({ selectedThreadId: 10, message: mv(1), messageLoading: false, threads: [t(10, 1)] }) === "message");
  check("A7 列表空且无选中 → empty", resolveReaderView({ selectedThreadId: null, message: mv(1), messageLoading: false, threads: [] }) === "empty");

  const r1 = reconcileReaderAfterList({ ...emptyReader, selectedThreadId: 10, message: mv(1), messageLoading: false, rawView: false }, []);
  check("A8 列表清空 → 清空选择", r1.selectedThreadId === null && r1.message === null && r1.messageLoading === false);
  const r2 = reconcileReaderAfterList({ selectedThreadId: null, message: mv(1), messageLoading: false, rawView: false }, [t(10, 1)]);
  check("A9 无选中但残留详情 → 清空详情", r2.selectedThreadId === null && r2.message === null);
  const r3 = reconcileReaderAfterList({ selectedThreadId: 10, message: mv(1), messageLoading: false, rawView: false }, [t(10, 1)]);
  check("A10 刷新后会话仍在且详情匹配 → 保持", Object.keys(r3).length === 0);
  const r4 = reconcileReaderAfterList({ selectedThreadId: 10, message: mv(1), messageLoading: false, rawView: false }, [t(10, 2)]);
  check("A11 刷新后会话仍在但详情不匹配新行 → 清空", r4.selectedThreadId === null && r4.message === null);
  const r5 = reconcileReaderAfterList({ selectedThreadId: 10, message: null, messageLoading: true, rawView: false }, [t(10, 1)]);
  check("A12 加载中且会话仍在 → 保持加载态", Object.keys(r5).length === 0);
  const r6 = reconcileReaderAfterList({ selectedThreadId: 10, message: null, messageLoading: true, rawView: false }, []);
  check("A13 加载中会话消失 → 清空并作废", r6.selectedThreadId === null && r6.messageLoading === false);
  const r7 = reconcileReaderAfterList({ selectedThreadId: 10, message: null, messageLoading: false, rawView: false }, [t(10, 1)]);
  check("A14 选中但无详情（失败态）→ 清空", r7.selectedThreadId === null);

  check("A15 删除命中当前详情 → 清空", clearReaderIfMessageDeleted({ selectedThreadId: 10, message: mv(1), messageLoading: false, rawView: false }, [1]).message === null);
  check("A16 删除未命中当前详情 → 不清空", Object.keys(clearReaderIfMessageDeleted({ selectedThreadId: 10, message: mv(1), messageLoading: false, rawView: false }, [2])).length === 0);
  check("A17 selectedThreadIn 命中/未命中", selectedThreadIn(10, [10, 11]) && !selectedThreadIn(null, [10]) && !selectedThreadIn(12, [10]));
}

// ─────────────────────────── B. store 集成 ───────────────────────────
type AnyApi = Record<string, (...a: any[]) => Promise<any>>;
const realApi = api as unknown as AnyApi;

type MsgMeta = { threadId: number; folderId: number; accountId: number };
const META: Record<number, MsgMeta> = {
  1001: { threadId: 101, folderId: 11, accountId: 1 },
  1002: { threadId: 102, folderId: 13, accountId: 1 },
  1003: { threadId: 103, folderId: 21, accountId: 2 },
};
const mkMessage = (id: number): MessageView => {
  const m = META[id];
  return {
    record: {
      id,
      accountId: m?.accountId ?? 1,
      folderId: m?.folderId ?? 11,
      flags: 0,
      attachments: [],
      fromText: "sender@example.com",
      subject: `msg-${id}`,
      bodyText: "",
      snippet: "",
      hasAttachments: false,
    } as never,
    plainHtml: "",
    safeHtml: null,
    links: [],
  };
};

const T1 = { threadId: 101, accountId: 1, lastMessageId: 1001, subject: "T1", fromText: "", snippet: "", lastAt: 3, unreadCount: 0, messageCount: 1, isPinned: false, isMuted: false, flags: 0, hasAttachments: false, totalSize: 0 } as ThreadSummaryDto;
const T2 = { ...T1, threadId: 102, lastMessageId: 1002, subject: "T2" } as ThreadSummaryDto;
const T3 = { ...T1, threadId: 103, accountId: 2, lastMessageId: 1003, subject: "T3" } as ThreadSummaryDto;

const FOLDER = (id: number, accountId: number, remoteName: string, specialUse: string | null) =>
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
  }) as unknown as FolderDto;

const FOLDERS_A = [
  FOLDER(11, 1, "INBOX", "inbox"),
  FOLDER(12, 1, "Empty", null),
  FOLDER(13, 1, "Work", null),
  FOLDER(14, 1, "Mixed", null),
];
const FOLDERS_B = [FOLDER(21, 2, "INBOX", "inbox")];

let lists: Record<number, ThreadSummaryDto[]> = {};
let getMessageImpl: (id: number) => Promise<MessageView> = async (id) => mkMessage(id);
let listFlatImpl: ((accountId: number, folderId: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>) | null = null;

function installApi() {
  realApi.listFolders = async (aid: number) => (aid === 1 ? FOLDERS_A : FOLDERS_B);
  realApi.folderUnreadCounts = async () => "[]";
  realApi.listThreadsFlat = async (aid: number, fid: number | null, offset: number, limit: number) => {
    if (listFlatImpl) return listFlatImpl(aid, fid, offset, limit);
    const all = fid != null ? lists[fid] ?? [] : Object.values(lists).flat().filter((x) => x.accountId === aid);
    return all.slice(offset, offset + limit);
  };
  realApi.listThreadsFlatCount = async (aid: number, fid: number | null) => {
    if (fid != null) return (lists[fid] ?? []).length;
    return Object.values(lists).flat().filter((x) => x.accountId === aid).length;
  };
  realApi.searchThreadsFlat = async () => [];
  realApi.searchThreadsFlatCount = async () => 0;
  realApi.getMessage = async (id: number) => getMessageImpl(id);
  realApi.setMessageFlags = async (id: number, flags: number) => {
    if ((flags & 8) !== 0) {
      for (const key of Object.keys(lists)) {
        lists[Number(key)] = lists[Number(key)].filter((th) => th.lastMessageId !== id);
      }
    }
  };
}

function resetWorld() {
  lists = { 11: [T1], 12: [], 13: [T2], 14: [T1, T2], 21: [T3] };
  getMessageImpl = async (id) => mkMessage(id);
  listFlatImpl = null;
  installApi();
  useStore.setState({
    selectedAccountId: 1,
    expandedAccountId: 1,
    expandedAccountIds: [1],
    accountFolders: {},
    selectedFolderId: 11,
    folders: FOLDERS_A,
    threads: [T1] as never,
    selectedThreadId: null,
    message: null,
    messageLoading: false,
    rawView: false,
    multiSelectedIds: [],
    shiftAnchor: null,
    searchActive: false,
    searchQuery: "",
    threadGroupOn: false,
    markReadOnOpen: false,
    batchDeleteAsk: false,
    dropAskTarget: null,
    moveAsk: false,
    moveAskThreadId: null,
    junkAsk: false,
    junkAskKind: null,
    unjunkAsk: false,
    junkAskThreadId: null,
    newArrivedIds: [],
    folderUnread: {},
    readSet: {},
    err: null,
  } as never);
}

const deferred = <T>() => {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => {
    resolve = r;
  });
  return { promise, resolve };
};

const st = () => useStore.getState();

async function runStoreScenarios() {
  // B1 切到空文件夹：立即清空，列表空后仍空
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  check("B1a 打开 T1 成功展示", st().selectedThreadId === 101 && st().message?.record.id === 1001);
  const emptyList = deferred<ThreadSummaryDto[]>();
  listFlatImpl = async (_aid, fid) => (fid === 12 ? emptyList.promise : []);
  const pEmpty = st().selectFolder(12);
  check("B1b 切空夹同步立即清空阅读区", st().selectedThreadId === null && st().message === null && st().messageLoading === false);
  emptyList.resolve([]);
  await pEmpty;
  check("B1c 空夹列表加载后无残留", st().threads.length === 0 && st().selectedThreadId === null && st().message === null);

  // B2 切到有邮件文件夹：立即清空且不自动选中，加载后仍空选择
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  const workList = deferred<ThreadSummaryDto[]>();
  listFlatImpl = async (_aid, fid) => (fid === 13 ? workList.promise : []);
  const pWork = st().selectFolder(13);
  check("B2a 切有邮件夹同步立即清空", st().selectedThreadId === null && st().message === null);
  workList.resolve([T2]);
  await pWork;
  check("B2b 有邮件夹列表加载后不自动选中", st().threads.length === 1 && st().threads[0].threadId === 102 && st().selectedThreadId === null && st().message === null);
  await st().openThread(T2);
  check("B2c 用户点击新夹邮件后才展示", st().selectedThreadId === 102 && st().message?.record.id === 1002);

  // B3 切账户：立即清空，加载后也不保留
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  const accFolders = deferred<FolderDto[]>();
  const origListFolders = realApi.listFolders;
  realApi.listFolders = async (aid: number) => (aid === 2 ? accFolders.promise : FOLDERS_A);
  const pAcc = st().selectAccount(2);
  check("B3a 切账户同步立即清空", st().selectedThreadId === null && st().message === null);
  accFolders.resolve(FOLDERS_B);
  await pAcc;
  realApi.listFolders = origListFolders;
  check("B3b 切账户加载后不保留旧详情", st().selectedThreadId === null && st().message === null && st().selectedAccountId === 2 && st().threads.length === 1 && st().threads[0].threadId === 103);
  check("B3c selectAccount 同步 expandedAccountId", st().expandedAccountId === 2);

  // B3d selectAccount(null)：展开行与选中账户同步为 null，阅读区清空
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  await st().selectAccount(null);
  check("B3d selectAccount(null) 同步展开行为 null 且清空阅读区", st().expandedAccountId === null && st().selectedAccountId === null && st().selectedThreadId === null && st().message === null && st().threads.length === 0);

  // B4 切夹时 openThread 在途：迟到响应被丢弃
  resetWorld();
  await st().selectFolder(11);
  const slow1 = deferred<MessageView>();
  getMessageImpl = async () => slow1.promise;
  const pOpen = st().openThread(T1);
  check("B4a 点击即进入加载态且旧详情为空", st().selectedThreadId === 101 && st().messageLoading === true && st().message === null);
  await st().selectFolder(12);
  check("B4b 切夹清空", st().selectedThreadId === null && st().messageLoading === false);
  slow1.resolve(mkMessage(1001));
  await pOpen;
  check("B4c 迟到响应不回填阅读区", st().selectedThreadId === null && st().message === null && st().messageLoading === false);

  // B5 关闭/返回列表时在途请求作废
  resetWorld();
  await st().selectFolder(11);
  const slow2 = deferred<MessageView>();
  getMessageImpl = async () => slow2.promise;
  const pOpen2 = st().openThread(T1);
  st().closeMessage();
  check("B5a closeMessage 清空", st().selectedThreadId === null && st().messageLoading === false);
  slow2.resolve(mkMessage(1001));
  await pOpen2;
  check("B5b 关闭后迟到响应不回填", st().selectedThreadId === null && st().message === null);

  // B6 连续点击两封：旧慢请求不得覆盖新选择
  resetWorld();
  await st().selectFolder(14);
  const slowA = deferred<MessageView>();
  getMessageImpl = async (id: number) => (id === 1001 ? slowA.promise : mkMessage(id));
  const pA = st().openThread(T1);
  await st().openThread(T2);
  check("B6a 第二次点击展示 T2", st().selectedThreadId === 102 && st().message?.record.id === 1002);
  slowA.resolve(mkMessage(1001));
  await pA;
  check("B6b T1 迟到响应不覆盖 T2", st().selectedThreadId === 102 && st().message?.record.id === 1002);

  // B7 刷新：会话仍在保持；会话消失/行变化/列表空清空；残留详情清空
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  await st().loadThreads(true);
  check("B7a 刷新后会话仍在且详情匹配 → 保持", st().selectedThreadId === 101 && st().message?.record.id === 1001);
  lists[11] = [];
  await st().loadThreads(true);
  check("B7b 刷新后列表为空 → 清空", st().threads.length === 0 && st().selectedThreadId === null && st().message === null);
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  lists[11] = [{ ...T1, lastMessageId: 9999 } as ThreadSummaryDto];
  await st().loadThreads(true);
  check("B7c 刷新后行 lastMessageId 变化（旧详情不再对应）→ 清空", st().selectedThreadId === null && st().message === null);
  resetWorld();
  useStore.setState({ selectedThreadId: null, message: mkMessage(1001) } as never);
  await st().loadThreads(true);
  check("B7d 刷新时发现无选中但残留详情 → 清空", st().message === null);

  // B8 删除当前邮件（单封）/ 批量删除 / 标记删除
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  await st().deleteMessageById(1001, 0, "toast");
  check("B8a 单封删除当前邮件 → 清空", st().selectedThreadId === null && st().message === null && st().threads.length === 0);

  resetWorld();
  await st().selectFolder(14);
  await st().openThread(T1);
  useStore.setState({ multiSelectedIds: [101] } as never);
  await st().batchDeleteSelected();
  check("B8b 批量删除含当前邮件 → 清空", st().selectedThreadId === null && st().message === null);
  check("B8c 批量删除后 T2 仍在列表", st().threads.some((th) => th.threadId === 102));

  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  await st().markMessage(1001, 8, "toast");
  check("B8d 标记删除当前邮件 → 清空", st().selectedThreadId === null && st().message === null);

  // B9 删除非当前邮件不影响当前详情
  resetWorld();
  await st().selectFolder(14);
  await st().openThread(T2);
  await st().deleteMessageById(1001, 0, "toast");
  check("B9 删除其他邮件保留当前详情", st().selectedThreadId === 102 && st().message?.record.id === 1002);

  // B10 程序性/向导/热键 selectAccount 后侧栏展开行与选中账户一致
  resetWorld();
  await st().selectFolder(11);
  await st().openThread(T1);
  useStore.setState({ expandedAccountId: 1 } as never);
  await st().selectAccount(2);
  check("B10a 程序性 selectAccount(2) 后展开行=2 且阅读区空", st().expandedAccountId === 2 && st().selectedAccountId === 2 && st().selectedThreadId === null && st().message === null);
  await st().selectAccount(1);
  check("B10b 程序性切回 selectAccount(1) 后展开行=1", st().expandedAccountId === 1 && st().selectedAccountId === 1);

  // B11 toggleAccountExpanded 折叠/E2E：当前账号收起不重开；展开另一账号同步
  resetWorld();
  await st().toggleAccountExpanded(1);
  check("B11a 当前账号 toggle 收起后保持 null（不重开）", st().expandedAccountId === null && st().selectedAccountId === 1);
  await st().toggleAccountExpanded(2);
  check("B11b 展开另一账号后 expanded=selected=2", st().expandedAccountId === 2 && st().selectedAccountId === 2);
  // 边界：2 已展开但当前选中 1（多账户手风琴：A 展开时点 B 文件夹后仍保留 B 展开）
  // → 点已展开账户 B 仅收起 B（不改当前选中账户/文件夹，不重开）
  resetWorld();
  useStore.setState({ selectedAccountId: 1, expandedAccountId: 2, expandedAccountIds: [2] } as never);
  await st().toggleAccountExpanded(2);
  check("B11c 点已展开但未选中的账户：仅收起该账户、选中账户不变", st().selectedAccountId === 1 && st().expandedAccountId === null && st().expandedAccountIds.length === 0);

  // B12 多选进入/切换即清空阅读区（2026-12-26 项目负责人 反馈）——单选阅读保持正常
  resetWorld();
  await st().selectFolder(14);
  await st().openThread(T1);
  st().multiSelect(102, "toggle");
  check("B12a Ctrl 首次进入多选（先前选中 T1 为锚点）→ 多选 [101,102]、阅读区清空", st().multiSelectedIds.join(",") === "101,102" && st().shiftAnchor === 101 && st().selectedThreadId === null && st().message === null && st().messageLoading === false);
  st().clearMultiSelect();
  check("B12b 退出多选不恢复旧详情", st().selectedThreadId === null && st().message === null);
  await st().openThread(T2);
  check("B12c 单选阅读保持正常", st().selectedThreadId === 102 && st().message?.record.id === 1002);
  st().multiSelect(101, "range");
  check("B12d Shift 区间多选（先前选中 T2 为锚点）→ 阅读区清空、区间选中", st().multiSelectedIds.join(",") === "101,102" && st().shiftAnchor === 102 && st().selectedThreadId === null && st().message === null);
  st().multiSelect(102, "toggle");
  check("B12e Ctrl 切换（取消锚点 → 迁移到 101）仍保持阅读区清空", st().multiSelectedIds.join(",") === "101" && st().shiftAnchor === 101 && st().selectedThreadId === null && st().message === null);
  st().multiSelect(101, "toggle");
  check("B12f 取消最后一封多选后阅读区仍空（不显示旧详情）", st().multiSelectedIds.length === 0 && st().shiftAnchor === null && st().selectedThreadId === null && st().message === null);
  await st().openThread(T2);
  check("B12g 多选退出后单选点击恢复正常", st().selectedThreadId === 102 && st().shiftAnchor === 102 && st().message?.record.id === 1002);

  resetWorld();
  await st().selectFolder(14);
  const slowM = deferred<MessageView>();
  getMessageImpl = async () => slowM.promise;
  const pOpenM = st().openThread(T1);
  st().multiSelect(102, "toggle");
  check("B12h 在途打开期间进入多选（先前选中 T1 为锚点）→ 立即清空并作废", st().selectedThreadId === null && st().message === null && st().messageLoading === false && st().multiSelectedIds.join(",") === "101,102");
  slowM.resolve(mkMessage(1001));
  await pOpenM;
  check("B12i 进入多选后迟到详情不回填", st().selectedThreadId === null && st().message === null && st().messageLoading === false);

  resetWorld();
  await st().selectFolder(14);
  await st().openThread(T1);
  st().toggleMultiSelectAt(102, { orderedIds: [101, 102] });
  check("B12j toggleMultiSelectAt 包装同样清空阅读区（先前选中 T1 为锚点 → [101,102]）", st().multiSelectedIds.join(",") === "101,102" && st().shiftAnchor === 101 && st().selectedThreadId === null && st().message === null);
}

// ─────────────────────────── run ───────────────────────────
await runStoreScenarios();

console.log(results.join("\n"));
console.log(`READER-CLEAR-TEST=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
if (fail > 0) throw new Error(`READER-CLEAR-TEST FAIL pass=${pass} fail=${fail}`);
