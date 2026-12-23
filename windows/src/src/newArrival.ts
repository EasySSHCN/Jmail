// R-20261221-008：本次同步「新到达集合」纯函数（Windows 0.8.22）。
// 口径：
//  - 数据源：壳侧 sync-all-state done 事件 newMailIds（壳侧经既有 SyncProgressCallback
//    事件流聚合 core emit_new_message 的落库 rowid；store/UI 只消费本模块，禁直连）；
//  - 注入：done 且 newMailIds 非空 → 并集去重追加；failed/cancelled → 清空（与
//    「有失败不触发新邮件通知」同口径：失败轮不标新）；running/all_done → 不变；
//  - 消退：进入阅读（openThread 命中该邮件）→ 单个移除；切换文件夹/账号 → 全部清空；
//  - 行判定：thread.lastMessageId ∈ 集合 → 该行 new-arrival（新到达几乎总是线程
//    末条；线程中部落库的历史回灌不属于「本次到达」用户语义）。

/** sync-all-state 事件的最小形状（仅本模块关心的字段） */
export interface SyncArrivalEventLike {
  state: string;
  newMailIds?: readonly number[];
}

/** 去重并集（保持既有顺序在前，新到达按事件顺序追加） */
export function mergeArrivals(current: readonly number[], incoming: readonly number[]): number[] {
  const seen = new Set(current);
  const out = [...current];
  for (const id of incoming) {
    if (!Number.isInteger(id) || id <= 0 || seen.has(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
}

/** 事件注入：按状态决定新到达集合的下一个值 */
export function applyArrivalEvent(current: readonly number[], ev: SyncArrivalEventLike): number[] {
  if (ev.state === "done") {
    const ids = ev.newMailIds ?? [];
    return mergeArrivals(current, ids);
  }
  if (ev.state === "failed" || ev.state === "cancelled") return [];
  return [...current];
}

/** 进入阅读（打开该邮件）：单个消退；未命中返回原数组内容（新数组，便于 setState 语义统一） */
export function consumeArrival(current: readonly number[], messageId: number): number[] {
  return current.filter((id) => id !== messageId);
}

/** 切换文件夹/账号：全部消退 */
export function clearArrivals(): number[] {
  return [];
}

/** 行判定：thread 末条消息 id 命中本次到达集合 */
export function rowIsArrival(current: readonly number[], lastMessageId: number): boolean {
  return current.includes(lastMessageId);
}
