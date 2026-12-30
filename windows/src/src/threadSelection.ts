// 0.8.21 相关改进：邮件列表多选 / 拖拽 / 文件夹拖放目标校验 —— 纯函数模块。
// 无 React / Tauri / DOM 依赖：store.ts 与 ThreadList / Sidebar / verify 共用同一份语义。
// 多选状态机沿用 store 既有字段：multiSelectedIds: number[]、shiftAnchor: number | null。
import type { ThreadSummaryDto } from "./api/types";

/** 拖拽 payload 的 MIME（沿用 开发阶段 相关改进 既有名，兼容旧纯数字串解析） */
export const THREAD_DRAG_MIME = "application/x-jmail-threads";
/** payload 版本号（JSON: { v: 1, threadIds: number[] }） */
export const DRAG_PAYLOAD_VERSION = 1;
/** dragend 后抑制补发 click/双击的护栏窗口（ms） */
export const DRAG_END_CLICK_GUARD_MS = 150;

export type DropDenyReason =
  | "container"
  | "cross-account"
  | "target-not-imap"
  | "same-folder"
  | "no-remote"
  | "not-found";

export interface SelectionOutcome {
  selected: number[];
  anchor: number | null;
}

export interface DropSourceInfo {
  /** 被拖拽行的账号集合（混合账号 → 拒绝） */
  accountIds: number[];
  /** 源夹 id 集合（当前夹；搜索等未知场景可给空数组） */
  folderIds: number[];
  /** 源夹 remote 映射是否缺失 */
  remoteMissing?: boolean;
}

export interface DropTargetFolder {
  id: number;
  accountId: number;
  remoteName: string | null;
  isSelectable?: boolean;
}

export interface DropCheckResult {
  allowed: boolean;
  denyReason?: DropDenyReason;
}

/** 禁止原因 → i18n key（三语；Sidebar title / .drop-hint 共用） */
export const DROP_FORBIDDEN_KEYS: Record<DropDenyReason, string> = {
  container: "folder.dropForbiddenContainer",
  "cross-account": "folder.dropForbiddenCrossAccount",
  "target-not-imap": "folder.dropForbiddenNotImap",
  "same-folder": "folder.dropForbiddenSameFolder",
  "no-remote": "folder.dropForbiddenNoRemote",
  "not-found": "folder.dropForbiddenNotFound",
};

export function dropForbiddenKey(reason: DropDenyReason): string {
  return DROP_FORBIDDEN_KEYS[reason];
}

