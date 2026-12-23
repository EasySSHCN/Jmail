// 中栏：会话列表（list_threads → 搜索时 search_threads）。
// TanStack Virtual 虚拟滚动（02 §2.2 选型）+ snippet 高亮。
// W11：R-010 列表多选 + R-013 列表本体完整分页。
// W14：R-043/R-057 **真列式 Grid 表格**——thread-row 与列头行共用同一
// grid 模板严格纵对齐（[checkbox][发件人][主题 1fr][时间][大小]）；每列边界
// 拖拽把手（col-resize，pointer events 实时调宽）；列宽记忆 ui-config.json
//（threadColWidths）；时间/大小右对齐；窄窗降级 = 列最小宽 + 列表横向滚动
//（overflow-x:auto，报告说明）。虚拟滚动兼容（行高仍由 measureElement 动态测）。
import React from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useT } from "../i18n";
import { api } from "../api/client";
import { useStore } from "../store";
import { rowIsArrival } from "../newArrival";
import { fmtSize } from "./format";
import { PagerBar } from "./PagerBar";
import { toForwardInit, toReplyInit } from "./composeInit";
import { openReaderWin } from "../readerWin";
import { threadListEmptyHintKey } from "./threadListEmpty";
import {
  resizeThreadColumns,
  setThreadColumnTarget,
  threadDividerAnchors,
  type ThreadBoundary,
  type ThreadColWidths,
} from "../layoutSplit";
import type { ThreadSummaryDto } from "../api/types";
import {
  DRAG_END_CLICK_GUARD_MS,
  THREAD_DRAG_MIME,
  buildDragPayload,
  isRowUnread,
  resolveDragIds,
} from "../threadSelection";

// 0.8.21 R-20261220-006：拖拽会话瞬时态（模块级、不落盘）——
//   activeDragIds：dragstart 写入，Sidebar 在 dragover 期间据此校验目标（dataTransfer.getData 在
//   dragover 阶段被浏览器屏蔽，不能靠它）；
//   lastDragEndAt：dragend 后 150ms 内抑制补发 click/双击（WebView2 个别路径会补发）。
let activeDragIds: number[] = [];
let lastDragEndAt = 0;

/** Sidebar 拖放校验读取当前拖拽 ids（dragstart → dragend 之间有效） */
export function getActiveDragIds(): number[] {
  return activeDragIds;
}

