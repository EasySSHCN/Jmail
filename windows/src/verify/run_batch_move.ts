// Windows 0.8.21（相关改进）批量 move store 行为验证。
// 被测 = 真实 store.ts（脚本替换 api/event import 为 batch_move_stub）+ 类型对齐桩。
import { useStore } from "../src/_store.verify_batch_move";
import { calls, state } from "./batch_move_stub";
import type { FolderDto, MessageView, ThreadSummaryDto } from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

const folder = (id: number, remoteName: string): FolderDto => ({
  id,
  accountId: 1,
  remoteName,
  displayName: remoteName,
  specialUse: null,
  uidvalidity: 1,
  lastUid: 0,
  isSynced: true,
  parentId: null,
  isProtected: false,
  delimiter: "/",
  isSelectable: true,
  isNoInferiors: false,
});

const thread = (tid: number, mid: number, subject: string): ThreadSummaryDto => ({
  threadId: tid,
  accountId: 1,
  lastMessageId: mid,
  subject,
  fromText: "a@test",
  snippet: "s",
  lastAt: mid,
  unreadCount: 0,
  messageCount: 1,
  isPinned: false,
  isMuted: false,
  flags: 0,
  hasAttachments: false,
  totalSize: 10,
});

const msgView = (id: number, folderId = 10): MessageView => ({
  record: {
    id,
    accountId: 1,
    folderId,
    uid: id,
    messageIdHeader: `<${id}@test>`,
    subject: `S${id}`,
    fromText: "a@test",
    recipients: "me@test",
    snippet: "s",
    bodyText: "body",
    flags: 0,
    hasAttachments: false,
    fetchState: "full",
    sentAt: null,
    receivedAt: id,
    orphaned: false,
    riskFlags: 0,
    isEncrypted: false,
    pgpSignatureState: null,
    pgpLocked: false,
    totalSize: 10,
    attachments: [],
  },
  plainHtml: "<p>body</p>",
  safeHtml: null,
  links: [],
});

const folders = [folder(10, "INBOX"), folder(20, "Archive")];

function reset(opts: {
  threads: ThreadSummaryDto[];
  multi?: number[];
  anchor?: number | null;
  message?: MessageView | null;
  selectedThreadId?: number | null;
  listMessages?: Array<{ id: number; subject: string | null; flags?: number }>;
}) {
  calls.length = 0;
  state.threads = opts.threads;
  state.folders = folders;
  state.listMessages = opts.listMessages ?? [];
  state.foldersUnread = "[]";
  state.moveHandler = null;
  useStore.setState({
    crossCopyAsk: null,
    winMoveHandledBatchIds: [],
    selectedAccountId: 1,
    selectedFolderId: 10,
    folders,
    // 2026-12-27 测试同步：会话聚合开关默认 false（store 初始值）→ loadThreads 走 listThreadsFlat 门面。
    // 显式固定，避免用例间继承导致口径漂移。
    threadGroupOn: false,
    searchActive: false,
    searchQuery: "",
    threads: opts.threads,
    threadsTotal: opts.threads.length,
    threadsLoading: false,
    threadsDone: true,
    threadPage: 0,
    threadPerPage: 50,
    multiSelectedIds: opts.multi ?? [],
    shiftAnchor: opts.anchor ?? null,
    message: opts.message ?? null,
    selectedThreadId: opts.selectedThreadId ?? null,
    messageLoading: false,
    toast: null,
    toastVars: null,
    err: null,
    moveAsk: false,
    moveAskMode: "move",
    dropAskTarget: null,
    readSet: {},
    folderUnread: {},
  });
}

const moveCalls = () => calls.filter((c) => c.fn === "moveMessagesLocalFirst");