/** 去重并保留首次出现顺序 */
function uniq(ids: number[]): number[] {
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of ids) {
    if (!Number.isFinite(id) || seen.has(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
}

/** 可见顺序优先排序：orderedIds 中出现的按 visible 顺序排前，其余按原顺序附后 */
function orderByVisible(ids: number[], orderedIds: number[]): number[] {
  const wanted = new Set(ids);
  const out: number[] = [];
  for (const id of orderedIds) {
    if (wanted.has(id)) {
      out.push(id);
      wanted.delete(id);
    }
  }
  for (const id of ids) {
    if (wanted.has(id)) {
      out.push(id);
      wanted.delete(id);
    }
  }
  return out;
}

/**
 * Ctrl 点选（toggle）—— 2026-12-27 相关改进 多选 UX：
 * - 选集为空时：若有“待用锚点” seed（此前无修饰左键选中/打开的邮件；须可见且 ≠ id），
 *   以 seed 为已选第一项、id 为第二项，锚点=seed（先前那封=锚点/多选第一项）；
 *   否则沿用旧语义 `[id]`、锚点=id（支持“先按 Ctrl 再点第一封”）。
 * - 选集非空时：继续 Ctrl 追加/取消；锚点保持当前锚点（不再改到被点项）；
 *   取消的正是锚点时，锚点迁移到剩余选集第一项；选集清空则锚点=null。
 * - 选集保持加入顺序（先前那封始终为第一项，直到被取消）；不可见 id 仍可加入并保留原锚点。
 * seed 缺省/无效时行为与旧版一致（首点即锚点）。
 */
export function toggleSelection(
  selected: number[],
  id: number,
  anchor: number | null,
  orderedIds: number[],
  seed: number | null = null,
): SelectionOutcome {
  const cur = uniq(selected);
  if (cur.length === 0) {
    const seedOk = seed != null && seed !== id && orderedIds.includes(seed);
    return seedOk
      ? { selected: uniq([seed as number, id]), anchor: seed as number }
      : { selected: [id], anchor: id };
  }
  const baseAnchor = anchor != null && cur.includes(anchor) ? anchor : cur[0];
  if (cur.includes(id)) {
    const next = cur.filter((x) => x !== id);
    if (next.length === 0) return { selected: [], anchor: null };
    return { selected: next, anchor: baseAnchor === id ? next[0] : baseAnchor };
  }
  return { selected: [...cur, id], anchor: baseAnchor };
}

/**
 * Shift 连续范围：基于当前可见排序 orderedIds（s.threads 的顺序，即搜索结果/当前页所见顺序）。
 * 有效锚点 = anchor（若可见）?? 锚点为空时取 selected 末项 ?? id。
 * 锚点或目标不在可见集 → 退化为 [id] 且 anchor=id。
 * 否则覆盖为 slice(lo, hi+1)；anchor 保持有效锚点（连续 Shift 从同锚扩展）。
 */
export function rangeSelection(
  selected: number[],
  anchor: number | null,
  id: number,
  orderedIds: number[],
): SelectionOutcome {
  const cur = uniq(selected);
  const fallbackAnchor =
    anchor != null && orderedIds.includes(anchor)
      ? anchor
      : cur.length > 0
        ? cur[cur.length - 1]
        : null;
  const ai = fallbackAnchor != null ? orderedIds.indexOf(fallbackAnchor) : -1;
  const ti = orderedIds.indexOf(id);
  if (ai === -1 || ti === -1) {
    return { selected: [id], anchor: id };
  }
  const [lo, hi] = ai <= ti ? [ai, ti] : [ti, ai];
  return { selected: orderedIds.slice(lo, hi + 1), anchor: fallbackAnchor };
}

/** 重新加载 / 切换视图后：剔除不在可见集的选中项，并按 visibleIds 顺序去重输出 */
export function pruneSelection(selected: number[], visibleIds: number[]): number[] {
  const wanted = new Set(selected);
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of visibleIds) {
    if (wanted.has(id) && !seen.has(id)) {
      seen.add(id);
      out.push(id);
    }
  }
  return out;
}

/**
 * 拖拽源解析：拖拽行在选中集内 → 全部选中（可按可见顺序 orderedIds 排序）；否则仅该行单条。
 */
export function resolveDragIds(
  selected: number[],
  rowId: number,
  orderedIds?: number[],
): number[] {
  if (!selected.includes(rowId)) return [rowId];
  const all = uniq(selected);
  if (orderedIds && orderedIds.length > 0) return orderByVisible(all, orderedIds);
  return all;
}

/**
 * 文件夹拖放目标校验（纯函数）。
 * 顺序：目标缺失 not-found → 不可选（\Noselect/虚拟容器）container →
 * 跨账号（含混合账号选中集）cross-account → 源夹 = 目标 same-folder →
 * remote 映射缺失（源或目标）no-remote → 允许（同账号可选文件夹：自定义/收件箱/归档/垃圾/已删除）。
 */
export function canDropOnFolder(
  source: DropSourceInfo | null | undefined,
  target: DropTargetFolder | null | undefined,
): DropCheckResult {
  if (!target || typeof target.id !== "number" || !Number.isFinite(target.id)) {
    return { allowed: false, denyReason: "not-found" };
  }
  if (target.isSelectable === false) {
    return { allowed: false, denyReason: "container" };
  }
  if (!source || source.accountIds.length === 0) {
    return { allowed: false, denyReason: "not-found" };
  }
  const accounts = uniq(source.accountIds);
  if (accounts.length !== 1 || accounts[0] !== target.accountId) {
    return { allowed: false, denyReason: "cross-account" };
  }
  if (source.folderIds.includes(target.id)) {
    return { allowed: false, denyReason: "same-folder" };
  }
  const targetRemote = typeof target.remoteName === "string" ? target.remoteName.trim() : "";
  if (source.remoteMissing === true || targetRemote.length === 0) {
    return { allowed: false, denyReason: "no-remote" };
  }
  return { allowed: true };
}

/** 构造拖拽 payload：JSON { v: 1, threadIds }（去重、仅有限数字；空集返回 threadIds: []） */
export function buildDragPayload(threadIds: number[]): string {
  return JSON.stringify({ v: DRAG_PAYLOAD_VERSION, threadIds: uniq(threadIds) });
}

/**
 * 解析拖拽 payload：
 * - JSON { v: 1, threadIds: number[] } → ids
 * - 兼容旧格式：纯数字字符串（如 "42"）→ [42]
 * - 非法 / 未知版本 / 空串 → []（不抛错）
 */
export function parseDragPayload(raw: string): number[] {
  const text = (raw ?? "").trim();
  if (!text) return [];
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed === "number") {
      return Number.isFinite(parsed) ? [parsed] : [];
    }
    if (parsed && typeof parsed === "object") {
      const obj = parsed as { v?: unknown; threadIds?: unknown };
      if (obj.v === DRAG_PAYLOAD_VERSION && Array.isArray(obj.threadIds)) {
        return uniq(
          obj.threadIds.filter(
            (x): x is number => typeof x === "number" && Number.isFinite(x),
          ),
        );
      }
    }
    return [];
  } catch {
    // 旧格式：单数字 id 字符串
    if (/^-?\d+$/.test(text)) {
      const n = Number(text);
      return Number.isFinite(n) ? [n] : [];
    }
    return [];
  }
}

