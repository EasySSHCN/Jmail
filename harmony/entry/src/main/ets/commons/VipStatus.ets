/**
 * VIP 许可三态判定 / 到期日格式化 / 账户上限判据（**纯函数**，无 UI 无 IO 无 core 调用）。
 *
 * 为什么单独一文件：这三件事是唯一需要「逻辑正确性」的地方（三态分支、UTC+8 日期、-1 哨兵），
 * 抽出来便于逐条静态核对，也避免它们散落在 Pane 的 build() 里变成不可审的内联表达式。
 *
 * 口径来源（只读引用）：
 * - `core/crates/jmail-api/src/vip.rs`：`LicenseVerifyResult { valid, payload, message, expired }`、
 *   `format_expiry_date`（UTC+8）、`account_limit(is_vip, free_limit)`（VIP → -1）。
 * - `VIP/docs/VIP官网与授权系统设计方案-v1.md` §3.6（到期**软降级**：不删账户，只是不能新增）、
 *   §5.2（异常路径：码错 / 过期文案都来自 core，UI 不自造）。
 */

import { LicenseVerifyDto } from './core/JmailDtos';

/** 尚未取到状态（页面首帧）。 */
export const VIP_STATE_LOADING: string = 'loading';
/** 未激活（无码，或码无效/格式错）。 */
export const VIP_STATE_NONE: string = 'none';
/** 已激活且未过期。 */
export const VIP_STATE_ACTIVE: string = 'active';
/** 已激活过但当前已过期（core: valid=false && expired=true，payload 仍在）。 */
export const VIP_STATE_EXPIRED: string = 'expired';
/** 已被吊销（S11 §11.3.6：core: valid=false && expired=false && 文案 `REVOKED:` 前缀）。
 *  吊销 ≠ 过期：不得引导用户去「续费」，必须可区分展示。 */
export const VIP_STATE_REVOKED: string = 'revoked';

/** core verify_license 命中撤销表时的机读前缀（`core/crates/jmail-api/src/vip.rs`；S11 接口契约，
 *  与「core 展示措辞」不同——该前缀被 core 单测与接口文档双重锁定，可安全用于状态判定）。 */
export const VIP_REVOKED_PREFIX: string = 'REVOKED:';

/** 账户上限哨兵：-1 = 不限（core `effective_account_limit_ffi` 口径）。 */
export const ACCOUNT_LIMIT_UNLIMITED: number = -1;

/**
 * 四态判定（三态 + 吊销）。
 *
 * 判定顺序刻意如此：`valid` 优先级最高（已激活），再看 `expired`（过期但有历史 payload），
 * 再看 `REVOKED:` 前缀（吊销态，S11 接口契约——该前缀被 core 单测锁定，不是易变文案），
 * 其余一律「未激活」。普通失败文案（码错/验签失败）仍不参与判定。
 */
export function vipStateOf(r: LicenseVerifyDto): string {
  if (r.valid) {
    return VIP_STATE_ACTIVE;
  }
  if (r.expired) {
    return VIP_STATE_EXPIRED;
  }
  if (r.message && r.message.startsWith(VIP_REVOKED_PREFIX)) {
    return VIP_STATE_REVOKED;
  }
  return VIP_STATE_NONE;
}

/**
 * unix 秒 → **UTC+8** 的 `YYYY-MM-DD`。
 *
 * 与 core `vip::format_expiry_date` 同算法（先加 8 小时再按 UTC 取年月日），
 * 保证「App 里显示的日期」与「core message 里的日期」不会因时区口径不同而差一天。
 */
export function formatExpiryDate(unixSecs: number): string {
  const d = new Date((unixSecs + 8 * 3600) * 1000);
  const y: number = d.getUTCFullYear();
  const m: number = d.getUTCMonth() + 1;
  const day: number = d.getUTCDate();
  const mm: string = m < 10 ? `0${m}` : `${m}`;
  const dd: string = day < 10 ? `0${day}` : `${day}`;
  return `${y}-${mm}-${dd}`;
}

/**
 * 是否已达账户上限。
 *
 * `limit < 0`（-1 = 不限）**永不拦截** —— 这是方案 §9.4「VIP 激活后第 6 个账户可加」的判据本身，
 * 也是 T5「-1 → 不显示任何已达上限提示」的唯一开关。
 */
export function atAccountLimit(limit: number, accountCount: number): boolean {
  return limit >= 0 && accountCount >= limit;
}

/**
 * NAPI 返回值归一：字段缺省/类型不符一律收敛成可展示值。
 *
 * 防御的是「Rust 侧改了字段名但 .d.ts/ArkTS 没跟」这种手写镜像漂移：那种情况下
 * `valid` 会是 undefined，若直接当 boolean 用会走进奇怪分支；这里统一成 false/'' /null。
 * 用真值判断（不用 `!== undefined`）：ArkTS 静态检查下 `string | null` 与 `undefined`
 * 没有交集，显式比较会被类型检查拦下；真值判断同时覆盖 null / undefined / '' 三种缺省。
 */
export function normalizeLicense(raw: LicenseVerifyDto): LicenseVerifyDto {
  const email: string | null = raw.email ? raw.email : null;
  const expiresAt: number | null = raw.expiresAt ? raw.expiresAt : null;
  const message: string = raw.message ? raw.message : '';
  return {
    valid: raw.valid === true,
    message: message,
    expired: raw.expired === true,
    email: email,
    expiresAt: expiresAt
  };
}
