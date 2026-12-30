/**
 * 账号抽屉排序纯逻辑（Common / 无 ArkUI 依赖）。
 *
 * 存储口径：Preferences 键 accountOrderV1 保存 accountId 的 JSON 数组（见 AccountOrderPrefs.ets）。
 * 合并口径：已保存顺序中仍存在的账号按保存顺序在前；新账号按核心返回顺序追加末尾；
 * 已删除账号的 id 在合并时剔除（调用方写回清理结果）。
 * 本文件全部函数只操作 number[]，便于 Node 测试直接抽取求值。
 */

/** 解析持久化 JSON 数组（非法/非数组/含非整数项全部丢弃；去重，保留首次出现顺序）。 */
export function parseAccountOrder(raw: string): number[] {
  const out: number[] = [];
  if (raw === '') {
    return out;
  }
  let value: number[] = [];
  try {
    const parsed = JSON.parse(raw) as number[];
    if (!Array.isArray(parsed)) {
      return out;
    }
    value = parsed;
  } catch (e) {
    return out;
  }
  for (let i = 0; i < value.length; i++) {
    const id = value[i];
    if (typeof id === 'number' && Number.isInteger(id) && id >= 0 && out.indexOf(id) < 0) {
      out.push(id);
    }
  }
  return out;
}

/** 序列化 accountId 顺序为 JSON 数组字符串（只保留合法非负整数、去重）。 */
export function serializeAccountOrder(order: number[]): string {
  const clean: number[] = [];
  for (let i = 0; i < order.length; i++) {
    const id = order[i];
    if (Number.isInteger(id) && id >= 0 && clean.indexOf(id) < 0) {
      clean.push(id);
    }
  }
  return JSON.stringify(clean);
}

/**
 * 合并已保存顺序与当前实际账号列表：
 * 1) 已保存顺序里仍在实际列表中的 id 按保存顺序保留（去重）；
 * 2) 实际列表中未出现在已保存顺序里的 id（新账号）按实际列表顺序追加末尾；
 * 3) 实际列表中已不存在的 id（已删除账号）不进入结果。
 */
export function mergeAccountOrder(saved: number[], actualIds: number[]): number[] {
  const out: number[] = [];
  for (let i = 0; i < saved.length; i++) {
    const id = saved[i];
    if (Number.isInteger(id) && id >= 0 && actualIds.indexOf(id) >= 0 && out.indexOf(id) < 0) {
      out.push(id);
    }
  }
  for (let i = 0; i < actualIds.length; i++) {
    const id = actualIds[i];
    if (Number.isInteger(id) && id >= 0 && out.indexOf(id) < 0) {
      out.push(id);
    }
  }
  return out;
}

/** 从顺序中移除指定账号 id（返回新数组）。 */
export function removeAccountFromOrder(order: number[], accountId: number): number[] {
  const out: number[] = [];
  for (let i = 0; i < order.length; i++) {
    if (order[i] !== accountId) {
      out.push(order[i]);
    }
  }
  return out;
}

/** 将 fromIndex 处账号移动到 toIndex（返回新数组；越界或相同索引时原样复制返回）。 */
export function moveAccountOrder(order: number[], fromIndex: number, toIndex: number): number[] {
  const next: number[] = [];
  for (let i = 0; i < order.length; i++) {
    next.push(order[i]);
  }
  if (fromIndex < 0 || toIndex < 0 || fromIndex >= next.length || toIndex >= next.length ||
    fromIndex === toIndex) {
    return next;
  }
  const moved = next.splice(fromIndex, 1)[0];
  next.splice(toIndex, 0, moved);
  return next;
}

/** 两个顺序是否逐项一致（持久化/写回判据）。 */
export function sameAccountOrder(left: number[], right: number[]): boolean {
  if (left.length !== right.length) {
    return false;
  }
  for (let i = 0; i < left.length; i++) {
    if (left[i] !== right[i]) {
      return false;
    }
  }
  return true;
}
