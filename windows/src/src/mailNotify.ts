// 2026-12-17 项目负责人：Windows「新邮件到达通知」核心逻辑（纯 TS、依赖全部可注入）。
// 口径：
//  1) 每账号一条「账号邮箱 + 您收到 N 封新邮件。」（标题=账号邮箱，正文=计数文案；
//     不含发件人/主题/正文）；
//  2) 一轮同步内按账号聚合：sync-all-state 的 done 事件只认壳侧 SyncReport.pulledNew
//     权威值；同账号同轮重复 done 不累加（取较大值），避免重复计；
//  3) 控频：同轮每账号只发一条；跨轮同账号 60s 冷却——冷却期内的新增计数先累积，
//     冷却到期合并成一条再发，连续同步不退化成逐封/逐轮轰炸；
//  4) 开关：finishRound/flush 都查 isEnabled()——「智能通知」关闭即丢弃本轮与
//     待发累积，不弹；
//  5) 点击：系统通知只携带「通知 id = 账号 id」（show 第三个参数）；点击事件由
//     tauri-plugin-notification 的 actionPerformed 取回（window.Notification 已被
//     插件的注入脚本接管，其 onclick 不入参，不能再依赖浏览器回调）；
//  6) 状态栏与气泡同源：snapshot()/onChange 输出与气泡同一套聚合结果（本轮每账号
//     新增 + 冷却待发合并），StatusBar 直接消费 total。
export interface SyncDoneLike {
  accountId: number;
  email: string;
  state: string;
  pulledNew: number;
}

export interface NewMailNotice {
  accountId: number;
  email: string;
  count: number;
}

export interface MailNotifySnapshot {
  /** 与气泡同源的总计数（各账号当前口径计数之和） */
  total: number;
  accounts: NewMailNotice[];
}

/** 通知插件 actionPerformed 事件的最小形状（@tauri-apps/plugin-notification 的 ActionPerformed 结构兼容） */
export interface NotifyActionLike {
  actionId: string;
  notification?: { id?: unknown } | null;
}

/** 2026-12-18：从通知插件 actionPerformed 事件解析账号 id。
 * 仅当点击通知正文（actionId="tap"）且通知 id 为正整数（发通知时写入 id=accountId）时有效。 */
export function accountIdFromNotificationAction(ev: NotifyActionLike): number | null {
  if (ev.actionId !== "tap") return null;
  const id = ev.notification?.id;
  return typeof id === "number" && Number.isInteger(id) && id > 0 ? id : null;
}

export interface MailNotifyOptions {
  /** 同账号两次通知的最小间隔（毫秒）；默认 60000 */
  cooldownMs?: number;
  now?: () => number;
  schedule?: (fn: () => void, delayMs: number) => unknown;
  cancel?: (handle: unknown) => void;
  /** 智能通知开关（关闭时不弹，并丢弃待发累积） */
  isEnabled: () => boolean;
  /** i18n 文案构造：返回 {title, body}（title=账号邮箱，body=计数文案） */
  format: (email: string, count: number) => { title: string; body: string };
  /** 发射系统通知：accountId 用作通知 id（点击 actionPerformed 据此回定位账号） */
  show: (title: string, body: string, accountId: number) => void;
  /** 计数快照变化（状态栏与气泡同源） */
  onChange?: (snapshot: MailNotifySnapshot) => void;
}

const DEFAULT_COOLDOWN_MS = 60_000;

export class MailNotifier {
  /** 本轮同步累积：accountId → {email, count} */
  private round = new Map<number, NewMailNotice>();
  /** 待发累积（冷却中或等待合并） */
  private deferred = new Map<number, NewMailNotice>();
  /** 每账号最近一次真正发通知的时刻 */
  private lastFired = new Map<number, number>();
  /** 状态栏口径：本轮合并后的每账号计数（含仍在冷却待发的累积） */
  private summary = new Map<number, NewMailNotice>();
  private timerHandle: unknown = null;
  private timerDueAt = Number.POSITIVE_INFINITY;

  constructor(private readonly opts: MailNotifyOptions) {}

  private now(): number {
    return (this.opts.now ?? Date.now)();
  }

  private cooldownMs(): number {
    const v = this.opts.cooldownMs ?? DEFAULT_COOLDOWN_MS;
    return v > 0 ? v : 0;
  }

  private schedule(fn: () => void, delayMs: number): void {
    const run = () => {
      this.timerHandle = null;
      this.timerDueAt = Number.POSITIVE_INFINITY;
      fn();
    };
    this.timerHandle = this.opts.schedule
      ? this.opts.schedule(run, delayMs)
      : (setTimeout(run, delayMs) as unknown);
  }

  private cancelTimer(): void {
    if (this.timerHandle === null) return;
    if (this.opts.cancel) this.opts.cancel(this.timerHandle);
    else clearTimeout(this.timerHandle as ReturnType<typeof setTimeout>);
    this.timerHandle = null;
    this.timerDueAt = Number.POSITIVE_INFINITY;
  }