// ── ① 全成：单次批量调用（所见即所移）+ 成功项移除/清选/关详情（在成功集）──────
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B"), thread(3, 103, "C")];
  reset({
    threads: all,
    multi: [1, 2],
    anchor: 1,
    message: msgView(101),
    selectedThreadId: 1,
    listMessages: [
      { id: 101, subject: "A" },
      { id: 102, subject: "B" },
      { id: 103, subject: "C" },
    ],
  });
  state.moveHandler = async (input) => {
    state.threads = all.filter((t) => !input.messageIds.includes(t.lastMessageId));
    return { batchId: "b-1", moved: [...input.messageIds], alreadyInTarget: [] };
  };
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  const mc = moveCalls();
  check("①a 单次批量调用（非逐条 loop）", mc.length === 1, `calls=${mc.length}`);
  check(
    "①b 批量参数=当前夹 subject 定位的消息 id + 目标夹",
    JSON.stringify(mc[0]?.args?.[0]?.messageIds) === JSON.stringify([101, 102]) &&
      mc[0]?.args?.[0]?.targetFolderId === 20,
    JSON.stringify(mc[0]?.args),
  );
  check(
    "①b2 每次用户操作带 requestId（幂等键）且不走旧 moveMessages",
    typeof mc[0]?.args?.[0]?.requestId === "string" &&
      mc[0].args[0].requestId.length > 0 &&
      !calls.some((c) => c.fn === "moveMessages"),
  );
  check("①c 成功后列表刷新为剩余 thread", st.threads.length === 1 && st.threads[0].threadId === 3 && st.threadsTotal === 1);
  check("①d 成功后多选清空（含锚点）", st.multiSelectedIds.length === 0 && st.shiftAnchor === null);
  check("①e 当前打开详情在成功集 → 关闭", st.message === null && st.selectedThreadId === null);
  check("①f 全成 toast=toast.moveDone", st.toast === "toast.moveDone", String(st.toast));
  // 2026-12-27 测试同步：默认 threadGroupOn=false（平铺口径 相关改进）⇒ 刷新走 listThreadsFlat/FlatCount。
  // 补一条聚合口径（threadGroupOn=true）反向断言，两种口径都锁，非降门槛。
  check(
    "①g 刷新走 listThreadsFlat（threadGroupOn=false 默认平铺口径）",
    calls.some((c) => c.fn === "listThreadsFlat") && calls.some((c) => c.fn === "listThreadsFlatCount"),
  );
  check("①h 刷新不报错", st.err === null);
  calls.length = 0;
  useStore.setState({ threadGroupOn: true });
  await useStore.getState().loadThreads(true);
  const stG = useStore.getState();
  check(
    "①g2 threadGroupOn=true 聚合口径刷新走 listThreads/listThreadsCount（互斥不串门）",
    calls.some((c) => c.fn === "listThreads") &&
      calls.some((c) => c.fn === "listThreadsCount") &&
      !calls.some((c) => c.fn.startsWith("listThreadsFlat")) &&
      stG.err === null,
    JSON.stringify(calls.filter((c) => c.fn.startsWith("listThreads")).map((c) => c.fn)),
  );
  useStore.setState({ threadGroupOn: false });
}

// ── ② 部分失败：失败项保留选中 + toast.movePartial；详情仅当在成功集才关 ──────
{
  const t1 = thread(1, 201, "A");
  const t2 = thread(2, 202, "B");
  reset({
    threads: [t1, t2],
    multi: [1, 2],
    anchor: 1,
    message: msgView(202),
    selectedThreadId: 2,
    listMessages: [
      { id: 201, subject: "A" },
      { id: 202, subject: "B" },
    ],
  });
  state.moveHandler = async () => {
    state.threads = [t2];
    // 2026-12-27 相关改进：受理回执可只覆盖部分 id（正常契约全迁；此处锁防御分支）
    return { batchId: "b-2", moved: [201], alreadyInTarget: [] };
  };
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  check("②a 失败项保留选中（成功项移除）", JSON.stringify(st.multiSelectedIds) === JSON.stringify([2]), JSON.stringify(st.multiSelectedIds));
  check(
    "②b 受理回执未覆盖项 → toast.movePartialDetail",
    st.toast === "toast.movePartialDetail",
    `${String(st.toast)} / ${String(st.toastVars?.err)}`,
  );
  check("②c 当前详情=失败项 → 保持（不悬挂误关）", st.message?.record.id === 202 && st.selectedThreadId === 2);
  check("②d 列表刷新保留失败 thread", st.threads.length === 1 && st.threads[0].threadId === 2);
}
{
  const t1 = thread(1, 211, "A");
  const t2 = thread(2, 212, "B");
  reset({
    threads: [t1, t2],
    multi: [1, 2],
    anchor: 1,
    message: msgView(211),
    selectedThreadId: 1,
    listMessages: [
      { id: 211, subject: "A" },
      { id: 212, subject: "B" },
    ],
  });
  state.moveHandler = async () => {
    state.threads = [t2];
    return { batchId: "b-3", moved: [211], alreadyInTarget: [] };
  };
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  check("②e 部分受理但当前详情在成功集 → 关闭", st.message === null && st.selectedThreadId === null);
  check("②f 失败项仍保留选中", JSON.stringify(st.multiSelectedIds) === JSON.stringify([2]));
  check(
    "②g 部分受理 toast=toast.movePartialDetail",
    st.toast === "toast.movePartialDetail",
    `${String(st.toast)} / ${String(st.toastVars?.err)}`,
  );
  check("②h 锚点不在保留选中集 → 置空", st.shiftAnchor === null, String(st.shiftAnchor));
}

