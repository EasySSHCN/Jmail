// P0 2026-12-22（相关改进）：0.8.22 移动链三路径行为验证。
// 被测 = 真实 store.ts（脚本替换 api/event import 为 move_ctx_stub）+ 类型对齐桩。
// 路径：① 单封右键转移到（未打开态，moveAskThreadId 优先）② 多选「转移所选」
// ③ 拖拽批量（moveThreadsTo 单次批量 IPC）。
import { useStore } from "../src/_store.verify_move_ctx";
import { calls, state, failures } from "./move_ctx_stub";
import { buildDragPayload, parseDragPayload, resolveDragIds } from "../src/threadSelection";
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

// App.tsx 渲染门（P0 修复后形态，与源文件逐字对应——ps1 另做静态断言防漂移）
const moveGate = (st: ReturnType<typeof useStore.getState>) =>
  st.moveAsk && (st.message != null || st.multiSelectedIds.length > 0 || st.moveAskThreadId != null) && st.folders.length > 0;

function reset(opts: {
  threads: ThreadSummaryDto[];
  multi?: number[];
  anchor?: number | null;
  message?: MessageView | null;
  selectedThreadId?: number | null;
}) {
  calls.length = 0;
  for (const k of Object.keys(failures)) delete failures[Number(k)];
  state.threads = opts.threads;
  state.folders = folders;
  state.listMessages = [];
  state.foldersUnread = "[]";
  useStore.setState({
    selectedAccountId: 1,
    selectedFolderId: 10,
    folders,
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
    err: null,
    moveAsk: false,
    moveAskMode: "move",
    moveAskThreadId: null,
    dropAskTarget: null,
    readSet: {},
    folderUnread: {},
  });
}

const fnCalls = (fn: string) => calls.filter((c) => c.fn === fn);

// ── ① 单封右键「转移到」（未打开态）──────────────────────────────────────────
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B")];
  reset({ threads: all, multi: [], message: null, selectedThreadId: null });
  useStore.getState().setMoveAsk(true, "move", 2);
  const st = useStore.getState();
  check("①a setMoveAsk 透传所指行 threadId", st.moveAsk === true && st.moveAskThreadId === 2 && st.moveAskMode === "move");
  check("①b 渲染门放行未打开态（message=null 多选=0 右键行在位）", moveGate(st), `msg=${st.message} multi=${st.multiSelectedIds.length}`);
  await useStore.getState().runMoveAsk(20);
  const st2 = useStore.getState();
  const mm = fnCalls("moveMessagesLocalFirst");
  check(
    "①c runMoveAsk 右键所指行优先：本地先行(所指行 lastMessageId, 目标)",
    mm.length === 1 &&
      JSON.stringify(mm[0]?.args?.[0]?.messageIds) === "[102]" &&
      mm[0]?.args?.[0]?.targetFolderId === 20 &&
      fnCalls("moveMessage").length === 0,
    JSON.stringify(mm.map((c) => c.args)),
  );
  check("①d 成功后 toast=folder.moved", st2.toast === "folder.moved", String(st2.toast));
  check("①e 对话框态复位（moveAsk/moveAskThreadId 清空）", st2.moveAsk === false && st2.moveAskThreadId === null);
  check("①f 列表刷新走 listThreadsFlat（平铺默认路径）", calls.some((c) => c.fn === "listThreadsFlat"));
}
// ①g 右键所指行 > 多选集 > 打开件（优先级）
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B")];
  reset({ threads: all, multi: [1], message: msgView(101), selectedThreadId: 1 });
  useStore.getState().setMoveAsk(true, "move", 2);
  await useStore.getState().runMoveAsk(20);
  const mm = fnCalls("moveMessagesLocalFirst");
  check(
    "①g 右键所指行优先于多选集与打开件（只移所指行）",
    mm.length === 1 && JSON.stringify(mm[0]?.args?.[0]?.messageIds) === "[102]",
    JSON.stringify(mm.map((c) => c.args)),
  );
}
// ①h copy 模式走 copyMessage
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B")];
  reset({ threads: all, multi: [], message: null, selectedThreadId: null });
  useStore.getState().setMoveAsk(true, "copy", 2);
  await useStore.getState().runMoveAsk(20);
  check("①h copy 模式右键所指行走 copyMessage", fnCalls("copyMessage").length === 1 && fnCalls("copyMessage")[0]?.args?.[0] === 102 && fnCalls("moveMessage").length === 0);
}
// ①i 右键行已不可见（prune）：目标找不到 → 不发调用、对话框关闭
{
  reset({ threads: [thread(1, 101, "A")], multi: [], message: null, selectedThreadId: null });
  useStore.getState().setMoveAsk(true, "move", 99);
  await useStore.getState().runMoveAsk(20);
  const st = useStore.getState();
  check("①i 所指行不可见：0 调用 + 对话框复位", fnCalls("moveMessagesLocalFirst").length === 0 && fnCalls("moveMessage").length === 0 && st.moveAsk === false && st.moveAskThreadId === null);
}

