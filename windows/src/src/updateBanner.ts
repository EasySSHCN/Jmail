// 项目负责人 2026-12-14：主界面「新版本横幅」共享状态源（参照 EasySSH showUpdateBanner +
// initUpdater 机制：启动 3s 后首检 + 周期静默检查）。
// 状态单一来源：设置页手动「检查更新」与主界面定时检查共用一把互斥锁与一份结果
// ——手动触发后横幅同步亮起，且不会因两条调度链并发而双份请求。
// 纯判定逻辑在 updateLogic.ts（可被行为断言脚本独立编译验证）。
// 0.8.15 修复（updater-rc 定位）：
// ① 启动 auto=on 一律 3s 首检；每次 fire 后重排下一次（周期复查）；成功才写
//    lastCheckAt，失败退避重试 + 日志（console + data\error-log.txt）不再静默；
// ② auto 开关运行时生效（setAutoUpdateEnabled 落盘 + 启停调度 + 共享状态）；
// ③ 升级入口统一（startUpgrade）：横幅/设置页共用共享 upgrade store。
import React from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, onUpdateProgress, onUpdateResult } from "./api/client";
import {
  createAutoUpdateRuntime,
  createUpdateCheckRunner,
  upgradeFromProgress,
  upgradeFromResult,
  upgradeRunning,
  UPGRADE_IDLE,
  type UpdateInfo,
  type UpgradeUiState,
} from "./updateLogic";

type BannerState = {
  info: UpdateInfo | null;
  show: boolean;
  closable: boolean;
  checking: boolean;
  /** 0.8.15：auto 开关的共享状态（设置页读取，切换即时启停调度） */
  autoUpdate: boolean;
  /** R-20261214-008：升级进度共享状态（横幅关闭不销毁，重开恢复进度态） */
  upgrade: UpgradeUiState;
};

const AUTO_KEY = "jmail.updater.auto";
const LAST_CHECK_KEY = "jmail.updater.lastCheckAt";

function readAutoUpdateEnabled(): boolean {
  try {
    return localStorage.getItem(AUTO_KEY) !== "0";
  } catch {
    return true; // 存储不可用 → 默认开启自动检查（与 App 原口径一致）
  }
}

let state: BannerState = {
  info: null,
  show: false,
  closable: false,
  checking: false,
  autoUpdate: readAutoUpdateEnabled(),
  upgrade: UPGRADE_IDLE,
};
const listeners = new Set<() => void>();
function setState(patch: Partial<BannerState>) {
  state = { ...state, ...patch };
  for (const l of listeners) l();
}

function readIgnored(): string {
  try {
    return localStorage.getItem("jmail.updater.ignored") ?? "";
  } catch {
    return ""; // 存储不可用 → 视为未忽略任何版本
  }
}

function readLastCheckAt(): number {
  try {
    return Number(localStorage.getItem(LAST_CHECK_KEY) ?? "0") || 0;
  } catch {
    return 0; // 存储不可用 → 视为从未检查
  }
}

/** 失败日志：console.error + 尽力落盘 data\error-log.txt（非 Tauri 环境仅 console）。 */
function logUpdaterError(stage: string, e: unknown): void {
  const detail = e instanceof Error ? e.stack ?? e.message : String(e);
  const msg = `[jmail][updater] ${stage}: ${detail}`;
  console.error(msg);
  try {
    const stamp = new Date().toISOString();
    void invoke("write_error_log", { message: `[${stamp}] ${msg.slice(0, 4000)}` }).catch(
      () => void 0,
    );
  } catch {
    /* 诊断通道自身异常不打扰功能 */
  }
}

/** 共享检查执行器：mutex + auto 10s 合并守卫（内存 lastAttemptAt）+ 成功才写
 * lastCheckAt + 失败回调日志。设置页手动与主界面定时共用。 */
const bannerCheckRunner = createUpdateCheckRunner({
  now: () => Date.now(),
  checkUpdate: () => api.checkUpdate(),
  readIgnored,
  writeLastCheckAt: (at) => {
    try {
      localStorage.setItem(LAST_CHECK_KEY, String(at));
    } catch {
      /* 存储不可用静默 */
    }
  },
  onChecking: (checking) => setState({ checking }),
  onResult: (info, d) => setState({ info, show: d.show, closable: d.closable }),
  onError: (e) => logUpdaterError("check failed", e),
});

/** 共享检查入口：设置页手动触发与主界面定时触发共用。
 * - 互斥：进行中时直接返回当前状态（不并发双发）；
 * - auto=true（定时静默路径）：距上次尝试 <10s 视为刚查过，跳过（内存 lastAttemptAt，
 *   不再依赖 lastCheckAt，避免失败后 10s 窗口错乱）；手动（无 auto）绕过该守卫；
 * - 失败向上抛出（设置页据此显示 fail 态；执行器已写日志，不再静默）；
 * - 成功后落 lastCheckAt 并按 ignored/forced 判定横幅可见性。 */
export async function checkForUpdateShared(opts?: { auto?: boolean }): Promise<UpdateInfo | null> {
  return bannerCheckRunner.check(opts);
}

