// 项目负责人 2026-12-14：更新横幅纯判定逻辑（无 Tauri/React 依赖）。
// 独立成文件的理由：行为断言脚本（verify/updateBanner.assert.ts）用 tsc 单独编译
// 本文件 + 断言文件后由 node 执行，不牵入 @tauri-apps 依赖；且替身形状用
// satisfies UpdateInfo 类型约束，与真实门面 api.checkUpdate（client.ts L166-168）
// 返回 {version, notes, url, forced, minVersion} | null 逐层一致（W42 D-08）。

/** 更新信息——与真实门面 api.checkUpdate 的返回形状逐字段一致（client.ts L166-168）。 */
export interface UpdateInfo {
  version: string;
  notes: string;
  url: string;
  forced: boolean;
  minVersion: string;
}

export type BannerDecision = { show: boolean; closable: boolean };

/** 横幅可见性判定：有新版且未被忽略即显示；forced（低于强更线）无视忽略记忆，
 * 且不可关闭（W42 D-08 升级动线不可关闭同口径）。info=null（无新版）→ 不显示。 */
export function decideBanner(info: UpdateInfo | null, ignored: string): BannerDecision {
  if (!info) return { show: false, closable: false };
  const show = info.forced || info.version !== ignored;
  return { show, closable: !info.forced };
}

// ── R-20261214-008：横幅内嵌升级进度（纯状态映射，参照 XDownload 横幅 UX）──
// XDownload 参照要点（XDownload/web/dist/app.js UPDPROG-20261209 renderUpdProgress）：
// ① 横幅内嵌细进度条：percent 已知=确定进度（宽度=百分比）；总大小未知=不定态滚动条；
// ② 阶段文案机 stage→短文案（checking/verifying/replacing/restarting/done）；
// ③ done="升级完成 ✓"；failed=红色进度条 + 短失败文案 + "可重试/官网手动下载"；
// ④ 升级期间按钮禁用（防重复点击），失败后重新启用。
// 本文件只做「事件 payload → UI 状态」的纯映射；副作用订阅在 updateBanner.ts。

/** 升级进度事件 payload——与壳侧 update-progress 事件（client.ts）形状一致。 */
export interface UpdateProgressPayload {
  phase: string;
  percent: number | null;
  message: string;
}
/** 升级终态事件 payload——与壳侧 update-result 事件形状一致。 */
export interface UpdateResultPayload {
  ok: boolean;
  phase: string;
  message: string;
  manualFallback: boolean;
}

export type UpgradeStatus = "idle" | "running" | "done" | "failed";

/** 横幅升级 UI 状态（共享 store 持有；关闭横幅不销毁，重开恢复）。 */
export interface UpgradeUiState {
  status: UpgradeStatus;
  percent: number | null;
  phase: string;
  message: string;
  manualFallback: boolean;
}

export const UPGRADE_IDLE: UpgradeUiState = {
  status: "idle",
  percent: null,
  phase: "",
  message: "",
  manualFallback: false,
};

/** 进度事件 → UI 状态。percent=null ⇒ 不定态（XDownload 同款）。
 * 终态（done/failed）不被后续迟到 progress 打回 running；running 期间 show 恢复由
 * updateBanner.ts 负责（这里只算状态）。 */
export function upgradeFromProgress(
  prev: UpgradeUiState,
  ev: UpdateProgressPayload,
): UpgradeUiState {
  if (prev.status === "done" || prev.status === "failed") return prev;
  const percent =
    typeof ev.percent === "number" && Number.isFinite(ev.percent)
      ? Math.max(0, Math.min(100, ev.percent))
      : null;
  return {
    status: "running",
    percent,
    phase: ev.phase.toLowerCase(),
    message: ev.message,
    manualFallback: false,
  };
}

