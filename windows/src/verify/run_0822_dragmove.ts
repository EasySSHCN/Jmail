// 0.8.22 相关改进 补齐验证 —— 拖拽判定 vs 列宽把手命中区分 / 多选选择集 / 批量 move 请求构造。
// 被测 = 真实源码：threadSelection.ts / layoutSplit.ts / ThreadList.tsx / Sidebar.tsx / styles.css（源串核对）
//      + 真实 store.ts（经 ps1 替换 api/event import 为 ui_0821_stub 后的 _store.verify_0822）。
// 运行编排见 scripts/verify-win-0822-dragmove.ps1（tsc 主工程 → verify 单独 tsc → esbuild → node）。
// 真操作（拖拽→drop→IMAP 远端生效）留给 测试通道 窗：verify-win-0822-dragmove.ps1 的判据清单段。
// @ts-ignore 工作区无 @types/node；esbuild 打包时解析 node 内置模块
import { readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import type { ThreadSummaryDto } from "../src/api/types";
import {
  THREAD_DIVIDER_HIT_HALF_PX,
  buildDragPayload,
  classifyListPressHit,
  parseDragPayload,
  rangeSelection,
  resolveDragIds,
  toggleSelection,
} from "../src/threadSelection";
import { threadColumnLayout, threadDividerAnchors, type ThreadColWidths } from "../src/layoutSplit";
import { useStore } from "../src/_store.verify_0822";
import { api } from "./ui_0821_stub";

declare const process: { argv: string[]; exit(code: number): never };

const ROOT = process.argv[2] ?? "";
if (!ROOT) {
  console.log("VERIFY-RESULT=FAIL pass=0 fail=1 reason=missing-root-arg");
  process.exit(1);
}
const SRC = join(ROOT, "windows", "src", "src");
const readSrc = (rel: string): string => readFileSync(join(SRC, rel), "utf8");

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  if (ok) pass++;
  else fail++;
};

// ── ① 把手 vs 行拖拽命中区分（几何纯函数，锚定真实 layoutSplit 几何） ─────────
const W: ThreadColWidths = { from: 200, time: 90, size: 80 };
const paneW = 900;
const anchors = threadDividerAnchors(false, W);
// from 线为 left 锚（=中线绝对 x）；time/size 线为 right 锚 → 绝对中线 = paneW - right
const centers = [anchors.fromLeft, paneW - anchors.timeRight, paneW - anchors.sizeRight];
check("①a 三条分隔线中线均落在 pane 内", centers.every((c) => c > 0 && c < paneW));
check(
  "①b 把手带内（±3px）判 divider",
  centers.every((c) => classifyListPressHit(c, centers) === "divider") &&
    centers.every((c) => classifyListPressHit(c - THREAD_DIVIDER_HIT_HALF_PX, centers) === "divider") &&
    centers.every((c) => classifyListPressHit(c + THREAD_DIVIDER_HIT_HALF_PX, centers) === "divider"),
);
check(
  "①c 把手带外判 row（±4px 与任意中间位置）",
  centers.every((c) => classifyListPressHit(c - (THREAD_DIVIDER_HIT_HALF_PX + 1), centers) === "row") &&
    centers.every((c) => classifyListPressHit(c + (THREAD_DIVIDER_HIT_HALF_PX + 1), centers) === "row") &&
    classifyListPressHit(centers[0]! + 100, centers) === "row",
);
check(
  "①d 未渲染线（null）/非法 x 一律 row（不误伤）",
  classifyListPressHit(centers[0]!, [null, null, null]) === "row" &&
    classifyListPressHit(NaN, centers) === "row",
);
// 事件层接线核对：divider 拦截 mousedown（preventDefault+stopPropagation），行 dragstart 不从把手发起
const tlSrc = readSrc("components/ThreadList.tsx");
check(
  "①e ThreadList 把手 mousedown preventDefault+stopPropagation（dragstart 不触发）",
  tlSrc.includes("const dragBoundary = (col: ThreadBoundary) => (e: React.MouseEvent) => {") &&
    /dragBoundary[\s\S]{0,400}e\.preventDefault\(\);\s*\n\s*e\.stopPropagation\(\);/.test(tlSrc),
);
check("①f ThreadList 行 draggable=true（全行拖拽源）", tlSrc.includes("draggable={true}"));
const cssSrc = readSrc("styles.css");
check(
  "①g .col-divider 覆盖层在行之上（z-index）保证把手优先命中",
  /z-index:\s*6/.test(cssSrc.split(".col-divider")[1] ?? ""),
);