export function relTime(epochMs: number): string {
  const diff = Date.now() - epochMs;
  if (diff < 60_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
  const d = new Date(epochMs);
  const now = new Date();
  const sameDay = d.toDateString() === now.toDateString();
  if (sameDay) {
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
  const yest = new Date(now);
  yest.setDate(now.getDate() - 1);
  if (d.toDateString() === yest.toDateString()) return "昨天";
  if (d.getFullYear() === now.getFullYear()) {
    return `${d.getMonth() + 1}/${d.getDate()}`;
  }
  return `${d.getFullYear()}/${d.getMonth() + 1}/${d.getDate()}`;
}

/** snippet 高亮：查询词（ASCII 词 + CJK 逐词）大小写不敏感包裹 <mark> */
export function highlight(snippet: string, query: string): React.ReactNode {
  const q = query.trim();
  if (!q || !snippet) return snippet;
  const terms = q
    .split(/\s+/)
    .filter((w) => w.length > 0)
    .flatMap((w) => (w.match(/[\u4e00-\u9fff]{2}/g) ?? [w]));
  if (terms.length === 0) return snippet;
  const lower = snippet.toLowerCase();
  const ranges: Array<[number, number]> = [];
  for (const term of terms) {
    const lt = term.toLowerCase();
    let i = lower.indexOf(lt);
    while (i !== -1) {
      ranges.push([i, i + lt.length]);
      i = lower.indexOf(lt, i + lt.length);
    }
  }
  if (ranges.length === 0) return snippet;
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: Array<[number, number]> = [];
  for (const r of ranges) {
    const last = merged[merged.length - 1];
    if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
    else merged.push([...r] as [number, number]);
  }
  const out: React.ReactNode[] = [];
  let pos = 0;
  merged.forEach(([a, b], i) => {
    if (a > pos) out.push(snippet.slice(pos, a));
    out.push(<mark key={i}>{snippet.slice(a, b)}</mark>);
    pos = b;
  });
  if (pos < snippet.length) out.push(snippet.slice(pos));
  return out;
}

/** W14 R-057：grid 列模板（checkbox 列 multiMode 时注入；宽值来自 ui-config 记忆） */
function colTemplate(multiMode: boolean, w: ThreadColWidths): string {
  const check = multiMode ? "22px" : "0px";
  // 窄窗降级：列宽最小值约束（minmax 下限），列表容器 overflow-x:auto 横向滚动
  return `${check} minmax(140px, ${w.from}px) minmax(240px, 1fr) ${w.time}px ${w.size}px`;
}

function ThreadRowView({
  th,
  selected,
  multiChecked,
  multiMode,
  unread,
  isNewArrival,
  dragging,
  query,
  colTemplate,
  showSnippet,
  onMulti,
  /** P0 v5：checkbox 直点 = toggle（不再冒泡成 plain 点击→打开+清多选） */
  onCheck,
  onCtx,
  onOpen,
  onDragStart,
  onDragEnd,
}: {
  th: ThreadSummaryDto;
  selected: boolean;
  multiChecked: boolean;
  multiMode: boolean;
  unread: boolean;
  /** R-20261221-008：本次同步新到达（lastMessageId ∈ store.newArrivedIds） */
  isNewArrival: boolean;
  dragging: boolean;
  query: string;
  colTemplate: string;
  /** W14 R-078：摘要显示（按账号开关；默认关） */
  showSnippet: boolean;
  onMulti: (e: React.MouseEvent) => void;
  onCheck: () => void;
  onCtx: (e: React.MouseEvent) => void;
  /** R-20261204-100⑬：双击 = 弹独立阅读窗（单击选中+预览语义不变） */
  onOpen: (e: React.MouseEvent) => void;
  onDragStart: (e: React.DragEvent) => void;
  onDragEnd: (e: React.DragEvent) => void;
}) {
  const t = useT();
  return (
    <div
      className={`thread-row grid-row ${selected ? "selected" : ""} ${multiChecked ? "multi-checked" : ""} ${unread ? "unread" : ""} ${isNewArrival ? "new-arrival" : ""} ${dragging ? "dragging" : ""}`}
      // W14 R-038：onClick 恒绑统一分派（Ctrl=toggle / Shift=区间 / plain=清多选并打开）
      onClick={onMulti}
      onContextMenu={onCtx}
      onDoubleClick={onOpen}
      data-thread-id={th.threadId}
      style={{ gridTemplateColumns: colTemplate }}
      // 0.8.21 R-20261220-006：全行可拖（不再仅 multiMode）——拖拽源是选中行→全部选中，
      // 否则单条；dragstart 写 JSON payload {v:1,threadIds}；拖影走浏览器原生行快照。
      draggable={true}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
    >
      <div className="cell-check">
        {multiMode && (
          <input
            type="checkbox"
            className="row-check"
            checked={multiChecked}
            readOnly
            draggable={false}
            // P0 v5：checkbox 自身接管点击（stopPropagation 防止冒泡成行 plain 点击
            // → 打开邮件 + 清空多选；直点 checkbox 必须 = multiSelect toggle）
            onClick={(e) => {
              e.stopPropagation();
              e.preventDefault();
              onCheck();
            }}
          />
        )}
      </div>
      <div className="cell-from">
        {/* R-20261221-008：未读蓝点（token --c-unread-badge；与 R-20261220-004 未读
            加粗合并为同一未读态标识面，不做两套） */}
        {unread && <span className="unread-dot" aria-hidden="true" />}
        <span className="from">{th.fromText || "—"}</span>
        {th.messageCount > 1 && <span className="chip">({th.messageCount})</span>}
      </div>
      <div className="cell-subject">
        <div className="subj-line">
          <span className="subj">{th.subject || "(无主题)"}</span>
          {/* W14 R-066/追加17：星标 = 实心黄色五角星（#FFC107，双皮肤恒黄） */}
          {(th.flags & 4) !== 0 && (
            <span className="star-flag" title={t("mark.starredTip")}>
              ★
            </span>
          )}
          {unread && <span className="badge">{th.unreadCount}</span>}
          {th.hasAttachments && (
            <svg
              className="att-clip"
              viewBox="0 0 24 24"
              width="14"
              height="14"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-label="attachment"
            >
              <path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48" />
            </svg>
          )}
        </div>
        {/* W28 R-086：摘要关闭 = snippet 行不渲染（行高自适应单行）；开启恢复双行 */}
        {showSnippet && <div className="snippet-line">{highlight(th.snippet, query)}</div>}
      </div>
      <div className="cell-time">{relTime(th.lastAt)}</div>
      <div className="cell-size">
        {th.totalSize > 0 ? fmtSize(th.totalSize) : ""}
      </div>
    </div>
  );
}

/** R-024：邮件列表项右键菜单（回复/转发/删除；作用于右键所指邮件）。
 *  W28 R-089：标记组按当前状态条件显示——已加星标 → 只显「取消星标」；未加 →
 *  只显「加星标」；已读 → 只显「标记为未读」；未读 → 只显「标记为已读」。
 *  多选态按选中集状态判定：全部同态 → 二选一；混合 → 两者都显（择优说明见报告）。 */
function ThreadContextMenu({
  x,
  y,
  thread,
  unread,
  multiCount,
  onMark,
  onClose,
}: {
  x: number;
  y: number;
  thread: ThreadSummaryDto;
  /** W28 R-089：所指行当前未读态（单封判定依据） */
  unread: boolean;
  /** W14 R-066：多选态数量（>0 = 批量标记模式） */
  multiCount: number;
  onMark: (bit: number, on: boolean) => void;
  onClose: () => void;
}) {
  const t = useT();
  const s = useStore();
  const ref = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    // W14 R-042：点外不消失修复——document **capture 阶段** pointerdown/click/
    // wheel/scroll/contextmenu 全通道关闭。菜单自身点击放行。
    const hitOutside = (e: Event) => {
      if (ref.current && e.target instanceof Node && ref.current.contains(e.target)) return;
      onClose();
    };
    document.addEventListener("pointerdown", hitOutside, true);
    document.addEventListener("click", hitOutside, true);
    document.addEventListener("wheel", hitOutside, { capture: true, passive: true });
    document.addEventListener("scroll", hitOutside, true);
    document.addEventListener("contextmenu", hitOutside, true);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", hitOutside, true);
      document.removeEventListener("click", hitOutside, true);
      document.removeEventListener("wheel", hitOutside, true);
      document.removeEventListener("scroll", hitOutside, true);
      document.removeEventListener("contextmenu", hitOutside, true);
      window.removeEventListener("keydown", onKey);
    };
  }, [onClose]);

  // W28 R-089：状态分布（单封 = 所指行；多选 = 选中集逐行判定，与 renderRow 同口径）
  const curFolder = s.folders.find((f) => f.id === s.selectedFolderId);
  const forceRead = curFolder?.specialUse === "sent" || curFolder?.specialUse === "trash";
  // R-20261204-100⑧：垃圾夹内右键 = 「取消标记垃圾」（状态条件菜单——移回收件箱）
  const inJunk = curFolder?.specialUse === "junk";
  const isRowUnread = (r: ThreadSummaryDto) =>
    !forceRead && r.unreadCount > 0 && s.readSet[r.threadId] === undefined;
  const isRowStarred = (r: ThreadSummaryDto) => (r.flags & 4) !== 0;
  const selRows =
    multiCount > 0
      ? s.multiSelectedIds
          .map((id) => s.threads.find((x) => x.threadId === id))
          .filter((r): r is ThreadSummaryDto => !!r)
      : [];
  const unreadStates =
    multiCount > 0 ? selRows.map(isRowUnread) : [unread];
  const starredStates =
    multiCount > 0 ? selRows.map(isRowStarred) : [isRowStarred(thread)];
  const anyUnread = unreadStates.some(Boolean);
  const allUnread = unreadStates.every(Boolean);
  const anyStarred = starredStates.some(Boolean);
  const allStarred = starredStates.every(Boolean);
  // 未读 → 显「标记为已读」；已读 → 显「标记为未读」；混合 → 两者（= anyUnread 非 XOR）
  const showMarkRead = anyUnread;
  const showMarkUnread = !allUnread;
  const showStar = !allStarred;
  const showUnstar = anyStarred;

  const mark = (bit: number, on: boolean) => {
    onClose();
    // W14 R-066：多选态 = 批量标记（store.markSelectedFlag）；单封 = 直接标记
    if (multiCount > 0) void s.markSelectedFlag(bit, on);
    else onMark(bit, on);
  };

  const act = async (kind: "reply" | "forward") => {
    onClose();
    try {
      const mv = await api.getMessage(thread.lastMessageId);
      s.setComposeTo(kind === "reply" ? toReplyInit(mv.record) : toForwardInit(mv.record));
    } catch (e) {
      s.showError(e);
    }
  };
  const del = () => {
    onClose();
    void s.deleteMessageById(thread.lastMessageId, thread.flags, "toolbar.deletedNote");
  };
  // 视口内收拢（菜单高度随标记组条数变化，预留 4 行余量）
  const cx = Math.min(x, window.innerWidth - 148);
  const cy = Math.min(y, window.innerHeight - 160);
  return (
    <div className="ctxmenu" ref={ref} role="menu" style={{ left: cx, top: cy }}>
      <button role="menuitem" onClick={() => void act("reply")}>
        ↩ {t("ctx.reply")}
      </button>
      <button role="menuitem" onClick={() => void act("forward")}>
        ➦ {t("ctx.forward")}
      </button>
      {/* W28 R-089：标记组条件显示（单封按所指行状态；多选按选中集分布） */}
      {showMarkRead && (
        <button role="menuitem" onClick={() => mark(1, true)}>
          👁 {t("mark.read")}
        </button>
      )}
      {showMarkUnread && (
        <button role="menuitem" onClick={() => mark(1, false)}>
          🚫 {t("mark.unread")}
        </button>
      )}
      {showStar && (
        <button role="menuitem" onClick={() => mark(4, true)}>
          <span style={{ color: "#FFC107" }}>★</span> {t("mark.star")}
        </button>
      )}
      {showUnstar && (
        <button role="menuitem" onClick={() => mark(4, false)}>
          <span style={{ color: "var(--c-text-secondary)" }}>★</span> {t("mark.unstar")}
        </button>
      )}
      {/* W14 R-081：转移到/复制到（弹目标文件夹选择；多选态批量）
          P0 2026-12-22：透传右键所指行 threadId（junkAskThreadId 先例）——
          行未打开态（s.message==null）对话框渲染门与 runMoveAsk 目标取行依赖它。 */}
      <button role="menuitem" onClick={() => { onClose(); s.setMoveAsk(true, "move", thread.threadId); }}>
        📁 {t("mark.moveToFolder")}
      </button>
      <button role="menuitem" onClick={() => { onClose(); s.setMoveAsk(true, "copy", thread.threadId); }}>
        📄 {t("mark.copyToFolder")}
      </button>
      {/* R-20261204-099⑩：右键「标记垃圾邮件」——与工具栏同逻辑（junkAsk 确认框
          + runJunkMove MOVE）；任意夹可用（含已删除夹——修复「无反应」的操作入口）。
          R-20261204-100⑧：垃圾夹内改显「取消标记垃圾」→ 移回收件箱（unjunkAsk）。 */}
      {inJunk ? (
        <button role="menuitem" onClick={() => { onClose(); s.setJunkAsk("unjunk", thread.threadId); }}>
          ↩ {t("ctx.unjunk")}
        </button>
      ) : (
        <button role="menuitem" onClick={() => { onClose(); s.setJunkAsk("junk", thread.threadId); }}>
          🚫 {t("toolbar.junk")}
        </button>
      )}
      <button role="menuitem" className="ctx-danger" onClick={del}>
        🗑 {t("ctx.delete")}
      </button>
    </div>
  );
}

