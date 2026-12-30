// 新邮件浮动提醒（相关改进）纯逻辑——设计 §1.2 / §2.2。
//  - buildMailAlertPayload：按 §2.1 Rust MailAlertPayload 契约（serde camelCase）逐字段构建；
//  - MailAlertQueue：800ms 合并窗、同 messageId 去重、同一时刻只展示一条、后续排队
//    最多 3 批、溢出合并进最后一排；notifyOn=false 不入队；展示失败回调只触发一次
//    （壳侧据此回退系统通知，同一条邮件不双弹）。
// 本模块不依赖 Tauri/React，时间源与调度均可注入，便于纯逻辑断言。

export type MailAlertLang = "zh" | "zh-TW" | "en";
export type MailAlertTheme = "light" | "dark";

/** 与 Rust `MailAlertPayload`（commands.rs，serde rename_all = "camelCase"）逐字段一致 */
export interface MailAlertPayload {
  accountId: number;
  folderId: number | null;
  threadId: number | null;
  messageId: number | null;
  accountEmail: string;
  sender: string;
  subject: string;
  /** 同批除展示邮件外的其余新邮件数（u32） */
  extraCount: number;
  /** 当前未读合计（u32） */
  totalUnread: number;
  /** zh | zh-TW | en */
  lang: string;
  /** light | dark */
  theme: string;
}

/** 壳侧 `mail-alert-open` → 主窗定位目标（camelCase） */
export interface MailAlertOpenPayload {
  accountId: number;
  folderId: number | null;
  threadId: number | null;
  messageId: number | null;
}

/** 队列内部的一封新邮件（展示所需最小字段；receivedAt=0 表示仅计数占位） */
export interface MailAlertMessage {
  messageId: number;
  accountId: number;
  folderId: number | null;
  threadId: number | null;
  accountEmail: string;
  sender: string;
  subject: string;
  receivedAt: number;
}

export interface MailAlertBatch {
  /** 同批去重后全部新邮件（最新在前） */
  items: MailAlertMessage[];
  /** 展示邮件 = 最新一封 */
  display: MailAlertMessage;
  /** 其余新邮件数 = items.length - 1 */
  extraCount: number;
}

export interface SyncAlertEventLike {
  state: string;
  newMailIds?: readonly number[];
}

export interface BuildMailAlertPayloadOptions {
  extraCount: number;
  totalUnread: number;
  lang: MailAlertLang;
  theme: MailAlertTheme;
}

// 时间常量与设计 §1.2 对齐（单测/静态断言锚点）
export const MAIL_ALERT_MERGE_MS = 800;
export const MAIL_ALERT_MAX_BATCHES = 3;
export const MAIL_ALERT_ENTER_MS = 420;
export const MAIL_ALERT_VISIBLE_MS = 6000;
export const MAIL_ALERT_EXIT_MS = 220;
export const MAIL_ALERT_HOLD_MS = MAIL_ALERT_VISIBLE_MS + MAIL_ALERT_EXIT_MS;
/** 主窗队列推进时刻：提醒窗 6s+220ms 自行隐藏后再留 80ms 余量，避免与新一批 show 竞态 */
export const MAIL_ALERT_QUEUE_ADVANCE_MS = MAIL_ALERT_HOLD_MS + 80;

function isPositiveId(v: unknown): v is number {
  return typeof v === "number" && Number.isInteger(v) && v > 0;
}

function clampU32(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n) || n <= 0) return 0;
  return Math.min(Math.floor(n), 0xffffffff);
}