// ── ② 多选选择集（相关改进 Shift/Ctrl 基建复用：threadSelection 纯函数） ──────────
const visible = [11, 22, 33, 44, 55];
const t1 = toggleSelection([], 22, null, visible);
check("②a Ctrl toggle 增选 + 锚点=点击行", t1.selected.join(",") === "22" && t1.anchor === 22);
const t2 = toggleSelection(t1.selected, 44, t1.anchor, visible);
check("②b 二次 Ctrl 累积保序 + 锚点保持第一项（22）", t2.selected.join(",") === "22,44" && t2.anchor === 22);
const t3 = toggleSelection(t2.selected, 22, t2.anchor, visible);
check("②c 再 Ctrl 同行 = 去选", t3.selected.join(",") === "44");
const r1 = rangeSelection(t2.selected, 22, 55, visible);
check("②d Shift 区间从锚点展开（22..55）", r1.selected.join(",") === "22,33,44,55" && r1.anchor === 22);
const r2 = rangeSelection([], null, 44, visible);
check("②e 无锚 Shift 退化为单选", r2.selected.join(",") === "44");
const d1 = resolveDragIds([22, 44], 22, visible);
check("②f 拖选中行 → 全部选中按可见顺序", d1.join(",") === "22,44");
const d2 = resolveDragIds([22, 44], 33, visible);
check("②g 拖未选中行 → 仅该行", d2.join(",") === "33");

// ── ③ 拖拽 payload 往返（JSON {v:1,threadIds} + 旧纯数字兼容） ────────────────
const pay = buildDragPayload([44, 22, 44]);
check("③a payload 去重且版本化", pay === JSON.stringify({ v: 1, threadIds: [44, 22] }));
check("③b parse 往返一致", JSON.stringify(parseDragPayload(pay)) === "[44,22]");
check("③c 旧纯数字串兼容", JSON.stringify(parseDragPayload("42")) === "[42]");
check("③d 非法/空 payload 不抛错返回 []", parseDragPayload("").length === 0 && parseDragPayload("{\"v\":9}").length === 0);
check(
  "③e MIME 以共用常量接入 ThreadList 与 Sidebar",
  tlSrc.includes("THREAD_DRAG_MIME") && readSrc("components/Sidebar.tsx").includes("THREAD_DRAG_MIME"),
);

// ── ④ 批量 move 请求构造（真实 store.moveThreadsTo → 单次 api.moveMessagesLocalFirst） ──
type ThreadSummaryLike = Partial<ThreadSummaryDto> & { threadId: number; lastMessageId: number; subject: string | null };
const mkThread = (p: ThreadSummaryLike): ThreadSummaryDto =>
  ({
    unreadCount: 0,
    flags: 0,
    lastAt: 0,
    messageCount: 1,
    accountId: 1,
    ...p,
  }) as unknown as ThreadSummaryDto;

const setStateRaw = (useStore as unknown as { setState: (p: Record<string, unknown>) => unknown }).setState;
const getStore = () => useStore.getState();
const toasts: string[] = [];
const toastVars: Array<Record<string, string> | null> = [];
setStateRaw({ showToast: (k: string, vars?: Record<string, string>) => { toasts.push(String(k)); toastVars.push(vars ?? null); } });

const apiRec = api as unknown as Record<string, unknown>;
const calls: { listMessages: number[]; moveMessages: Array<{ ids: number[]; target: number }> } = {
  listMessages: [],
  moveMessages: [],
};
// folderUnreadCounts 桩形状与真实门面对齐（client.ts:74 返回 JSON 字符串）：
// JSON.parse 后必须是 Array<{folderId, unread}>，且全量文件夹行修复后含未读=0 的文件夹行。
apiRec["folderUnreadCounts"] = async () =>
  JSON.stringify([{ folderId: 1, unread: 0 }, { folderId: 2, unread: 0 }, { folderId: 3, unread: 0 }]);
apiRec["listThreads"] = async () => [] as ThreadSummaryDto[];
apiRec["listThreadsCount"] = async () => 0;
apiRec["listMessages"] = async (_fid: number) => {
  calls.listMessages.push(_fid);
  return [
    { id: 7001, subject: "A" },
    { id: 7002, subject: "A" },
    { id: 7003, subject: "B" },
  ];
};
apiRec["moveMessagesLocalFirst"] = async (input: { messageIds: number[]; targetFolderId: number }) => {
  calls.moveMessages.push({ ids: [...input.messageIds], target: input.targetFolderId });
  return { batchId: "b-a", moved: [...input.messageIds], alreadyInTarget: [] };
};

