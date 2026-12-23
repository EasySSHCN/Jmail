// P0（2026-12-23）：安全页 device 记录缺失识别（纯函数，便于单测）。
//
// 背景：设置 → 安全页加载设备时，core 的 register_device 在 upsert 后按账号回查设备记录，
// 若该 device_id 记录不存在（历史跨账号唯一键冲突/记录被清）会抛
//   StoreError::NotFound("device <id>") → 「存储层: not found: device <id>」
// 前端原先无条件 showError → 一进安全页就弹「出错了」。
// 这里只识别“设备记录不存在”这一类错误，其余存储/网络/协议错误一律不匹配（仍走正常报错）。

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  if (e && typeof e === "object" && "message" in e) {
    const m = (e as { message?: unknown }).message;
    if (typeof m === "string") return m;
  }
  return String(e);
}

/**
 * 是否为“设备记录不存在”类错误。
 * 覆盖 Rust 侧两种展示：
 *   - 「存储层: not found: device <id>」（StoreError 原文）
 *   - 「目标不存在: device <id>」（friendly 化后）
 * 兼容 device 标识带 `device_` 前缀的历史形态。
 */
export function isDeviceNotFoundError(e: unknown): boolean {
  const msg = errorText(e);
  return /(?:not\s+found\s*:|目标不存在\s*[:：])\s*device(?:[\s_]+|$)/i.test(msg);
}