export function ThreadList() {
  const t = useT();
  const s = useStore();
  const scrollRef = React.useRef<HTMLDivElement>(null);
  // R-024：右键菜单状态（屏幕坐标 + 所指会话 + 行未读态——W28 R-089 判定依据）
  const [ctx, setCtx] = React.useState<{
    x: number; y: number; th: ThreadSummaryDto; unread: boolean;
  } | null>(null);
  // 0.8.21 R-20261220-006：正在拖拽的行 id（.dragging 视觉；dragend / drop 清空）
  const [draggingIds, setDraggingIds] = React.useState<number[]>([]);

  // R-082：Sent/Trash 夹内邮件强制已读观感（渲染层——徽章隐藏 + unread 态关闭；
  // 落库层随 core 并行域）。R-078：摘要显示按当前账号开关（默认关）。
  // （R-099⑤：上移到 useVirtualizer 之前——估高分档依赖此值）
  const curFolder = s.folders.find((f) => f.id === s.selectedFolderId);
  const forceRead = curFolder?.specialUse === "sent" || curFolder?.specialUse === "trash";
  const showSnippet = s.selectedAccountId != null && s.summaryOn[s.selectedAccountId] === true;

  const virt = useVirtualizer({
    count: s.threads.length,
    getScrollElement: () => scrollRef.current,
    // R-20261204-099⑤：估高按摘要开关分档（单行 40 / 摘要双行 48——与
    // styles.css min-height 自适应口径一致；measureElement 精调兜底）。
    estimateSize: () => (showSnippet ? 48 : 40),
    overscan: 12,
  });
  // R-20261204-099⑤：摘要开关切换 → 全量重测（缓存行高按新布局刷新）
  React.useEffect(() => {
    virt.measure();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showSnippet]);

  // R-009：设置页往返保持滚动位置/选中态（数据常驻 store，返回不触发重同步）
  React.useEffect(() => {
    const el = scrollRef.current;
    const saved = useStore.getState().listScrollTop;
    if (el && saved > 0) {
      const id = requestAnimationFrame(() => {
        el.scrollTop = saved;
      });
      return () => cancelAnimationFrame(id);
    }
  }, []);
  React.useEffect(
    () => () => {
      const el = scrollRef.current;
      if (el) useStore.getState().saveListScroll(el.scrollTop);
    },
    [],
  );

  const multiN = s.multiSelectedIds.length;
  const multiMode = multiN > 0;
  const pages = Math.max(1, Math.ceil(s.threadsTotal / s.threadPerPage));
  const pageClamped = Math.min(s.threadPage, pages - 1);
  const fromN = s.threadsTotal === 0 ? 0 : pageClamped * s.threadPerPage + 1;
  const toN = Math.min(s.threadsTotal, (pageClamped + 1) * s.threadPerPage);
  const totalSize = virt.getTotalSize();
  const useVirtual = totalSize > 0 || s.threads.length === 0;

  // W14 R-057：grid 列模板 + 列宽拖拽（发件人/时间/大小可调；主题 1fr 吸收余量）
  const widths = s.threadColWidths;
  const template = colTemplate(multiMode, widths);

  const measureRef = React.useRef<HTMLCanvasElement | null>(null);
  /** W14 R-070：三条列分隔线（发件人|主题、主题|时间、时间|大小）全高可拖 + 双击适宽——
   * R-058 把手方案清算重做。拖动 = 调相邻列宽（分隔线1 调 from 左列；分隔线2/3
   * 拖动调右侧 fixed 列 time/size，主题 1fr 反向补偿——单向调整模式）；双击 = 
   * 左列（分隔线1）或对应 fixed 列（分隔线2/3）内容最适宽（canvas measureText）。
   * 记忆 = ui-config threadColWidths（沿用）。
   * R-20261204-100②：**分隔线跟随鼠标**——旧实现「拖左减宽」映射把分隔线2/3
   * 推向反方向（背离光标逃逸）+ 分隔线1 有 maxCap 域 = 项目负责人「三条分隔线都无法
   * 往左拖」根因。新口径：宽度直接由鼠标位置反解（线恒在光标下），**无上限**
   * （maxCap 钳制移除），仅保留最小可读宽度（140/72/56）防 0/负。
   * 2026-12-19 验收反馈缺陷（拖一条分隔栏、旁边其它分隔栏跟着位移）修复：
   * 不再逐帧按光标位置反解单独列宽（size 列变化时 time 列不变、主题 1fr 吸收 →
   * 主题|时间分隔线随 size 联动；from/time 在主题列触底时也会推走下游线）。
   * 改为记录拖动起点的列宽与容器像素宽，按像素 delta 只重分配该分隔栏两侧两列：
   *   from 边界 = from ↔ subject；time 边界 = subject ↔ time；size 边界 = time ↔ size。
   * 其它列 / 其它分隔线位置不动；clamp 最小可读宽；落盘仍是 threadColWidths 独立字段。 */
  const dragBoundary = (col: ThreadBoundary) => (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const pane = (e.currentTarget as HTMLElement).closest(".threadlist") as HTMLElement | null;
    const paneW = pane ? pane.getBoundingClientRect().width : window.innerWidth;
    const startX = e.clientX;
    const start = { ...useStore.getState().threadColWidths };
    const onMove = (ev: MouseEvent) => {
      const next = resizeThreadColumns(paneW, multiMode, start, col, ev.clientX - startX);
      useStore.setState({ threadColWidths: next });
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      // W14 ⑨（R-076 复测 v6 回修）：保存防抖合并——拖拽事件积压陆续处理期间
      // 不写盘；pointerup 后 120ms 沉降窗以**最终内存态**单一写点落盘
      //（写入与 UI 读取同源 = store 内存态，双源竞态根除）。
      window.setTimeout(() => {
        void useStore.getState().saveUiPatch({
          threadColWidths: { ...useStore.getState().threadColWidths },
        });
      }, 120);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  /** W14 R-070：双击分隔线 = 该列内容最适宽（canvas measureText 当前页数据）
   *  R-20261204-100②：适宽上限钳制移除（与拖拽同口径——仅最小可读宽度下限）。 */
  const fitCol = (col: "from" | "time" | "size") => {
    if (!measureRef.current) {
      measureRef.current = document.createElement("canvas");
    }
    const ctx2d = measureRef.current.getContext("2d");
    if (!ctx2d) return;
    ctx2d.font = "14px 'Segoe UI','Microsoft YaHei',sans-serif";
    let max = 0;
    for (const th of s.threads) {
      const text =
        col === "from"
          ? `${th.fromText}${th.messageCount > 1 ? ` (${th.messageCount})` : ""}`
          : col === "time"
            ? relTime(th.lastAt)
            : th.totalSize > 0
              ? fmtSize(th.totalSize)
              : "";
      const w = ctx2d.measureText(text).width;
      if (w > max) max = w;
    }
    const min = col === "from" ? 140 : col === "time" ? 72 : 56;
    const v = Math.max(min, Math.ceil(max) + 30);
    // 2026-12-19：双击适宽同样走「只重分配相邻两列」，避免 size 适宽时把主题|时间分隔线推走。
    const paneW = document.querySelector(".threadlist")?.getBoundingClientRect().width ?? window.innerWidth;
    const next = setThreadColumnTarget(paneW, multiMode, useStore.getState().threadColWidths, col, v);
    useStore.setState({ threadColWidths: next });
    // W14 ⑨：双击适宽与拖拽同一防抖合并写点（120ms 沉降后单一落盘）
    window.setTimeout(() => {
      void useStore.getState().saveUiPatch({
        threadColWidths: { ...useStore.getState().threadColWidths },
      });
    }, 120);
  };
  const handleDbl = (col: ThreadBoundary) => () => fitCol(col);

  /** 0.8.21 R-20261220-006：dragend 后 150ms 内的 click/双击视为拖拽余波，直接吞掉 */
  const suppressAfterDrag = (e: { preventDefault(): void; stopPropagation(): void }): boolean => {
    if (Date.now() - lastDragEndAt >= DRAG_END_CLICK_GUARD_MS) return false;
    e.preventDefault();
    e.stopPropagation();
    return true;
  };

  /** 拖拽源：选中行→全部选中（按当前可见顺序），否则单条；payload JSON {v:1,threadIds} */
  const onRowDragStart = (th: ThreadSummaryDto) => (e: React.DragEvent) => {
    const st = useStore.getState();
    const ids = resolveDragIds(
      st.multiSelectedIds,
      th.threadId,
      st.threads.map((x) => x.threadId),
    );
    activeDragIds = ids;
    setDraggingIds(ids);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData(THREAD_DRAG_MIME, buildDragPayload(ids));
    // 拖影 = 浏览器原生被拖行快照（多选时同样以拖动行为锚点；不额外创建 DOM）
  };
  const onRowDragEnd = () => {
    lastDragEndAt = Date.now();
    activeDragIds = [];
    setDraggingIds([]);
  };

  const renderRow = (th: ThreadSummaryDto) => (
    <ThreadRowView
      key={th.threadId}
      th={th}
      selected={s.selectedThreadId === th.threadId}
      multiChecked={s.multiSelectedIds.includes(th.threadId)}
      multiMode={multiMode}
      unread={isRowUnread(th, s.readSet, forceRead)}
      isNewArrival={rowIsArrival(s.newArrivedIds, th.lastMessageId)}
      dragging={draggingIds.includes(th.threadId)}
      query={s.searchActive ? s.searchQuery : ""}
      colTemplate={template}
      showSnippet={showSnippet}
      onMulti={rowClick(th)}
      onCheck={() => s.multiSelect(th.threadId, "toggle")}
      onOpen={(e) => {
        if (suppressAfterDrag(e)) return;
        void openReaderWin(th.lastMessageId);
      }}
      onCtx={(e) => {
        // R-024：列表项右键 → 自定义菜单（所指邮件 + 行未读态 W28 R-089）
        e.preventDefault();
        e.stopPropagation();
        setCtx({
          x: e.clientX,
          y: e.clientY,
          th,
          unread: isRowUnread(th, s.readSet, forceRead),
        });
      }}
      onDragStart={onRowDragStart(th)}
      onDragEnd={onRowDragEnd}
    />
  );

  /** W11 R-010：列表项点击——Ctrl 点选 toggle / Shift 区间 / plain 打开并清多选 */
  const rowClick = (th: ThreadSummaryDto) => (e: React.MouseEvent) => {
    if (suppressAfterDrag(e)) return;
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      s.multiSelect(th.threadId, "toggle");
      return;
    }
    if (e.shiftKey) {
      e.preventDefault();
      s.multiSelect(th.threadId, "range");
      return;
    }
    if (multiMode) s.clearMultiSelect();
    void s.openThread(th);
  };

  return (
    <section className="threadlist" aria-label="thread list" style={{ position: "relative" }}>
      {/* W14 R-070：三条列分隔线（全高可拖；双击 = 对应列适宽）——
          ①发件人|主题（拖=调发件人）；②主题|时间（拖=调时间，主题 1fr 反向补偿）；
          ③时间|大小（拖=调大小）。位置随 multiMode 列与 fixed 列宽计算。 */}
      {s.threads.length > 0 && (
        (() => {
          // 2026-12-19：锚点对齐真实列边界（补 16px 行内边距）；位置由列宽计算，拖动中只随被拖边界移动。
          const anchors = threadDividerAnchors(multiMode, widths);
          return (
            <>
              <span
                className="col-divider"
                style={{ left: anchors.fromLeft }}
                onMouseDown={dragBoundary("from")}
                onDoubleClick={handleDbl("from")}
              />
              <span
                className="col-divider"
                style={{ right: anchors.timeRight }}
                onMouseDown={dragBoundary("time")}
                onDoubleClick={handleDbl("time")}
              />
              <span
                className="col-divider"
                style={{ right: anchors.sizeRight }}
                onMouseDown={dragBoundary("size")}
                onDoubleClick={handleDbl("size")}
              />
            </>
          );
        })()
      )}
      {/* W14 R-057：真列式列头（同 grid 模板严格纵对齐）+ 列宽拖拽把手 + 重置 */}
      {s.threads.length > 0 && (
        <div className="list-header grid-row" style={{ gridTemplateColumns: template }}>
          <span className="cell-check" />
          <span className="lh-from">
            {t("list.colFrom")}
          </span>
          <span className="lh-subject">
            {/* W28 R-086：摘要开关联动列头（开 = 「主题 / 摘要」；关 = 「主题」） */}
            {showSnippet ? t("list.colSubject") : t("list.colSubjectOnly")}
          </span>
          <span className="lh-time">
            {t("list.colTime")}
          </span>
          <span className="lh-size">
            {t("list.colSize")}
          </span>
        </div>
      )}
      {multiMode && (
        <div className="multibar">
          <span className="multibar-count">{t("list.multiSelected", { n: multiN })}</span>
          <span style={{ flex: 1 }} />
          {/* W14 R-081：转移所选（MoveDialog 批量；mode=move） */}
          <button
            className="ghost multibar-del"
            onClick={() => s.setMoveAsk(true, "move")}
          >
            📁 {t("list.moveSelected")}
          </button>
          <button
            className="primary multibar-del"
            onClick={() => s.setBatchDeleteAsk(true)}
          >
            🗑 {t("list.batchDelete")}
          </button>
          <button className="ghost" onClick={s.clearMultiSelect}>
            ✕ {t("list.multiCancel")}
          </button>
        </div>
      )}
      <div className="list-scroll" ref={scrollRef}>
        {s.threads.length === 0 && !s.threadsLoading && (
          <div className="empty-pane" style={{ height: "100%" }}>
            <div className="big">{s.searchActive ? t("list.noResults") : t("list.empty")}</div>
            <div>{s.searchActive ? "" : t(threadListEmptyHintKey(s.accounts))}</div>
          </div>
        )}
        {useVirtual ? (
          <div style={{ height: virt.getTotalSize(), position: "relative" }}>
            {virt.getVirtualItems().map((vi) => {
              const th = s.threads[vi.index];
              return (
                <div
                  key={th.threadId}
                  data-index={vi.index}
                  ref={virt.measureElement}
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    transform: `translateY(${vi.start}px)`,
                  }}
                >
                  {renderRow(th)}
                </div>
              );
            })}
          </div>
        ) : (
          // W12 R-033：零高回退直渲（虚拟测量未就绪期；每页 ≤100 封直渲无压力）
          <div>{s.threads.map(renderRow)}</div>
        )}
      </div>
      {/* W11 R-20261204-013：列表本体完整分页（规范三要素；≥2 封即显示） */}
      {s.threadsTotal > 1 && (
        <PagerBar
          pageZeroBased={pageClamped}
          pages={pages}
          total={s.threadsTotal}
          from={fromN}
          to={toN}
          onPage={(p) => void s.setThreadPage(p)}
          perPage={s.threadPerPage}
          perOptions={[20, 50, 100]}
          onPerPage={(n) => void s.setThreadPerPage(n)}
          showingKey="list.showing"
          perLabelKey="reader.attPerPageLabel"
          perUnitKey="list.perPageUnit"
        />
      )}
      {ctx && (
        <ThreadContextMenu
          x={ctx.x}
          y={ctx.y}
          thread={ctx.th}
          unread={ctx.unread}
          multiCount={multiN}
          onMark={(bit, on) => void s.markFlag(ctx.th.lastMessageId, bit, on)}
          onClose={() => setCtx(null)}
        />
      )}
    </section>
  );
}