// 场景 A：全部成功 —— 请求构造 = 单次 IPC、mids 按「所见即所移」展开、目标夹正确
setStateRaw({
  threads: [
    mkThread({ threadId: 101, lastMessageId: 9001, subject: "A" }),
    mkThread({ threadId: 102, lastMessageId: 9002, subject: "B" }),
  ],
  multiSelectedIds: [101, 102],
  shiftAnchor: 101,
  selectedFolderId: 77,
  selectedAccountId: 1,
  searchActive: false,
  searchQuery: "",
  message: null,
  selectedThreadId: null,
  folders: [],
});
await getStore().moveThreadsTo([101, 102], 55);
check("④a 批量 IPC 恰好一次（非逐封 loop）", calls.moveMessages.length === 1);
check("④b 目标夹 id 透传", calls.moveMessages[0]?.target === 55);
check(
  "④c 所见即所移：subject 相等展开多封 + 回落 lastMessageId",
  JSON.stringify(calls.moveMessages[0]?.ids) === JSON.stringify([7001, 7002, 7003]),
);
check("④d 当前夹 listMessages 仅拉一次（缓存）", calls.listMessages.join(",") === "77");
check("④e 成功后 toast.moveDone 且多选清空", toasts.includes("toast.moveDone") && getStore().multiSelectedIds.length === 0);

// 场景 B：部分失败 —— 失败 thread 保留在选中，toast.movePartial
// listThreads 回吐两行（模拟刷新后源夹仍可见），以排除 loadThreads prune 对保留断言的干扰
toasts.length = 0;
const bThreads: ThreadSummaryDto[] = [
  mkThread({ threadId: 101, lastMessageId: 9001, subject: "A" }),
  mkThread({ threadId: 102, lastMessageId: 9002, subject: "B" }),
];
apiRec["listThreads"] = async () => bThreads;
apiRec["moveMessagesLocalFirst"] = async (input: { messageIds: number[]; targetFolderId: number }) => {
  calls.moveMessages.push({ ids: [...input.messageIds], target: input.targetFolderId });
  // 2026-12-27 相关改进：已在目标夹（幂等 no-op）同样视为成功（不再有同步部分失败）
  return { batchId: "b-b", moved: [], alreadyInTarget: [...input.messageIds] };
};
setStateRaw({
  threads: [
    mkThread({ threadId: 101, lastMessageId: 9001, subject: "A" }),
    mkThread({ threadId: 102, lastMessageId: 9002, subject: "B" }),
  ],
  multiSelectedIds: [101, 102],
  shiftAnchor: 101,
  selectedFolderId: 77,
  selectedAccountId: 1,
  searchActive: false,
  searchQuery: "",
  message: null,
});
await getStore().moveThreadsTo([101, 102], 55);
check("④f 已在目标夹（alreadyInTarget）视为成功，清空选中", getStore().multiSelectedIds.length === 0);
check("④g 受理成功 toast.moveDone（后台失败另走异步事件）", toasts.includes("toast.moveDone"));

// 场景 C：整批 reject —— 本地未迁移，全部保留，toast.moveFailed
toasts.length = 0;
apiRec["moveMessagesLocalFirst"] = async () => {
  throw new Error("boom");
};
setStateRaw({
  threads: [mkThread({ threadId: 101, lastMessageId: 9001, subject: "A" })],
  multiSelectedIds: [101],
  shiftAnchor: null,
  selectedFolderId: 77,
  selectedAccountId: 1,
  searchActive: false,
  searchQuery: "",
  message: null,
});
await getStore().moveThreadsTo([101], 55);
check(
  "④h 整批失败保留选中 + toast.movePartialDetail 且携带异常文本",
  toasts.includes("toast.movePartialDetail") &&
    String(toastVars[toastVars.length - 1]?.err ?? "").includes("boom") &&
    getStore().multiSelectedIds.join(",") === "101",
);

// ── ⑤ Sidebar drop 接线：免确认框直调 store.moveThreadsTo ───────────────────
const sbSrc = readSrc("components/Sidebar.tsx");
check("⑤a Sidebar drop → dropThreadsToFolder（同账号移动/local-first；跨账号 IMAP 确认后 copy）", sbSrc.includes("dropThreadsToFolder(") && sbSrc.includes("canDropOnFolder"));
check("⑤b Sidebar drop 有二次校验（onDrop 内 check）", /onDrop:[\s\S]{0,400}check\(f, ids\)/.test(sbSrc));

