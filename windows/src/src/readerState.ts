// Windows 阅读区残留修复（2026-12-24）：阅读选择生命周期纯函数模块。
// 无 React / Tauri / DOM 依赖：store.ts 与 ReaderPane 共用同一份语义，verify 直接单测。
import type { MessageView, ThreadSummaryDto } from "./api/types";

/** 阅读区相关的最小状态切片（message 用完整 MessageView，便于直接作为 store 补丁） */
export interface ReaderStateSlice {
  selectedThreadId: number | null;
  message: MessageView | null;
  messageLoading: boolean;
  rawView: boolean;
}

/** 与 ThreadSummaryDto 兼容的最小会话引用（测试可用轻量对象） */
export interface ReaderThreadRef {
  threadId: number;
  lastMessageId: number;
}

export type ReaderViewMode = "empty" | "loading" | "message";

/** 空阅读态补丁：清掉选择、详情、加载态与原文态 */
export function clearReaderPatch(): Pick<
  ReaderStateSlice,
  "selectedThreadId" | "message" | "messageLoading" | "rawView"
> {
  return { selectedThreadId: null, message: null, messageLoading: false, rawView: false };
}

/** 阅读区布局可见性输入（App.tsx 与 verify 共用） */
export interface ReaderLayoutVisibilityInput {
  /** 是否处于列表多选态（相关改进：多选只清内容，不参与显隐） */
  multiMode: boolean;
  readerLayout: "right" | "bottom" | "list";
  readerCollapsed: boolean;
}

/** 阅读区布局可见性：reader-wrap 与折叠边条互斥显示 */
export interface ReaderLayoutVisibility {
  readerShown: boolean;
  edgeShown: boolean;
}

/**
 * 2026-12-27 相关改进：多选时阅读区布局/分栏/宽度/可见性不变。
 * 显隐只由 readerLayout / readerCollapsed 决定（right/bottom 且未折叠 → 显示阅读区；
 * 折叠 → 显示边条；仅列表布局 → 两者都不显示）。`multiMode` 不参与显隐计算——
 * 多选态只清空阅读内容（selectedThreadId/message 清空后 ReaderPane 显示空态占位），
 * 分栏/宽度/ReaderResizer 均保持；退出多选或单选打开邮件后内容恢复。
 */
export function readerLayoutVisibility(input: ReaderLayoutVisibilityInput): ReaderLayoutVisibility {
  const readerShown = input.readerLayout !== "list" && !input.readerCollapsed;
  const edgeShown = input.readerLayout !== "list" && input.readerCollapsed;
  return { readerShown, edgeShown };
}

/** 折叠边条（.reader-edge）点击展开的纯状态迁移（App.tsx expandReader 共用）。
 *  多选态点边条 = 退出多选并展开；非多选态只展开。list 布局本就不渲染边条。 */
export interface ReaderExpandTransition {
  clearMultiSelect: boolean;
  readerCollapsed: boolean;
}

export function planReaderExpand(input: { multiMode: boolean }): ReaderExpandTransition {
  return { clearMultiSelect: input.multiMode, readerCollapsed: false };
}

/** 当前列表里是否存在该会话 */
export function threadInList(
  selectedThreadId: number | null,
  threads: readonly ReaderThreadRef[],
): boolean {
  return selectedThreadId != null && threads.some((t) => t.threadId === selectedThreadId);
}

/**
 * 阅读区渲染视图态（以「选择 + 当前可见列表 + 详情」联合判定）：
 * - 无选中 → empty（即使 message 仍有残留）
 * - 选中会话不在当前列表 → empty
 * - 加载中且会话在列表 → loading
 * - 详情缺失或 message.record.id 不等于会话 lastMessageId → empty（不得把旧详情当缓存命中）
 * - 否则 → message
 */
export function resolveReaderView(input: {
  selectedThreadId: number | null;
  message: Pick<MessageView, "record"> | null;
  messageLoading: boolean;
  threads: readonly ReaderThreadRef[];
}): ReaderViewMode {
  const { selectedThreadId, message, messageLoading, threads } = input;
  if (selectedThreadId == null) return "empty";
  const thread = threads.find((t) => t.threadId === selectedThreadId);
  if (!thread) return "empty";
  if (messageLoading) return "loading";
  if (!message) return "empty";
  if (message.record.id !== thread.lastMessageId) return "empty";
  return "message";
}

/**
 * 列表刷新后的阅读选择对账：
 * - 当前无选中但仍有 message/加载态残留 → 清空残留；
 * - 选中会话不在新列表（含列表为空）→ 清空；
 * - 会话仍在且加载中 → 保留加载态（在途请求完成时会再校验）；
 * - 会话仍在但详情缺失/不匹配该行邮件 → 清空；
 * - 会话仍在且详情匹配 → 保持（返回空补丁）。
 */
export function reconcileReaderAfterList(
  state: ReaderStateSlice,
  threads: readonly ReaderThreadRef[],
): Partial<ReaderStateSlice> {
  if (state.selectedThreadId == null) {
    const hasResidue =
      state.message != null || state.messageLoading || state.rawView;
    return hasResidue ? clearReaderPatch() : {};
  }
  const thread = threads.find((t) => t.threadId === state.selectedThreadId);
  if (!thread) return clearReaderPatch();
  if (state.messageLoading) return {};
  if (!state.message || state.message.record.id !== thread.lastMessageId) {
    return clearReaderPatch();
  }
  return {};
}

/** 被删除的邮件 id 命中当前详情时清空阅读选择（否则返回空补丁） */
export function clearReaderIfMessageDeleted(
  state: ReaderStateSlice,
  deletedMessageIds: readonly number[],
): Partial<ReaderStateSlice> {
  if (state.message == null) return {};
  return deletedMessageIds.includes(state.message.record.id)
    ? clearReaderPatch()
    : {};
}

/** 当前选中会话是否在被影响的会话集合内（移动/垃圾等批量操作用） */
export function selectedThreadIn(
  selectedThreadId: number | null,
  affectedThreadIds: readonly number[],
): boolean {
  return selectedThreadId != null && affectedThreadIds.includes(selectedThreadId);
}

// 编译期形状约束：ThreadSummaryDto 可直接作为 ReaderThreadRef 列表使用
type _ThreadListCheck = readonly ThreadSummaryDto[] extends readonly ReaderThreadRef[]
  ? true
  : never;
export type ReaderThreadListCheck = _ThreadListCheck;