/** 终态事件 → UI 状态。ok=true ⇢ done（percent=100）；否则 failed + manualFallback。 */
export function upgradeFromResult(prev: UpgradeUiState, ev: UpdateResultPayload): UpgradeUiState {
  if (ev.ok) {
    return { status: "done", percent: 100, phase: "done", message: ev.message, manualFallback: false };
  }
  return {
    status: "failed",
    percent: prev.status === "running" ? prev.percent : null,
    phase: ev.phase.toLowerCase(),
    message: ev.message,
    manualFallback: true, // 失败一律提供官网手动下载兜底
  };
}

/** 升级是否进行中（重复点击守卫：进行中再次点击无效）。 */
export function upgradeRunning(u: UpgradeUiState): boolean {
  return u.status === "running";
}

/** 横幅 notes 截断（默认 80 字符 + 省略号；trim 后再截）。 */
export function truncateNotes(notes: string, max = 80): string {
  const n = notes.trim();
  if (n.length <= max) return n;
  return n.slice(0, max) + "…";
}

/** 设置页/横幅共用的升级进度视图（两边都读共享 upgrade store，不再各持一套本地状态）。 */
export interface UpgradeProgressView {
  /** 是否渲染进度条（running / done） */
  showBar: boolean;
  percent: number | null;
  /** 进度条渲染宽度（%）：percent=null 不定态时给最小可见宽度 3% */
  widthPercent: number;
  /** 是否渲染状态文案行（running / done / failed） */
  showStatus: boolean;
  failed: boolean;
  manualFallback: boolean;
}

export function upgradeProgressView(u: UpgradeUiState): UpgradeProgressView {
  const running = u.status === "running";
  const done = u.status === "done";
  const failed = u.status === "failed";
  const percent =
    typeof u.percent === "number" && Number.isFinite(u.percent)
      ? Math.max(0, Math.min(100, u.percent))
      : null;
  return {
    showBar: running || done,
    percent,
    widthPercent: Math.max(3, percent ?? 0),
    showStatus: running || done || failed,
    failed,
    manualFallback: failed && u.manualFallback,
  };
}

// ── 0.8.15：自动检查调度（纯函数 + 可注入时钟的调度器，verify 脚本用 fake timers 验证）──
export const AUTO_FIRST_CHECK_DELAY_MS = 3_000; // 启动首检固定 3s（不被历史 lastCheckAt 压制）
export const AUTO_MIN_DELAY_MS = 1_000;
export const AUTO_RETRY_BASE_MS = 60_000;
export const AUTO_RETRY_CAP_MS = 15 * 60_000;
export const AUTO_CHECK_GUARD_MS = 10_000;

/** 复查间隔（小时）→ 毫秒；非法/过小值按 1 小时钳制（与设置页原口径一致）。 */
export function normalizeCheckIntervalMs(intervalHours: number): number {
  const h = Number.isFinite(intervalHours) ? Math.max(1, intervalHours) : 1;
  return h * 3_600_000;
}

/** 成功检查后的下一次自动检查延迟（锚定 lastCheckAt）。
 * 启动首检固定 3s 由调度器直接排，这里只用于每次 fire 完成后的重排。 */
export function nextAutoCheckDelay(lastCheckAt: number, now: number, intervalHours: number): number {
  const ivMs = normalizeCheckIntervalMs(intervalHours);
  if (!Number.isFinite(lastCheckAt) || lastCheckAt <= 0) return AUTO_FIRST_CHECK_DELAY_MS;
  return Math.max(AUTO_MIN_DELAY_MS, lastCheckAt + ivMs - now);
}

/** 失败后的退避重试延迟：1min 起指数退避，封顶 min(15min, 复查间隔)。 */
export function nextAutoCheckRetryDelay(failures: number, intervalHours: number): number {
  const ivMs = normalizeCheckIntervalMs(intervalHours);
  const cap = Math.min(AUTO_RETRY_CAP_MS, ivMs);
  const n = Math.max(1, Math.floor(Number.isFinite(failures) ? failures : 1));
  const backoff = AUTO_RETRY_BASE_MS * Math.pow(2, Math.min(n - 1, 20));
  return Math.max(AUTO_MIN_DELAY_MS, Math.min(cap, backoff));
}

