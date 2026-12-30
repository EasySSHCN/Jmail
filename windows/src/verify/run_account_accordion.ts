// 2026-12-27 相关改进 Windows 左账户列表多账户手风琴行为断言。
// 运行：scripts/verify-win-account-accordion.ps1（stage store.ts → ui_0821_stub → tsc → esbuild → node）。
// 不启动 exe/Tauri：驱动真实 store 的 toggleAccountExpanded/selectAccount/selectFolder，
// 断言多账户展开、各账户文件夹数据源隔离、文件夹归属/打开、未读计数不丢、拖拽校验仍按 accountId。
import { canDropOnFolder } from "../src/threadSelection";
import { api } from "./ui_0821_stub";
import { useStore } from "../src/_store.verify_account_accordion";
import type {
  AccountIndexEntry,
  FolderDto,
  MessageView,
  ThreadSummaryDto,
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
const flush = () => new Promise<void>((r) => setTimeout(r, 5));

const ACCOUNTS: AccountIndexEntry[] = [
  { id: 1, email: "a@test", displayName: "A", color: null, provider: "imap" },
  { id: 2, email: "b@test", displayName: "B", color: null, provider: "imap" },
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

const A_FOLDERS = [
  FOLDER(11, 1, "INBOX", "inbox"),
  FOLDER(12, 1, "Work", null),
  FOLDER(13, 1, "A-Sent", "sent"),
];
const B_FOLDERS = [
  FOLDER(21, 2, "INBOX", "inbox"),
  FOLDER(22, 2, "Projects", null),
];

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
  mkThread(101, 1, 1001, "A-inbox"),
  mkThread(102, 1, 1002, "A-work"),
  mkThread(201, 2, 2001, "B-inbox"),
  mkThread(202, 2, 2002, "B-projects"),
];
const FOLDER_OF: Record<number, number> = { 101: 11, 102: 12, 201: 21, 202: 22 };
const UNREAD: Record<number, Array<{ folderId: number; unread: number }>> = {
  1: [
    { folderId: 11, unread: 3 },
    { folderId: 12, unread: 1 },
  ],
  2: [
    { folderId: 21, unread: 5 },
    { folderId: 22, unread: 2 },
  ],
};

const realApi = api as unknown as {
  listFolders: (accountId: number) => Promise<FolderDto[]>;
  folderUnreadCounts: (accountId: number) => Promise<string>;
  listThreadsFlat: (accountId: number, folderId: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  listThreadsFlatCount: (accountId: number, folderId: number | null) => Promise<number>;
  searchThreadsFlat: (q: string, accountId: number | null, offset: number, limit: number) => Promise<ThreadSummaryDto[]>;
  searchThreadsFlatCount: (q: string, accountId: number | null) => Promise<number>;
  getMessage: (id: number) => Promise<MessageView>;
  setMessageFlags: (id: number, flags: number) => Promise<void>;
};

function installApi() {
  realApi.listFolders = async (aid: number) => (aid === 1 ? A_FOLDERS : aid === 2 ? B_FOLDERS : []);
  realApi.folderUnreadCounts = async (aid: number) => JSON.stringify(UNREAD[aid] ?? []);
  realApi.listThreadsFlat = async (aid: number, fid: number | null, offset: number, limit: number) => {
    const rows = THREADS.filter((t) => t.accountId === aid && (fid == null || FOLDER_OF[t.threadId] === fid));
    return rows.slice(offset, offset + limit);
  };
  realApi.listThreadsFlatCount = async (aid: number, fid: number | null) =>
    THREADS.filter((t) => t.accountId === aid && (fid == null || FOLDER_OF[t.threadId] === fid)).length;
  realApi.searchThreadsFlat = async () => [];
  realApi.searchThreadsFlatCount = async () => 0;
  realApi.getMessage = async (id: number) =>
    ({ record: { id, folderId: 11, accountId: 1, flags: 0 }, plainHtml: "", safeHtml: null, links: [] }) as unknown as MessageView;
  realApi.setMessageFlags = async () => undefined;
}

function resetWorld() {
  installApi();
  useStore.setState({
    accounts: ACCOUNTS,
    selectedAccountId: null,
    expandedAccountId: null,
    expandedAccountIds: [],
    accountFolders: {},
    folders: [],
    selectedFolderId: null,
    folderUnread: {},
    threads: [],
    threadsTotal: 0,
    threadsLoading: false,
    threadsDone: true,
    threadPage: 0,
    threadPerPage: 20,
    searchActive: false,
    searchQuery: "",
    threadGroupOn: false,
    markReadOnOpen: false,
    multiSelectedIds: [],
    shiftAnchor: null,
    selectedThreadId: null,
    message: null,
    messageLoading: false,
    rawView: false,
    newArrivedIds: [],
    readSet: {},
    err: null,
  } as never);
}
const st = () => useStore.getState();
const idsOf = (fs: FolderDto[]) => fs.map((f) => f.id);
const allOwnedBy = (fs: FolderDto[], aid: number) => fs.length > 0 && fs.every((f) => f.accountId === aid);

async function run() {
  // ① 点账户 1：展开 + 进入账号（旧有进入账户行为保持），只加载/展示账户 1 的文件夹
  resetWorld();
  await st().toggleAccountExpanded(1);
  await flush();
  check(
    "①a 点账户 1 → 展开集 [1]、选中账户 1、收件箱 11",
    eq(st().expandedAccountIds, [1]) && st().selectedAccountId === 1 && st().selectedFolderId === 11,
  );
  check(
    "①b accountFolders[1] 仅含账户 1 文件夹且 folders 同步",
    allOwnedBy(st().accountFolders[1] ?? [], 1) &&
      eq(idsOf(st().accountFolders[1] ?? []), [11, 12, 13]) &&
      eq(idsOf(st().folders), [11, 12, 13]),
  );

  // ② 再点账户 2：多账户同时展开；各账户文件夹数据源互不串号；未读计数两账户并存
  await st().toggleAccountExpanded(2);
  await flush();
  check(
    "②a 展开账户 2 后同时展开 [1,2]（多账户手风琴）",
    eq(st().expandedAccountIds, [1, 2]) && st().expandedAccountId === 2,
  );
  check(
    "②b 展开账户 2 后选中账户 2、收件箱 21；folders=账户 2 文件夹",
    st().selectedAccountId === 2 && st().selectedFolderId === 21 && eq(idsOf(st().folders), [21, 22]),
  );
  check(
    "②c 各账户文件夹归属隔离（[1] 仍全属 1 且未串入 B；[2] 全属 2）",
    allOwnedBy(st().accountFolders[1] ?? [], 1) &&
      eq(idsOf(st().accountFolders[1] ?? []), [11, 12, 13]) &&
      allOwnedBy(st().accountFolders[2] ?? [], 2) &&
      eq(idsOf(st().accountFolders[2] ?? []), [21, 22]),
  );
  check(
    "②d 未读投影合并：账户 1/2 文件夹徽章数据同时保留",
    st().folderUnread[11] === 3 &&
      st().folderUnread[12] === 1 &&
      st().folderUnread[21] === 5 &&
      st().folderUnread[22] === 2,
    JSON.stringify(st().folderUnread),
  );

  // ③ 再点已展开账户 2：只收起账户 2；账户 1 保持展开；选中账户不被收起改写
  await st().toggleAccountExpanded(2);
  check(
    "③ 再点账户 2 收起 → 展开集 [1]、选中仍 2、两账户缓存保留",
    eq(st().expandedAccountIds, [1]) &&
      st().expandedAccountId === 1 &&
      st().selectedAccountId === 2 &&
      eq(idsOf(st().accountFolders[1] ?? []), [11, 12, 13]) &&
      eq(idsOf(st().accountFolders[2] ?? []), [21, 22]),
  );

  // ④ 点账户 1 下的文件夹 11（当前选中账户是 2）→ 正确切到账户 1/文件夹 11，列表为账户 1 数据
  await st().selectFolder(11);
  await flush();
  check(
    "④a 点账户 1 文件夹 11：归属按 folder.accountId 切到账户 1、选中夹 11、folders=账户 1",
    st().selectedAccountId === 1 &&
      st().selectedFolderId === 11 &&
      eq(idsOf(st().folders), [11, 12, 13]) &&
      st().folders.find((f) => f.id === 11)?.accountId === 1,
  );
  check(
    "④b 打开账户 1 文件夹 11 列表只含该账户该夹会话",
    st().threads.length === 1 && st().threads[0]?.threadId === 101 && st().threads[0]?.accountId === 1,
  );

  // ⑤ 多账户展开下点账户 2 文件夹 22（当前选中 1）→ 切到账户 2/文件夹 22，展开集保留账户 1 并加入 2
  await st().toggleAccountExpanded(2);
  await flush();
  await st().selectFolder(22);
  await flush();
  check(
    "⑤a 点账户 2 文件夹 22：切到账户 2、选中夹 22、列表为账户 2/夹 22",
    st().selectedAccountId === 2 &&
      st().selectedFolderId === 22 &&
      eq(idsOf(st().folders), [21, 22]) &&
      st().threads.length === 1 &&
      st().threads[0]?.threadId === 202 &&
      st().threads[0]?.accountId === 2,
  );
  check(
    "⑤b 多账户展开集保留账户 1 且含账户 2（[1,2]）",
    st().expandedAccountIds.includes(1) && st().expandedAccountIds.includes(2),
  );
  check(
    "⑤c 未读投影仍同时保留两账户徽章",
    st().folderUnread[11] === 3 && st().folderUnread[21] === 5 && st().folderUnread[22] === 2,
    JSON.stringify(st().folderUnread),
  );

  // ⑥ 文件夹缓存归属正确 → 侧栏拖放目标 accountId/folder 校验仍成立（同账号允许、跨账号拒绝）
  const aTarget = (st().accountFolders[1] ?? []).find((f) => f.id === 12)!;
  const bTarget = (st().accountFolders[2] ?? []).find((f) => f.id === 21)!;
  const srcFromB = { accountIds: [2], folderIds: [22], remoteMissing: false };
  const same = canDropOnFolder(srcFromB, {
    id: bTarget.id,
    accountId: bTarget.accountId,
    remoteName: bTarget.remoteName,
    isSelectable: bTarget.isSelectable,
  });
  const cross = canDropOnFolder(srcFromB, {
    id: aTarget.id,
    accountId: aTarget.accountId,
    remoteName: aTarget.remoteName,
    isSelectable: aTarget.isSelectable,
  });
  check(
    "⑥a 目标文件夹来自各自账户缓存且 accountId 正确（A=1 / B=2）",
    aTarget.accountId === 1 && bTarget.accountId === 2 && st().folders.every((f) => f.accountId === 2),
  );
  check(
    "⑥b 拖放校验：同账号目标允许、跨账号目标仍拒绝（契约未变，目标 accountId 取真实归属）",
    same.allowed === true && cross.allowed === false && cross.denyReason === "cross-account",
    JSON.stringify({ same, cross }),
  );

  // ⑦ 程序性 selectAccount 保留其它已展开账户；账户切换后未读合并仍成立
  resetWorld();
  await st().toggleAccountExpanded(1);
  await flush();
  await st().toggleAccountExpanded(2);
  await flush();
  await st().selectAccount(1);
  await flush();
  check(
    "⑦ selectAccount(1) 保留已展开的账户 2（展开集含 1 与 2，最近展开镜像=1）",
    st().expandedAccountIds.includes(1) &&
      st().expandedAccountIds.includes(2) &&
      st().expandedAccountId === 1 &&
      st().selectedAccountId === 1,
  );

  console.log(results.join("\n"));
  console.log(`ACCOUNT-ACCORDION-TEST=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
  if (fail > 0 || pass === 0) throw new Error(`ACCOUNT-ACCORDION-TEST FAIL pass=${pass} fail=${fail}`);
}

void run().catch((e) => {
  console.log(results.join("\n"));
  console.log(`ACCOUNT-ACCORDION-TEST=FAIL pass=${pass} fail=${fail}`);
  throw e;
});