/** 关闭横幅：普通版本写「忽略此版本」记忆并隐藏；forced 不可关（升级动线不可
 * 关闭，W42 D-08）——调用方不渲染关闭钮，这里再兜底拒绝。
 * R-20261214-008：升级进行中关闭 = 仅隐藏（不写忽略记忆，避免后台升级完成后
 * 横幅被忽略记忆压住）；进度/终态事件会把 show 置回 true，重开即恢复进度态。 */
export function dismissBanner(): void {
  if (!state.info || state.info.forced) return;
  if (state.upgrade.status === "running") {
    setState({ show: false });
    return;
  }
  try {
    localStorage.setItem("jmail.updater.ignored", state.info.version);
  } catch {
    /* 存储不可用静默 */
  }
  setState({ show: false });
}

// ── R-20261214-008：横幅内嵌升级（perform_update → update-progress/-result）──
let eventsAttached = false;
let lastStartToken = 0;

/** 一次性订阅升级事件流（幂等；UpdateBanner useEffect 调用）。
 * progress 期间把 show 置回 true：用户升级中关过横幅（后台继续），收到下一条
 * 进度即恢复可见并继续展示进度态；终态 ok=done（壳侧随后 swap 重启），
 * !ok=failed（横幅转失败文案 + 官网手动下载降级链接）。 */
export function attachUpdateEvents(): () => void {
  if (eventsAttached) return () => void 0;
  eventsAttached = true;
  const unsubs: Array<() => void> = [];
  void onUpdateProgress((ev) => {
    setState({
      upgrade: upgradeFromProgress(state.upgrade, ev),
      show: state.info != null,
    });
  }).then((u) => unsubs.push(u));
  void onUpdateResult((ev) => {
    setState({ upgrade: upgradeFromResult(state.upgrade, ev) });
  }).then((u) => unsubs.push(u));
  return () => {
    for (const u of unsubs) u();
    eventsAttached = false;
  };
}

/** 升级入口（横幅/设置页共用）：进行中重复点击无效（守卫）；percent 从 null
 * （不定态）起步，由 progress 事件驱动。Promise 拒绝仅兜底（终态由
 * update-result 事件落 store）；事件未达（极端时序）500ms 后复位为失败态。 */
export function startUpgrade(): void {
  if (upgradeRunning(state.upgrade)) return;
  lastStartToken++;
  const token = lastStartToken;
  setState({ upgrade: { ...UPGRADE_IDLE, status: "running", phase: "check" }, show: true });
  void api.performUpdate().catch((e) => {
    // 终态兜底：若 500ms 内仍 running（事件未达），按失败收口
    window.setTimeout(() => {
      if (token === lastStartToken && upgradeRunning(state.upgrade)) {
        setState({
          upgrade: {
            status: "failed",
            percent: null,
            phase: "unknown",
            message: typeof e === "string" ? e : String(e),
            manualFallback: true,
          },
        });
      }
    }, 500);
  });
}

/** 横幅「点击升级」入口（语义别名，与设置页 startUpgrade 同一条共享动线）。 */
export function startUpgradeFromBanner(): void {
  startUpgrade();
}

/** 订阅升级进度状态（与横幅共享 store 同源）。 */
export function useUpgradeState(): UpgradeUiState {
  return React.useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => state.upgrade,
  );
}

/** 订阅横幅状态（useSyncExternalStore；与 zustand 无耦合，独立微型 store）。 */
export function useUpdateBanner(): BannerState {
  return React.useSyncExternalStore(
    (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => state,
  );
}

/** 自动检查运行时：调度核心在 updateLogic.ts（可 fake timers 单测），这里接真实
 * window.setTimeout / localStorage / 共享检查入口；失败回调写日志。 */
const autoUpdateRuntime = createAutoUpdateRuntime({
  isEnabled: readAutoUpdateEnabled,
  now: () => Date.now(),
  setTimeout: (fn, ms) => window.setTimeout(fn, ms),
  clearTimeout: (h) => window.clearTimeout(h as number),
  getLastCheckAt: readLastCheckAt,
  check: () => checkForUpdateShared({ auto: true }).then(() => undefined),
  onError: (e) => logUpdaterError("auto check failed; retry scheduled", e),
});

/** 启动自动检查（App 在 auto=on 时调用）：一律 3s 首检（历史 lastCheckAt 未过期
 * 也不压制启动首检）；每次 fire 后重排下一次（成功按 interval，失败短退避）；
 * 返回清理函数。auto=off 时不排任何定时器。 */
export function startAutoUpdateCheck(intervalHours: number): () => void {
  return autoUpdateRuntime.start(intervalHours);
}

/** 设置页 auto 开关（运行时生效）：落 localStorage + 共享状态 + 立即启停调度。 */
export function setAutoUpdateEnabled(enabled: boolean, intervalHours: number): void {
  try {
    localStorage.setItem(AUTO_KEY, enabled ? "1" : "0");
  } catch {
    /* 存储不可用仍按运行时开关生效 */
  }
  autoUpdateRuntime.setEnabled(enabled, intervalHours);
  setState({ autoUpdate: enabled });
}