// ── ⑥ 2026-12-26 项目负责人 列表反馈：无 checkbox 列 / 整行高亮 / Ctrl·Shift / 拖入目标高亮与清除 ──
{
  const headerBlock = tlSrc.match(/className="list-header grid-row"[\s\S]*?<\/div>/)?.[0] ?? "";
  const headerSpans = (headerBlock.match(/<span/g) ?? []).length;
  check(
    "⑥a ThreadList 表头/行均无 checkbox 列（无 cell-check/row-check/type=checkbox）",
    !tlSrc.includes("cell-check") &&
      !tlSrc.includes("row-check") &&
      !/type=["']checkbox["']/.test(tlSrc) &&
      headerSpans === 4,
    `headerSpans=${headerSpans}`,
  );
  const colFn = tlSrc.slice(tlSrc.indexOf("function colTemplate"), tlSrc.indexOf("function ThreadRowView"));
  check(
    "⑥b 列表 grid 模板仅 4 列（from/subject/time/size，无 check 轨道）",
    colFn.includes("minmax(140px, ${w.from}px) minmax(240px, 1fr) ${w.time}px ${w.size}px") &&
      !/check/i.test(colFn),
  );
  const sampleW: ThreadColWidths = { from: 170, time: 110, size: 84 };
  check(
    "⑥c 多选态列布局 check=0（不预留 22px）且分隔锚点与单选一致",
    threadColumnLayout(900, true, sampleW).check === 0 &&
      threadColumnLayout(900, true, sampleW).from === threadColumnLayout(900, false, sampleW).from &&
      threadDividerAnchors(true, sampleW).fromLeft === threadDividerAnchors(false, sampleW).fromLeft &&
      threadDividerAnchors(true, sampleW).timeRight === threadDividerAnchors(false, sampleW).timeRight &&
      threadDividerAnchors(true, sampleW).sizeRight === threadDividerAnchors(false, sampleW).sizeRight,
  );
  const selCss = cssSrc.match(/\.threadlist \.thread-row\.grid-row\.selected \{[^}]*\}/)?.[0] ?? "";
  const multiCss = cssSrc.match(/\.threadlist \.thread-row\.grid-row\.multi-checked \{[^}]*\}/)?.[0] ?? "";
  check(
    "⑥d 单选/多选仅整行底色高亮（primary 12% surface；selected 无 inset 条）",
    selCss.includes("color-mix(in srgb, var(--c-primary) 12%, var(--c-surface))") &&
      selCss.includes("box-shadow: none") &&
      multiCss.includes("color-mix(in srgb, var(--c-primary) 12%, var(--c-surface))") &&
      !multiCss.includes("box-shadow"),
  );
  check(
    "⑥e Ctrl/Shift 多选接线保留（Ctrl toggle / Shift range）",
    /e\.ctrlKey \|\| e\.metaKey/.test(tlSrc) &&
      tlSrc.includes('s.multiSelect(th.threadId, "toggle")') &&
      /e\.shiftKey/.test(tlSrc) &&
      tlSrc.includes('s.multiSelect(th.threadId, "range")'),
  );
  check(
    "⑥f 拖拽批量移动保留（选中行→全部选中 payload→moveThreadsTo）",
    tlSrc.includes("resolveDragIds(") &&
      tlSrc.includes("buildDragPayload(ids)") &&
      sbSrc.includes("dropThreadsToFolder(ids, f.id)"),
  );
  const dropHoverCss = cssSrc.match(/\.folder-row\.drop-hover,\s*\.sidebar \.folder-row\.drop-hover \{[^}]*\}/)?.[0] ?? "";
  check(
    "⑥g 拖入目标文件夹行底色高亮（primary 20% surface）",
    dropHoverCss.includes("color-mix(in srgb, var(--c-primary) 20%, var(--c-surface))"),
  );
  check(
    "⑥h 拖入目标高亮清除接线（dragleave / drop / window dragend+drop）",
    sbSrc.includes('hoverId === f.id ? " drop-hover"') &&
      sbSrc.includes('window.addEventListener("dragend", clear, true)') &&
      sbSrc.includes('window.addEventListener("drop", clear, true)') &&
      /onDragLeave:[\s\S]{0,400}setHoverId\(\(prev\) => \(prev === f.id \? null : prev\)\)/.test(sbSrc) &&
      /onDrop:[\s\S]{0,900}setHoverId\(null\)/.test(sbSrc),
  );
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
