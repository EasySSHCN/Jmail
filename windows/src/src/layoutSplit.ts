// 分隔栏拖动布局计算（纯函数，无 DOM/无 store 依赖）。
// 口径（2026-12-19 项目负责人 实测缺陷修复）：
//   - 拖动某一分隔栏只重分配它两侧相邻两栏的像素尺寸；另一侧栏吸收增量；
//   - 外侧边界 / 其它分隔栏位置保持不动（总可用像素守恒）；
//   - 每栏按自身最小宽/高 clamp，clamp 后增量不足部分不转嫁给第三栏；
//   - 持久化仍是 ui-config 的独立字段（sidebarWidth/readerWidth/readerHeight/
//     threadColWidths.from/time/size），不共享比例、不写总宽。

/** 两栏像素重分配输入：a 为左/上栏，b 为右/下栏，delta>0 表示分隔栏向右/下移动（a 增、b 减）。 */
export interface SplitPairOptions {
  minA?: number;
  minB?: number;
  maxA?: number;
  maxB?: number;
}

export interface PairSizes {
  a: number;
  b: number;
  /** 实际生效的 delta（clamp 后）。 */
  appliedDelta: number;
}

function finiteOr(v: number | undefined, fallback: number): number {
  return typeof v === "number" && Number.isFinite(v) ? v : fallback;
}

/**
 * 只重分配相邻两栏：a + b 守恒，a 吸收 delta，b 反向吸收。
 * clamp 顺序：最小宽/高优先，其次 max；若总宽不足以同时满足两栏 min，
 * 优先保住 a 的 min，b 退到总宽剩余（不产生负数）。
 */
export function splitPair(a: number, b: number, delta: number, opts: SplitPairOptions = {}): PairSizes {
  const minA = Math.max(0, finiteOr(opts.minA, 0));
  const minB = Math.max(0, finiteOr(opts.minB, 0));
  const total = Math.max(0, Math.round(finiteOr(a, 0) + finiteOr(b, 0)));
  const baseA = Math.max(0, Math.min(total, Math.round(finiteOr(a, 0))));

  const effMinA = Math.min(minA, total);
  const effMinB = Math.min(minB, Math.max(0, total - effMinA));
  let lo = effMinA;
  let hi = Math.max(effMinA, total - effMinB);

  if (typeof opts.maxA === "number" && Number.isFinite(opts.maxA)) hi = Math.min(hi, opts.maxA);
  if (typeof opts.maxB === "number" && Number.isFinite(opts.maxB)) lo = Math.max(lo, total - opts.maxB);
  // 总可用像素不足或 max 互相冲突时，回退到仅最小宽约束，保证不会出现负尺寸/越界。
  if (lo > hi) {
    lo = effMinA;
    hi = Math.max(effMinA, total - effMinB);
  }

  const requested = baseA + finiteOr(delta, 0);
  let newA = Math.round(Math.min(hi, Math.max(lo, requested)));
  newA = Math.min(hi, Math.max(lo, newA));
  const newB = total - newA;
  return { a: newA, b: newB, appliedDelta: newA - baseA };
}

/** 列表列宽（主题列仍为 1fr 余量列，不单独持久化）。 */
export interface ThreadColWidths {
  from: number;
  time: number;
  size: number;
}

export type ThreadBoundary = "from" | "time" | "size";

/** 列最小可读宽（与历史拖拽 clamp 一致：from 140 / 主题 240 / time 72 / size 56）。 */
export const THREAD_COL_MINS = { from: 140, subject: 240, time: 72, size: 56 } as const;
export const THREAD_COL_GAP = 10;
export const THREAD_PAD_X = 16;
export const THREAD_CHECK_WIDTH = 22;
/** 列表行/表头的内层最小宽度（对应 styles.css .threadlist .list-scroll > div min-width:560px）。 */
export const THREAD_PANE_MIN_WIDTH = 560;

export interface ThreadColumnLayout extends ThreadColWidths {
  check: number;
  subject: number;
  contentWidth: number;
  /** 主题列 1fr 可分配余量（未套 240 下限前的值）。 */
  flexRemainder: number;
}

/** 按容器像素宽度求四列实际尺寸：from / subject(1fr，下限 240) / time / size
 *（check 字段恒 0，仅保留兼容既有调用点）。 */
export function threadColumnLayout(
  containerWidth: number,
  _multiMode: boolean,
  w: ThreadColWidths,
): ThreadColumnLayout {
  const contentWidth = Math.max(THREAD_PANE_MIN_WIDTH, Math.round(finiteOr(containerWidth, 0)));
  // Foxmail 式多选：列表中不再渲染前置 checkbox 列，列宽/分隔线始终按无 check 列计算。
  const check = 0;
  const fixed = check + w.from + w.time + w.size + THREAD_PAD_X * 2 + THREAD_COL_GAP * 4;
  const flexRemainder = contentWidth - fixed;
  const subject = Math.max(THREAD_COL_MINS.subject, flexRemainder);
  return {
    check,
    from: w.from,
    subject,
    time: w.time,
    size: w.size,
    contentWidth,
    flexRemainder,
  };
}