/** sync-all-state 事件 → 可入队的新邮件 id（仅 done、开关开；去重、剔除非法 id，保序） */
export function newMailIdsForAlert(ev: SyncAlertEventLike, notifyOn: boolean): number[] {
  if (!notifyOn || ev.state !== "done") return [];
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of ev.newMailIds ?? []) {
    if (!isPositiveId(id) || seen.has(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
}

/** 单封新邮件 + 批次计数 → §2.1 固定 payload */
export function buildMailAlertPayload(
  message: MailAlertMessage,
  opts: BuildMailAlertPayloadOptions,
): MailAlertPayload {
  return {
    accountId: message.accountId,
    folderId: message.folderId ?? null,
    threadId: message.threadId ?? null,
    messageId: message.messageId ?? null,
    accountEmail: message.accountEmail || "",
    sender: message.sender || message.accountEmail || "",
    subject: message.subject ?? "",
    extraCount: clampU32(opts.extraCount),
    totalUnread: clampU32(opts.totalUnread),
    lang: opts.lang,
    theme: opts.theme,
  };
}

/** 合并/去重一批邮件：同 messageId 只留一条（后入覆盖先入），按 receivedAt 最新在前（同刻后入优先） */
export function makeMailAlertBatch(items: readonly MailAlertMessage[]): MailAlertBatch | null {
  const byId = new Map<number, { msg: MailAlertMessage; seq: number }>();
  let seq = 0;
  for (const raw of items) {
    if (!raw || !isPositiveId(raw.messageId)) continue;
    byId.set(raw.messageId, {
      msg: {
        messageId: raw.messageId,
        accountId: raw.accountId,
        folderId: raw.folderId ?? null,
        threadId: raw.threadId ?? null,
        accountEmail: raw.accountEmail ?? "",
        sender: raw.sender ?? "",
        subject: raw.subject ?? "",
        receivedAt: Number.isFinite(raw.receivedAt) ? raw.receivedAt : 0,
      },
      seq: seq++,
    });
  }
  if (byId.size === 0) return null;
  const ordered = [...byId.values()]
    .sort((a, b) => b.msg.receivedAt - a.msg.receivedAt || b.seq - a.seq)
    .map((x) => x.msg);
  return { items: ordered, display: ordered[0], extraCount: ordered.length - 1 };
}

export interface MailAlertQueueOptions {
  /** 合并窗（默认 800ms，自首封到达起算，不因后续到达顺延） */
  mergeMs?: number;
  /** 排队批数上限（默认 3；溢出合并进最后一排） */
  maxBatches?: number;
  /** 当前批展示时长（默认 6300ms = 6000+220+80） */
  displayMs?: number;
  /** 当前时刻（默认 Date.now；测试注入虚拟时钟） */
  now?: () => number;
  schedule?: (fn: () => void, delayMs: number) => unknown;
  cancel?: (handle: unknown) => void;
  isEnabled?: () => boolean;
  /** 批次 → 展示 payload（返回 null = 本批无有效展示，自动跳过） */
  buildPayload: (batch: MailAlertBatch) => MailAlertPayload | null;
  /** 展示一条（Promise 拒绝 = 显示失败） */
  show: (payload: MailAlertPayload, batch: MailAlertBatch) => void | Promise<void>;
  /** 显示失败回退（同一批只触发一次） */
  onShowFailed?: (payload: MailAlertPayload, batch: MailAlertBatch, error: unknown) => void;
}

export class MailAlertQueue {
  private readonly mergeMs: number;
  private readonly maxBatches: number;
  private readonly displayMs: number;
  private readonly nowFn: () => number;
  private readonly failedBatches = new WeakSet<MailAlertBatch>();
  /** 当前合并窗内的邮件（已去重） */
  private pending: MailAlertMessage[] = [];
  private pendingTimer: unknown = null;
  /** 已完成合并、等待展示的批（FIFO；上限 maxBatches，溢出并入最后一排） */
  private batches: MailAlertBatch[] = [];
  private activePayload: MailAlertPayload | null = null;
  private activeBatchRef: MailAlertBatch | null = null;
  private activeTimer: unknown = null;
  /** 已接收过的 messageId（跨合并窗/跨批去重；避免同一条邮件重复提醒） */
  private readonly seen = new Set<number>();
  private disposed = false;

  constructor(private readonly opts: MailAlertQueueOptions) {
    this.mergeMs = Math.max(0, opts.mergeMs ?? MAIL_ALERT_MERGE_MS);
    this.maxBatches = Math.max(1, Math.floor(opts.maxBatches ?? MAIL_ALERT_MAX_BATCHES));
    this.displayMs = Math.max(0, opts.displayMs ?? MAIL_ALERT_QUEUE_ADVANCE_MS);
    this.nowFn = opts.now ?? (() => Date.now());
  }

  private enabled(): boolean {
    if (this.disposed) return false;
    return this.opts.isEnabled ? this.opts.isEnabled() : true;
  }

  private schedule(fn: () => void, delayMs: number): unknown {
    if (this.opts.schedule) return this.opts.schedule(fn, delayMs);
    return setTimeout(fn, delayMs) as unknown;
  }

  private cancel(handle: unknown): void {
    if (handle == null) return;
    if (this.opts.cancel) this.opts.cancel(handle);
    else clearTimeout(handle as ReturnType<typeof setTimeout>);
  }

  /**
   * 入队一批新到达邮件（去重后进入 800ms 合并窗；notifyOn=false 直接丢弃）。
   * r6i-7 FAIL①：合并窗锚定「邮件到达时刻」（arrivedAt）而非「入队执行时刻」——
   * 入队前的 getMessage IPC 拖延会让入队时刻漂移进下一批的合并窗，把两批独立
   * 到达（间隔 >1s）的邮件错误合并（实测 5 批被两两合并成 3 条提醒）。
   * 未传 arrivedAt 时回退为当前时刻（行为与旧版一致）。
   */
  enqueue(messages: readonly MailAlertMessage[], opts?: { arrivedAt?: number }): void {
    if (!this.enabled()) return;
    const accepted: MailAlertMessage[] = [];
    for (const raw of messages) {
      if (!raw || !isPositiveId(raw.messageId) || this.seen.has(raw.messageId)) continue;
      this.seen.add(raw.messageId);
      accepted.push(raw);
    }
    if (accepted.length === 0) return;
    this.pending.push(...accepted);
    if (this.pendingTimer == null) {
      const arrivedAt = opts?.arrivedAt ?? this.nowFn();
      // 首封到达 + mergeMs 到点；入队拖延时 delay 收缩（≥0），窗口不因 IPC 慢而错位顺延
      const delayMs = Math.max(0, arrivedAt + this.mergeMs - this.nowFn());
      this.pendingTimer = this.schedule(() => {
        this.pendingTimer = null;
        this.flush();
      }, delayMs);
    }
  }

  /** 立即结束当前合并窗（测试/清理用；定时器到期亦调用） */
  flush(): void {
    if (this.pendingTimer != null) {
      this.cancel(this.pendingTimer);
      this.pendingTimer = null;
    }
    if (!this.enabled()) {
      this.pending = [];
      return;
    }
    if (this.pending.length === 0) return;
    const batch = makeMailAlertBatch(this.pending);
    this.pending = [];
    if (!batch) return;
    this.enqueueReadyBatch(batch);
  }

  private enqueueReadyBatch(batch: MailAlertBatch): void {
    if (this.activeBatchRef == null && this.batches.length === 0) {
      this.showBatch(batch);
      return;
    }
    if (this.batches.length < this.maxBatches) {
      this.batches.push(batch);
      return;
    }
    // 溢出：合并进最后一排（仍保持排队上限 maxBatches）
    const last = this.batches.length - 1;
    const merged = makeMailAlertBatch([...this.batches[last].items, ...batch.items]);
    if (merged) this.batches[last] = merged;
  }

  private notifyShowFailed(payload: MailAlertPayload, batch: MailAlertBatch, error: unknown): void {
    if (this.failedBatches.has(batch)) return;
    this.failedBatches.add(batch);
    if (this.opts.onShowFailed) this.opts.onShowFailed(payload, batch, error);
  }

  private showBatch(batch: MailAlertBatch): void {
    if (!this.enabled()) {
      this.dropAll();
      return;
    }
    const payload = this.opts.buildPayload(batch);
    if (!payload) {
      this.advance();
      return;
    }
    this.activeBatchRef = batch;
    this.activePayload = payload;
    const scheduleAdvance = (): void => {
      this.activeTimer = this.schedule(() => {
        this.activeTimer = null;
        if (this.activeBatchRef === batch) this.completeActive();
      }, this.displayMs);
    };
    let result: void | Promise<void>;
    try {
      result = this.opts.show(payload, batch);
    } catch (error) {
      this.notifyShowFailed(payload, batch, error);
      result = undefined;
    }
    if (result && typeof (result as Promise<void>).then === "function") {
      void (result as Promise<void>).then(
        () => {
          // r6i-7 FAIL①：推进计时自「投递完成」起算——displayMs=6300 覆盖提醒窗从
          // 渲染起的 6000+220 退出链（80ms 余量），保证下一批 show 前上一条已隐藏，
          // 不再因投递延迟吃掉余量导致两条提醒在可见性上无缝拼接（实测 alert 可见
          // 12529ms = 两次展示被并成一段）。批已被外部推进时不再补计时。
          if (this.activeBatchRef === batch && this.activeTimer == null) scheduleAdvance();
        },
        (error: unknown) => {
          // 只在仍是当前批时回退（避免已推进的旧批迟到失败重复提醒）
          if (this.activeBatchRef === batch) this.notifyShowFailed(payload, batch, error);
          if (this.activeBatchRef === batch && this.activeTimer == null) scheduleAdvance();
        },
      );
    } else {
      scheduleAdvance();
    }
  }

  /** 结束当前展示并推进到下一排队批（测试可直接调用；展示计时到期亦调用） */
  completeActive(): void {
    if (this.activeTimer != null) {
      this.cancel(this.activeTimer);
      this.activeTimer = null;
    }
    this.activeBatchRef = null;
    this.activePayload = null;
    this.advance();
  }

  private advance(): void {
    if (!this.enabled()) {
      this.dropAll();
      return;
    }
    const next = this.batches.shift();
    if (next) this.showBatch(next);
  }

  private dropAll(): void {
    this.clear();
  }

  /** 丢弃待合并/排队/当前展示（不清空 seen 去重历史） */
  clear(): void {
    if (this.pendingTimer != null) {
      this.cancel(this.pendingTimer);
      this.pendingTimer = null;
    }
    if (this.activeTimer != null) {
      this.cancel(this.activeTimer);
      this.activeTimer = null;
    }
    this.pending = [];
    this.batches = [];
    this.activeBatchRef = null;
    this.activePayload = null;
  }

  /** 应用退出/测试清理 */
  dispose(): void {
    this.disposed = true;
    this.clear();
    this.seen.clear();
  }

  active(): MailAlertPayload | null {
    return this.activePayload ? { ...this.activePayload } : null;
  }

  activeBatch(): MailAlertBatch | null {
    return this.activeBatchRef;
  }

  queuedCount(): number {
    return this.batches.length;
  }

  pendingCount(): number {
    return this.pending.length;
  }

  isIdle(): boolean {
    return (
      this.activeBatchRef == null &&
      this.batches.length === 0 &&
      this.pending.length === 0 &&
      this.pendingTimer == null &&
      this.activeTimer == null
    );
  }

  seenCount(): number {
    return this.seen.size;
  }
}