  private clearDeferred(): void {
    this.deferred.clear();
    this.cancelTimer();
  }

  /** 状态栏快照：与气泡同一套聚合口径 */
  snapshot(): MailNotifySnapshot {
    const accounts = [...this.summary.values()].map((n) => ({ ...n }));
    return { total: accounts.reduce((acc, n) => acc + n.count, 0), accounts };
  }

  private emitChange(): void {
    if (this.opts.onChange) this.opts.onChange(this.snapshot());
  }

  /** 状态栏口径重建：只保留仍在冷却待发的累积（无则归零 = 已是最新） */
  private summaryFromDeferred(): void {
    this.summary.clear();
    for (const d of this.deferred.values()) this.summary.set(d.accountId, { ...d });
  }

  /** 新一轮同步开始：清空本轮累积（不触碰待发冷却累积）；状态栏口径同步清空 */
  beginRound(): void {
    this.round.clear();
    this.summary.clear();
    this.emitChange();
  }

  /** 消费一条 sync-all-state 事件：仅 done 且 pulledNew>0 计入本轮 */
  record(ev: SyncDoneLike): void {
    if (ev.state !== "done") return;
    if (!(ev.pulledNew > 0)) return;
    const email = ev.email || `账号 ${ev.accountId}`;
    const prev = this.round.get(ev.accountId);
    if (prev) {
      // 同账号同轮重复 done（重放/重复事件）：不重复累加，取权威较大值
      prev.count = Math.max(prev.count, ev.pulledNew);
      if (ev.email) prev.email = email;
    } else {
      this.round.set(ev.accountId, { accountId: ev.accountId, email, count: ev.pulledNew });
    }
  }

  /** 本轮同步失败/取消：丢弃本轮累积（既有口径：有失败不触发新邮件通知） */
  discardRound(): void {
    this.round.clear();
    this.summaryFromDeferred();
    this.emitChange();
  }

  /** 一轮同步收尾：按账号合并后进入冷却闸门（每账号至多一条） */
  finishRound(): void {
    const entries = [...this.round.values()];
    this.round.clear();
    if (entries.length === 0) {
      // 本轮无新增：状态栏口径只看仍在冷却待发的累积（无则 0 = 已是最新）
      this.summaryFromDeferred();
      this.emitChange();
      return;
    }
    if (!this.opts.isEnabled()) {
      // 通知关：不弹并丢弃待发；状态栏（应用内）仍按本轮新增显示
      this.clearDeferred();
      this.summary.clear();
      for (const e of entries) this.summary.set(e.accountId, { ...e });
      this.emitChange();
      return;
    }
    // 冷却窗口内合并计数：待发 + 本轮（同轮同账号已取 max 去重）
    const merged = new Map<number, NewMailNotice>();
    for (const e of entries) {
      const prev = this.deferred.get(e.accountId);
      merged.set(e.accountId, {
        accountId: e.accountId,
        email: e.email,
        count: (prev?.count ?? 0) + e.count,
      });
    }
    for (const [id, m] of merged) this.deferred.set(id, m);
    // 状态栏口径 = 本轮合并后的每账号计数 ∪ 仍在待发的其他账号（与气泡同源）
    this.summary.clear();
    for (const [id, n] of this.deferred) this.summary.set(id, { ...n });
    this.flush();
    this.emitChange();
  }

  private flush(): void {
    if (!this.opts.isEnabled()) {
      this.clearDeferred();
      return;
    }
    const now = this.now();
    const cooldown = this.cooldownMs();
    let nextAt = Number.POSITIVE_INFINITY;
    for (const [id, pending] of [...this.deferred]) {
      const last = this.lastFired.get(id);
      if (last !== undefined && now - last < cooldown) {
        nextAt = Math.min(nextAt, last + cooldown);
        continue;
      }
      this.deferred.delete(id);
      this.lastFired.set(id, now);
      const { title, body } = this.opts.format(pending.email, pending.count);
      // 通知 id = 账号 id：点击事件（插件 actionPerformed）据此切回该账号收件箱
      this.opts.show(title, body, id);
    }
    if (nextAt === Number.POSITIVE_INFINITY) {
      this.cancelTimer();
      return;
    }
    // 已有更早（或同时）的定时器则保持；更晚则改期到最早到期时刻
    if (this.timerHandle !== null && this.timerDueAt <= nextAt) return;
    this.cancelTimer();
    const delay = Math.max(0, nextAt - now);
    this.timerDueAt = nextAt;
    this.schedule(() => this.flush(), delay);
  }

  /** 应用退出/测试清理 */
  dispose(): void {
    this.round.clear();
    this.clearDeferred();
    this.lastFired.clear();
    this.summary.clear();
    this.emitChange();
  }
}