/** 行未读判定（与 ThreadList 渲染条件同口径）：sent/trash 强制已读观感；readSet 命中视为已读 */
export function isRowUnread(
  th: Pick<ThreadSummaryDto, "threadId" | "unreadCount">,
  readSet: Record<number, true>,
  forceRead: boolean,
): boolean {
  return !forceRead && th.unreadCount > 0 && readSet[th.threadId] === undefined;
}

// ── 0.8.22 相关改进：列宽把手 vs 行拖拽命中区分 ─────────────────────────
// 冲突背景：相关改进 的列分隔线（.col-divider）是绝对定位于 .threadlist 的
// 兄弟覆盖层（width 7px、margin-left:-3px、z-index:6，见 styles.css），与行
// draggable=true 的 HTML5 拖拽在分隔线 ±3.5px 内重叠。事件层解法是覆盖层拦截
// mousedown（dragBoundary 内 preventDefault+stopPropagation），行 dragstart
// 不会从把手区域发起；本函数把同一几何判定做成纯函数供单测锁定（防止后续
// 改 CSS 宽度 / z-index / 锚点算法时静默破坏该区分）。

/** 把手命中半宽（px）：CSS .col-divider 宽 7px、margin-left:-3px ⇒ 中线 ±3.5px；取整半宽 3 保证 7px 带内必命中、带外必不命中 */
export const THREAD_DIVIDER_HIT_HALF_PX = 3;

/**
 * 按 x（相对 .threadlist 左缘，px）判按压命中：分隔线把手（列宽拖拽）还是行（邮件拖拽源）。
 * dividerCenters 为各分隔线中线 x（相对同一边缘，来自 threadDividerAnchors 的调用方换算；
 * null = 该分隔线未渲染，如列表为空）。任一线 |x - center| ≤ half → "divider"，否则 "row"。
 */
export function classifyListPressHit(
  x: number,
  dividerCenters: Array<number | null>,
  half: number = THREAD_DIVIDER_HIT_HALF_PX,
): "divider" | "row" {
  if (!Number.isFinite(x)) return "row";
  for (const c of dividerCenters) {
    if (c == null || !Number.isFinite(c)) continue;
    if (Math.abs(x - c) <= half) return "divider";
  }
  return "row";
}