// ── ③ 整批 reject（离线/IPC 失败）：不丢选中、不关详情、toast.moveFailed ────
{
  const t1 = thread(1, 221, "A");
  const t2 = thread(2, 222, "B");
  reset({
    threads: [t1, t2],
    multi: [1, 2],
    anchor: 1,
    message: msgView(222),
    selectedThreadId: 2,
    listMessages: [
      { id: 221, subject: "A" },
      { id: 222, subject: "B" },
    ],
  });
  state.moveHandler = async () => {
    throw new Error("offline");
  };
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  check("③a 整批 reject：调用一次批量", moveCalls().length === 1);
  check("③b 整批 reject：选中全部保留", JSON.stringify(st.multiSelectedIds) === JSON.stringify([1, 2]));
  check("③c 整批 reject：详情保持", st.message?.record.id === 222 && st.selectedThreadId === 2);
  // 2026-12-27 测试同步：整批 reject（吞错点 C）当前契约 = toast.movePartialDetail + IPC 异常文本透传。
  check(
    "③d 整批 reject：toast=toast.movePartialDetail 且 err 透传 IPC 错误",
    st.toast === "toast.movePartialDetail" && (st.toastVars?.err ?? "").includes("offline"),
    `${String(st.toast)} / ${String(st.toastVars?.err)}`,
  );
  check("③e 整批 reject：列表未被伪刷新", st.threads.length === 2);
  check("③f 整批 reject：不写 moveDone/Partial", st.toast !== "toast.moveDone" && st.toast !== "toast.movePartial");
}

// ── ④ 全部失败（res 返回 failed 全量）────────────────────────────────────────
{
  const t1 = thread(1, 231, "A");
  const t2 = thread(2, 232, "B");
  reset({
    threads: [t1, t2],
    multi: [1, 2],
    message: msgView(231),
    selectedThreadId: 1,
    listMessages: [
      { id: 231, subject: "A" },
      { id: 232, subject: "B" },
    ],
  });
  state.moveHandler = async () => ({ batchId: "b-4", moved: [], alreadyInTarget: [] });
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  check("④a 全失败：选中保留", JSON.stringify(st.multiSelectedIds) === JSON.stringify([1, 2]));
  check(
    "④b 受理回执全空：toast=toast.movePartialDetail",
    st.toast === "toast.movePartialDetail",
    `${String(st.toast)} / ${String(st.toastVars?.err)}`,
  );
  check("④c 全失败：详情保持", st.message?.record.id === 231);
}

// ── ⑤ 所见即所移：当前夹按 subject 等值定位（不是 lastMessageId）─────────────
{
  const th = thread(1, 999, "Same");
  reset({
    threads: [th],
    multi: [1],
    listMessages: [
      { id: 301, subject: "Same" },
      { id: 302, subject: "Same" },
    ],
  });
  state.moveHandler = async (input) => ({ batchId: "b-5", moved: [...input.messageIds], alreadyInTarget: [] });
  await useStore.getState().moveThreadsTo([1], 20);
  const arg = moveCalls()[0]?.args?.[0]?.messageIds;
  check("⑤ subject 等值定位当前夹消息（非 lastMessageId）", JSON.stringify(arg) === JSON.stringify([301, 302]), JSON.stringify(arg));
}