export interface ThreadBoundaryPositions {
  from: number;
  time: number;
  size: number;
}

/** 三条分隔线中心线的 x 坐标（相对 .threadlist 左缘，含 16px 行内边距与 10px 列间距）。 */
export function threadBoundaryPositions(
  containerWidth: number,
  multiMode: boolean,
  w: ThreadColWidths,
): ThreadBoundaryPositions {
  const l = threadColumnLayout(containerWidth, multiMode, w);
  const from = THREAD_PAD_X + l.check + THREAD_COL_GAP + l.from + THREAD_COL_GAP / 2;
  const time = from + l.subject + THREAD_COL_GAP;
  const size = time + l.time + THREAD_COL_GAP;
  return { from, time, size };
}

/** 渲染用锚点：第一条用 left，第二/三条从右侧固定列反推 right（容器宽度变化时仍贴列边界）。 */
export function threadDividerAnchors(_multiMode: boolean, w: ThreadColWidths): { fromLeft: number; timeRight: number; sizeRight: number } {
  // 无前置 checkbox 列；保留参数仅为兼容既有调用点。
  const check = 0;
  return {
    fromLeft: THREAD_PAD_X + check + THREAD_COL_GAP + w.from + THREAD_COL_GAP / 2,
    timeRight: THREAD_PAD_X + w.size + THREAD_COL_GAP + w.time + THREAD_COL_GAP / 2,
    sizeRight: THREAD_PAD_X + w.size + THREAD_COL_GAP / 2,
  };
}

/**
 * 拖动列表列分隔栏：只改相邻两列。
 *   from（发件人|主题）: from 吸收 delta，subject 反向吸收；其余列不变。
 *   time（主题|时间）  : subject 吸收 delta，time 反向吸收；from/size 不变。
 *   size（时间|大小）  : time 吸收 delta，size 反向吸收；from/subject 不变
 *                        （time+size 守恒 ⇒ 左侧第二条分隔线位置不动）。
 * 起始两列以拖动开始时的 widths 与容器宽度计算，delta 为相对起点的像素位移，避免逐帧累积误差。
 */
export function resizeThreadColumns(
  containerWidth: number,
  multiMode: boolean,
  widths: ThreadColWidths,
  boundary: ThreadBoundary,
  delta: number,
): ThreadColWidths {
  const start: ThreadColWidths = { from: widths.from, time: widths.time, size: widths.size };
  const l = threadColumnLayout(containerWidth, multiMode, start);

  // 主题列被 1fr 下限 240 钉死（容器过窄/列太宽）时，from 与 time 的拖动都无法让主题列真实吸收增量：
  // 若继续改固定列，CSS 实际渲染会让下游分隔线跟着移动。此状态保持原样（size 边界仍可正常拖动）。
  if (boundary !== "size" && l.flexRemainder < THREAD_COL_MINS.subject) return start;

  if (boundary === "from") {
    const p = splitPair(l.from, l.subject, delta, {
      minA: THREAD_COL_MINS.from,
      minB: THREAD_COL_MINS.subject,
    });
    return { ...start, from: p.a };
  }
  if (boundary === "time") {
    const p = splitPair(l.subject, l.time, delta, {
      minA: THREAD_COL_MINS.subject,
      minB: THREAD_COL_MINS.time,
    });
    return { ...start, time: p.b };
  }
  const p = splitPair(l.time, l.size, delta, {
    minA: THREAD_COL_MINS.time,
    minB: THREAD_COL_MINS.size,
  });
  return { ...start, time: p.a, size: p.b };
}

/**
 * 双击适宽：把某一列设为 target 像素，同时仍只让相邻列吸收（不移动其它分隔线）。
 */
export function setThreadColumnTarget(
  containerWidth: number,
  multiMode: boolean,
  widths: ThreadColWidths,
  boundary: ThreadBoundary,
  target: number,
): ThreadColWidths {
  const t = Math.max(0, Math.round(finiteOr(target, 0)));
  if (boundary === "from") {
    return resizeThreadColumns(containerWidth, multiMode, widths, "from", t - widths.from);
  }
  if (boundary === "time") {
    // 分隔栏向右 delta ⇒ time 减 delta；要令 time=target，等价 delta = oldTime - target。
    return resizeThreadColumns(containerWidth, multiMode, widths, "time", widths.time - t);
  }
  // size 同理：size = oldSize - delta ⇒ delta = oldSize - target。
  return resizeThreadColumns(containerWidth, multiMode, widths, "size", widths.size - t);
}
