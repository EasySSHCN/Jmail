// R-20261216-004 前端行为验证：文件夹映射缺陷修复
//   A. mUTF-7 显示解码（wire 名 → 可读名）
//   B. selectAccount 无 specialUse:inbox 时回退 remoteName 精确 INBOX（不是 folders[0]）
//   C. syncAccount 失败（编排上抛）后 finally 仍刷新 folders + threads
//   D. syncAllAccounts 失败（编排上抛）后 finally 仍刷新 folders + threads
// 桩形状对齐真实门面类型（FolderDto / ThreadSummaryDto / fmtError）。
import { useStore } from "../src/_store.verify";
import { calls, state } from "./stub";
import { decodeImapUtf7 } from "../src/components/format";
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
): FolderDto => ({
  id,
  accountId: ACCT,
  remoteName,
  displayName,
  specialUse,
  uidvalidity: 1,
  lastUid: 0,
  isSynced: true,
  parentId: null,
  isProtected: false,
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
  idxThreadsC > idxSyncC && st.threads.length === 1 && st.threads[0].threadId === 9,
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
  "D1 全账号 sync 编排失败后 listFolders 仍执行",
  idxSyncD >= 0 && idxFoldersD > idxSyncD && st.folders.length === fullFolders.length,
  JSON.stringify(calls.map((c) => c.fn)),
);
check(
  "D2 全账号 sync 失败后 threads 已刷新（threadId=11）",
  idxThreadsD > idxSyncD && st.threads.length === 1 && st.threads[0].threadId === 11,
  `threads=${st.threads.map((t) => t.threadId).join(",")}`,
);

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