// ── ⑥ 选中 prune / 切夹·搜索·账号清空 ───────────────────────────────────────
{
  const t1 = thread(1, 401, "A");
  const t2 = thread(2, 402, "B");
  reset({ threads: [t1, t2], multi: [1, 2], anchor: 2, listMessages: [] });
  state.threads = [t1];
  await useStore.getState().loadThreads(true);
  let st = useStore.getState();
  check("⑥a loadThreads 后 prune 不可见选中", JSON.stringify(st.multiSelectedIds) === JSON.stringify([1]), JSON.stringify(st.multiSelectedIds));
  check("⑥b prune 后锚点不可见 → 清空", st.shiftAnchor === null, String(st.shiftAnchor));

  state.threads = [t1, t2];
  useStore.setState({ multiSelectedIds: [1, 2], shiftAnchor: 1 });
  await useStore.getState().setSearch("abc");
  st = useStore.getState();
  check("⑥c setSearch 清空多选与锚点", st.multiSelectedIds.length === 0 && st.shiftAnchor === null && st.searchActive === true);

  useStore.setState({ multiSelectedIds: [1, 2], shiftAnchor: 1 });
  await useStore.getState().setSearch("");
  await useStore.getState().selectFolder(20);
  st = useStore.getState();
  check("⑥d selectFolder 清空多选与锚点", st.multiSelectedIds.length === 0 && st.shiftAnchor === null && st.selectedFolderId === 20);

  useStore.setState({ multiSelectedIds: [1, 2], shiftAnchor: 1 });
  await useStore.getState().selectAccount(1);
  st = useStore.getState();
  check("⑥e selectAccount 清空多选与锚点", st.multiSelectedIds.length === 0 && st.shiftAnchor === null);

  useStore.setState({ multiSelectedIds: [1, 2], shiftAnchor: 1 });
  await useStore.getState().setThreadPage(0);
  st = useStore.getState();
  check("⑥f 翻页清空多选与锚点", st.multiSelectedIds.length === 0 && st.shiftAnchor === null);
}

// ── ⑦ toggleMultiSelectAt（Ctrl toggle / Shift range）与 clearMultiSelect ────
{
  const all = [thread(1, 501, "A"), thread(2, 502, "B"), thread(3, 503, "C")];
  reset({ threads: all, multi: [], anchor: null });
  const s = () => useStore.getState();
  s().toggleMultiSelectAt(2, { ctrl: true });
  check("⑦a Ctrl 点选加入 + 锚点=目标", JSON.stringify(s().multiSelectedIds) === "[2]" && s().shiftAnchor === 2);
  s().toggleMultiSelectAt(1, { ctrl: true });
  check("⑦b Ctrl 继续追加保序 + 锚点保持第一项（2）", JSON.stringify(s().multiSelectedIds) === "[2,1]" && s().shiftAnchor === 2);
  s().toggleMultiSelectAt(2, { ctrl: true });
  check("⑦c Ctrl 取消锚点 → 选中 [1]、锚点迁移到剩余第一项 1", JSON.stringify(s().multiSelectedIds) === "[1]" && s().shiftAnchor === 1);
  s().toggleMultiSelectAt(3, { shift: true, orderedIds: [1, 2, 3] });
  check(
    "⑦d Shift 区间=锚点..目标（锚点保持）",
    JSON.stringify(s().multiSelectedIds) === "[1,2,3]" && s().shiftAnchor === 1,
    JSON.stringify(s().multiSelectedIds),
  );
  useStore.setState({ message: msgView(503), selectedThreadId: 3, multiSelectedIds: [1, 2, 3], shiftAnchor: 1 });
  s().clearMultiSelect();
  check(
    "⑦e clearMultiSelect 只清多选/锚点，不清详情",
    s().multiSelectedIds.length === 0 && s().shiftAnchor === null && s().message?.record.id === 503,
  );
}

// ── ⑧ 不存在的 thread：无消息可移 → 不发批量、toast.moveFailed ────────────────
{
  const t1 = thread(1, 601, "A");
  reset({ threads: [t1], multi: [42], message: msgView(601), selectedThreadId: 1 });
  await useStore.getState().moveThreadsTo([42], 20);
  const st = useStore.getState();
  check("⑧ 不可见 thread 不发本地先行移动调用", moveCalls().length === 0);
  check("⑧b toast=toast.moveFailed 且详情保持", st.toast === "toast.moveFailed" && st.message?.record.id === 601);
  check("⑧c 原选中不被误加", JSON.stringify(st.multiSelectedIds) === JSON.stringify([42]));
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