// ①j P0 v5：多选集 >1 时集合优先——右键所指行不再收窄成单条（项目负责人 v4-r2 实测根因）
{
  const all = [
    thread(1, 101, "A"),
    thread(2, 102, "B"),
    thread(3, 103, "C"),
    thread(4, 104, "D"),
  ];
  reset({ threads: all, multi: [1, 2, 3, 4], message: null, selectedThreadId: null });
  // 右键落在多选集中的一行（自然手势）：仍必须整批 4 条
  useStore.getState().setMoveAsk(true, "move", 2);
  await useStore.getState().runMoveAsk(20);
  const mm = fnCalls("moveMessagesLocalFirst");
  check(
    "①j 多选4封+右键所指行：单次本地先行批量含 4 条（所指行不收窄）",
    mm.length === 1 && JSON.stringify(mm[0]?.args?.[0]?.messageIds) === JSON.stringify([101, 102, 103, 104]),
    JSON.stringify(mm.map((c) => c.args)),
  );
  const st = useStore.getState();
  check("①j2 全部成功 → toast=folder.moved + 选中清空", st.toast === "folder.moved" && st.multiSelectedIds.length === 0, String(st.toast));
}
// ①k 多选 4 封 + 多选集含右键行但右键行不可见（prune 后缺失）：仍按集合发其余可见行
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B"), thread(3, 103, "C")];
  reset({ threads: all, multi: [1, 2, 3, 99], message: null, selectedThreadId: null });
  useStore.getState().setMoveAsk(true, "move", 99);
  await useStore.getState().runMoveAsk(20);
  const mm = fnCalls("moveMessagesLocalFirst");
  check(
    "①k 多选含不可见行：只发可见 3 条（99 无 lastMessageId 被滤除）",
    mm.length === 1 && JSON.stringify(mm[0]?.args?.[0]?.messageIds) === JSON.stringify([101, 102, 103]),
    JSON.stringify(mm.map((c) => c.args)),
  );
}

// ── ② 多选「转移所选」─────────────────────────────────────────────────────────
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B")];
  reset({ threads: all, multi: [1, 2], message: msgView(101), selectedThreadId: 1 });
  useStore.getState().setMoveAsk(true, "move");
  let st = useStore.getState();
  check("②a 多选态渲染门放行（无右键行）", st.moveAskThreadId === null && moveGate(st));
  failures[102] = new Error("boom");
  await useStore.getState().runMoveAsk(20);
  st = useStore.getState();
  const mm = fnCalls("moveMessagesLocalFirst");
  check("②b 单次本地先行批量（N=2，不再逐封 moveMessage）", mm.length === 1, `n=${mm.length}`);
  check(
    "②c 各 mid=所选行 lastMessageId + 目标夹",
    JSON.stringify(mm[0]?.args?.[0]?.messageIds) === JSON.stringify([101, 102]) &&
      mm[0]?.args?.[0]?.targetFolderId === 20 &&
      fnCalls("moveMessage").length === 0,
    JSON.stringify(mm.map((c) => c.args)),
  );
  check("②d 受理期失败（全有或全无）：选中全部保留", JSON.stringify(st.multiSelectedIds) === JSON.stringify([1, 2]), JSON.stringify(st.multiSelectedIds));
  check(
    "②e 受理期失败 toast=folder.movePartialDetail（携 err）",
    st.toast === "folder.movePartialDetail" && String(st.toastVars?.err ?? "").includes("boom"),
    `${String(st.toast)} / ${String(st.toastVars?.err)}`,
  );
}

