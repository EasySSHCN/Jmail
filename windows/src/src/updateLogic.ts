// LB 2026-12-14：更新横幅纯判定逻辑（无 Tauri/React 依赖）。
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
