// LB 2026-12-14：主界面「新版本横幅」共享状态源（参照 EasySSH showUpdateBanner +
// initUpdater 机制：启动 3s 后首检 + 周期静默检查）。
// 状态单一来源：设置页手动「检查更新」与主界面定时检查共用一把互斥锁与一份结果
// ——手动触发后横幅同步亮起，且不会因两条调度链并发而双份请求。
// 纯判定逻辑在 updateLogic.ts（可被行为断言脚本独立编译验证）。
import React from "react";
import { api, onUpdateProgress, onUpdateResult } from "./api/client";
import {
  decideBanner,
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
  /** R-20261214-008：升级进度共享状态（横幅关闭不销毁，重开恢复进度态） */
  upgrade: UpgradeUiState;
};

let state: BannerState = {
  info: null,
  show: false,
  closable: false,
  checking: false,
  upgrade: UPGRADE_IDLE,
};
const listeners = new Set<() => void>();
function setState(patch: Partial<BannerState>) {
  state = { ...state, ...patch };
  for (const l of listeners) l();
}

let checkingRef = false;

function readIgnored(): string {
  try {
    return localStorage.getItem("jmail.updater.ignored") ?? "";
  } catch {
    return ""; // 存储不可用 → 视为未忽略任何版本
  }
}

function writeLastCheckAt(): void {
  try {
    localStorage.setItem("jmail.updater.lastCheckAt", String(Date.now()));
  } catch {
    /* 存储不可用静默（与设置页原实现同口径） */
  }
}

/** 共享检查入口：设置页手动触发与主界面定时触发共用。
 * - 互斥：进行中时直接返回当前状态（不并发双发）；
 * - auto=true（定时静默路径）：距上次检查 <10s 视为刚查过，跳过（防两条调度链
 *   在间隔边界同时到期造成边界双发）；
 * - 失败向上抛出（设置页据此显示 fail 态；定时路径由调用方 .catch 静默）；
 * - 成功后落 lastCheckAt 并按 ignored/forced 判定横幅可见性。 */
export async function checkForUpdateShared(opts?: { auto?: boolean }): Promise<UpdateInfo | null> {
  if (checkingRef) return state.info;
  if (opts?.auto) {
    let last = 0;
    try {
      last = Number(localStorage.getItem("jmail.updater.lastCheckAt") ?? "0") || 0;
    } catch {
      /* 存储不可用 → 视为从未检查 */
    }
    if (last > 0 && Date.now() - last < 10_000) return state.info;
  }
  checkingRef = true;
  setState({ checking: true });
  try {
    const r = await api.checkUpdate();
    const ignored = readIgnored();
    const info: UpdateInfo | null =
      r && r.version && (r.forced || r.version !== ignored) ? r : null;
    const d = decideBanner(info, ignored);
    setState({ info, show: d.show, closable: d.closable, checking: false });
    return info;
  } catch (e) {
    setState({ checking: false });
    throw e;
  } finally {
    checkingRef = false;
    writeLastCheckAt();
  }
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

/** 横幅「点击升级」入口：进行中重复点击无效（守卫）；percent 从 null（不定态）
 * 起步，由 progress 事件驱动。Promise 拒绝仅兜底（终态由 update-result 事件落
 * store）；事件未达（极端时序）500ms 后复位为失败态。 */
export function startUpgradeFromBanner(): void {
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

/** 启动 3s 后首检 + 按 intervalHours 周期静默复查（计时锚定 lastCheckAt，与
 * 设置页原实现同口径——intervalH 变化只重排、不立即触发；失败静默）。 */
export function startAutoUpdateCheck(intervalHours: number): () => void {
  let cancelled = false;
  let timer = 0;
  const fire = () => {
    if (!cancelled) void checkForUpdateShared({ auto: true }).catch(() => void 0);
  };
  let last = 0;
  try {
    last = Number(localStorage.getItem("jmail.updater.lastCheckAt") ?? "0") || 0;
  } catch {
    /* 存储不可用 → 视为从未检查 */
  }
  const ivMs = Math.max(1, intervalHours) * 3600_000;
  if (last === 0 || Date.now() - last >= ivMs) {
    timer = window.setTimeout(fire, 3000);
  } else {
    timer = window.setTimeout(fire, Math.max(1000, last + ivMs - Date.now()));
  }
  return () => {
    cancelled = true;
    window.clearTimeout(timer);
  };
}