/** 调度器依赖（全部可注入：window/localStorage 副作用在 updateBanner.ts 接线，便于单测）。 */
export interface AutoCheckClock {
  now(): number;
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
  getLastCheckAt(): number;
  check(): Promise<unknown>;
  onError?(err: unknown): void;
}

export interface AutoCheckScheduler {
  stop(): void;
  setIntervalHours(hours: number): void;
  isActive(): boolean;
}

/** 自动检查调度器：
 * - 启动首检固定 3s，不看历史 lastCheckAt；
 * - 每次 fire 完成（成功/失败）都重排下一次，不再只排一次；
 * - 成功：按 lastCheckAt + interval 重排；失败：按短退避重试并回调 onError（不静默）；
 * - stop 后清掉定时器，不再排。 */
export function startAutoCheckScheduler(
  clock: AutoCheckClock,
  intervalHours: number,
): AutoCheckScheduler {
  const clampH = (h: number): number => (Number.isFinite(h) ? Math.max(1, h) : 1);
  let intervalH = clampH(intervalHours);
  let stopped = false;
  let inFlight = false;
  let failures = 0;
  let timer: unknown = undefined;

  const clearTimer = (): void => {
    if (timer !== undefined) {
      clock.clearTimeout(timer);
      timer = undefined;
    }
  };
  const schedule = (delay: number): void => {
    clearTimer();
    if (stopped) return;
    timer = clock.setTimeout(() => {
      timer = undefined;
      void fire();
    }, delay);
  };
  const fire = async (): Promise<void> => {
    if (stopped) return;
    inFlight = true;
    try {
      await clock.check();
      inFlight = false;
      if (stopped) return;
      failures = 0;
      schedule(nextAutoCheckDelay(clock.getLastCheckAt(), clock.now(), intervalH));
    } catch (err) {
      inFlight = false;
      if (stopped) return;
      failures += 1;
      try {
        clock.onError?.(err);
      } catch {
        /* 日志回调自身异常不得中断重试调度 */
      }
      schedule(nextAutoCheckRetryDelay(failures, intervalH));
    }
  };

  schedule(AUTO_FIRST_CHECK_DELAY_MS);
  return {
    stop(): void {
      stopped = true;
      clearTimer();
    },
    setIntervalHours(hours: number): void {
      const h = clampH(hours);
      if (h === intervalH) return;
      intervalH = h;
      if (!stopped && !inFlight) {
        schedule(nextAutoCheckDelay(clock.getLastCheckAt(), clock.now(), intervalH));
      }
    },
    isActive: () => !stopped,
  };
}

export interface AutoUpdateRuntime {
  /** App 挂载/自动检查开启时调用；auto 关闭时不排定时器并返回空清理函数。 */
  start(intervalHours: number): () => void;
  /** 设置页 auto 开关运行时生效：开→启动/续用调度；关→立即停调度。 */
  setEnabled(enabled: boolean, intervalHours: number): void;
  stop(): void;
  isActive(): boolean;
}

export interface AutoUpdateRuntimeDeps extends AutoCheckClock {
  isEnabled(): boolean;
}