// ── ③ 拖拽批量（moveThreadsTo 单次批量 IPC）──────────────────────────────────
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B"), thread(3, 103, "C")];
  reset({ threads: all, multi: [1, 2], anchor: 1, message: msgView(101), selectedThreadId: 1 });
  await useStore.getState().moveThreadsTo([1, 2], 20);
  const st = useStore.getState();
  const mb = fnCalls("moveMessagesLocalFirst");
  check("③a 拖拽批量=单次本地先行 IPC（非逐封）", mb.length === 1, `n=${mb.length}`);
  check(
    "③b 批量参数=所选 lastMessageId 集 + 目标夹",
    JSON.stringify(mb[0]?.args?.[0]?.messageIds) === JSON.stringify([101, 102]) && mb[0]?.args?.[0]?.targetFolderId === 20,
    JSON.stringify(mb[0]?.args),
  );
  check("③c 成功后多选清空", st.multiSelectedIds.length === 0 && st.shiftAnchor === null);
  check("③d 成功后 toast=toast.moveDone", st.toast === "toast.moveDone", String(st.toast));
  check("③e 打开件在成功集 → 详情关闭", st.message === null && st.selectedThreadId === null);
}

// ── ④ 渲染门回归（未打开+无多选+无右键行 → 不渲染；moveAsk=false 不渲染）─────
{
  reset({ threads: [thread(1, 101, "A")], multi: [], message: null, selectedThreadId: null });
  const st = useStore.getState();
  check("④a moveAsk=false 门关", moveGate(st) === false);
  useStore.setState({ moveAsk: true });
  check("④b 未打开+无多选+无右键行 → 门仍关（防误弹）", moveGate(useStore.getState()) === false);
  useStore.setState({ moveAsk: false, moveAskThreadId: null, message: msgView(101), selectedThreadId: 1 });
  useStore.getState().setMoveAsk(true, "move");
  check("④c 打开件态门开（旧行为保持）", moveGate(useStore.getState()) === true);
}

// ── ⑤ 拖拽 payload 往返（dragstart→dataTransfer→drop 解析同语义）─────────────
{
  // 纯函数往返：buildDragPayload(dragstart) → parseDragPayload(drop) 恒等还原
  const ids = [1, 2, 3, 4];
  const payload = buildDragPayload(ids);
  const back = parseDragPayload(payload);
  check("⑤a payload 往返恒等（JSON {v:1,threadIds}）", JSON.stringify(back) === JSON.stringify(ids), payload);
  check("⑤b payload 去重保序", JSON.stringify(parseDragPayload(buildDragPayload([2, 2, 1]))) === JSON.stringify([2, 1]));
  check("⑤c 旧格式兼容（纯数字串）", JSON.stringify(parseDragPayload("42")) === JSON.stringify([42]));
  check("⑤d 非法/空/未知版本 → 空数组（不抛错）", parseDragPayload("") .length === 0 && parseDragPayload("not json").length === 0 && parseDragPayload(JSON.stringify({ v: 2, threadIds: [1] })).length === 0);
  // resolveDragIds：拖拽行在选中集 → 全部选中；否则单条
  const visible = [1, 2, 3, 4];
  check("⑤e 拖拽选中行→全部选中", JSON.stringify(resolveDragIds([1, 3], 3, visible)) === JSON.stringify([1, 3]));
  check("⑤f 拖拽未选中行→单条", JSON.stringify(resolveDragIds([1, 3], 2, visible)) === JSON.stringify([2]));
}
// ⑤g 拖拽单条（未选中行）→ 单次批量 IPC 只含 1 条
{
  const all = [thread(1, 101, "A"), thread(2, 102, "B")];
  reset({ threads: all, multi: [], message: null, selectedThreadId: null });
  await useStore.getState().moveThreadsTo([2], 20);
  const mb = fnCalls("moveMessagesLocalFirst");
  check(
    "⑤g 单条拖拽：单次本地先行只含该行 lastMessageId",
    mb.length === 1 &&
      JSON.stringify(mb[0]?.args?.[0]?.messageIds) === JSON.stringify([102]) &&
      mb[0]?.args?.[0]?.targetFolderId === 20,
    JSON.stringify(mb[0]?.args),
  );
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
