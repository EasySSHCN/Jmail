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

/** 横幅 notes 截断（默认 80 字符 + 省略号；trim 后再截）。 */
export function truncateNotes(notes: string, max = 80): string {
  const n = notes.trim();
  if (n.length <= max) return n;
  return n.slice(0, max) + "…";
}