export function createAutoUpdateRuntime(deps: AutoUpdateRuntimeDeps): AutoUpdateRuntime {
  let scheduler: AutoCheckScheduler | null = null;
  let pendingStop: unknown = undefined;
  const cancelPendingStop = (): void => {
    if (pendingStop !== undefined) {
      deps.clearTimeout(pendingStop);
      pendingStop = undefined;
    }
  };
  const stopNow = (): void => {
    cancelPendingStop();
    if (scheduler) {
      scheduler.stop();
      scheduler = null;
    }
  };
  const ensureStarted = (hours: number): void => {
    if (scheduler) {
      scheduler.setIntervalHours(hours);
      return;
    }
    scheduler = startAutoCheckScheduler(deps, hours);
  };
  /** React effect cleanup 延迟一拍再停：若同 tick 内新 effect 再次 start（如复查间隔
   * 变更），保留原调度只更新间隔，不重新做 3s 首检；真正 unmount/关闭 auto 会停。 */
  const makeCleanup = (): (() => void) => {
    return () => {
      if (pendingStop !== undefined) return;
      pendingStop = deps.setTimeout(() => {
        pendingStop = undefined;
        stopNow();
      }, 0);
    };
  };
  return {
    start(intervalHours: number): () => void {
      if (!deps.isEnabled()) {
        stopNow();
        return () => void 0;
      }
      // 同 tick 内 cleanup→start（如复查间隔变更）：取消延迟停止，保留原调度
      cancelPendingStop();
      ensureStarted(intervalHours);
      return makeCleanup();
    },
    setEnabled(enabled: boolean, intervalHours: number): void {
      if (!enabled) {
        stopNow();
        return;
      }
      // 显式开启：调用方（updateBanner.setAutoUpdateEnabled）已先落盘，这里直接起调度
      cancelPendingStop();
      ensureStarted(intervalHours);
    },
    stop: stopNow,
    isActive: () => scheduler !== null,
  };
}

/** 共享检查入口依赖（updateBanner.ts 注入真实 api/localStorage，verify 注入桩）。 */
export interface UpdateCheckRunnerDeps {
  now(): number;
  checkUpdate(): Promise<UpdateInfo | null>;
  readIgnored(): string;
  /** 仅成功时调用（失败不写 lastCheckAt，避免把复查窗口锁死） */
  writeLastCheckAt(at: number): void;
  onChecking?(checking: boolean): void;
  onResult?(info: UpdateInfo | null, decision: BannerDecision): void;
  /** 失败日志/上报回调（不再静默吞错） */
  onError?(err: unknown): void;
  autoGuardMs?: number;
}

export interface UpdateCheckRunner {
  /** auto=true：10s 内重复自动尝试合并跳过（内存 lastAttemptAt，不依赖 lastCheckAt）；
   * 手动调用（无 auto）绕过守卫。mutex 进行中直接返回当前结果。
   * 成功才落 lastCheckAt；失败向上抛出并回调 onError。 */
  check(opts?: { auto?: boolean }): Promise<UpdateInfo | null>;
  isChecking(): boolean;
  lastInfo(): UpdateInfo | null;
}

export function createUpdateCheckRunner(deps: UpdateCheckRunnerDeps): UpdateCheckRunner {
  let checking = false;
  let lastAttemptAt = 0;
  let lastInfo: UpdateInfo | null = null;
  return {
    isChecking: () => checking,
    lastInfo: () => lastInfo,
    async check(opts?: { auto?: boolean }): Promise<UpdateInfo | null> {
      if (checking) return lastInfo;
      const now = deps.now();
      const guardMs = deps.autoGuardMs ?? AUTO_CHECK_GUARD_MS;
      if (opts?.auto && lastAttemptAt > 0 && now - lastAttemptAt < guardMs) return lastInfo;
      lastAttemptAt = now;
      checking = true;
      deps.onChecking?.(true);
      try {
        const r = await deps.checkUpdate();
        const ignored = deps.readIgnored();
        const info: UpdateInfo | null =
          r && r.version && (r.forced || r.version !== ignored) ? r : null;
        const decision = decideBanner(info, ignored);
        lastInfo = info;
        deps.onResult?.(info, decision);
        deps.writeLastCheckAt(deps.now()); // 成功才写 lastCheckAt
        return info;
      } catch (e) {
        deps.onError?.(e);
        throw e;
      } finally {
        checking = false;
        deps.onChecking?.(false);
      }
    },
  };
}
