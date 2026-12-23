package com.jmail.app.ui.settings

import java.time.Instant
import java.time.ZoneOffset

/**
 * VIP 三态与账户上限判定的**纯函数**部分（零 Android 依赖 → `src/test` 可直接 JVM 单测）。
 *
 * 出处：VIP 方案 §9.4「Android：新增『设置 → VIP』页（复用三态：未激活/已激活/已过期）」+
 * §3.6「到期是**软降级**：`add_account` 只在新增时拦截，已有账户不会被删除、不会停止收发」。
 *
 * 把「怎么判态 / 怎么格式化日期 / 什么时候算到上限」从 Composable 里抽出来，是因为这三条
 * 判据会被真机取证与单测反复引用；写在 Composable 里就只能靠截图猜。
 */

/** VIP 页四态（core 的 `valid` + `expired` + `REVOKED:` 前缀组合而来，见 [vipUiStateOf]）。 */
enum class VipUiState {
    /** 未激活 / 码不对 / 本构建无公钥 —— 具体原因一律显示 core 的 message。 */
    INACTIVE,

    /** 有效期内（含永久码）。 */
    ACTIVE,

    /** 码本身验签通过但已过期：core 会同时给出 payload（可显示到期日）与 expired=true。 */
    EXPIRED,

    /** 已被吊销（S11 §11.3.6：验签通过但命中撤销表；core 文案以 `REVOKED:` 开头、
     *  expired 恒 false——吊销 ≠ 过期，UI 必须可区分，不得引导用户去「续费」）。 */
    REVOKED,
}

/** core verify_license 命中撤销表时的机读前缀（`core/crates/jmail-api/src/vip.rs`）。 */
const val VIP_REVOKED_PREFIX = "REVOKED:"

/**
 * 四态判定。
 *
 * `valid=true` 永远优先：core 在有效时把 `expired` 置 false，两者不可能同时为真，
 * 这里的顺序只是防御性写法（万一上游改了语义，也不会把已激活用户误显示成过期）。
 * `message` 传 null 时退化为旧三态（吊销判定依赖 core 文案前缀）。
 */
fun vipUiStateOf(valid: Boolean, expired: Boolean, message: String? = null): VipUiState = when {
    valid -> VipUiState.ACTIVE
    expired -> VipUiState.EXPIRED
    message != null && message.startsWith(VIP_REVOKED_PREFIX) -> VipUiState.REVOKED
    else -> VipUiState.INACTIVE
}

/**
 * unix 秒 → **人话日期** `yyyy-MM-dd`（UTC+8）。
 *
 * 为什么写死 UTC+8 而不取系统时区：core 的 `format_expiry_date` 就是 UTC+8
 * （`core/crates/jmail-api/src/vip.rs`），界面必须与 core 的 message 里那个日期**逐字一致**，
 * 否则同屏会出现「core 说 2027-12-15 / UI 说 2027-12-14」的自相矛盾。
 */
fun formatExpiryDate(unixSeconds: Long): String =
    Instant.ofEpochSecond(unixSeconds)
        .atOffset(ZoneOffset.ofHours(8))
        .toLocalDate()
        .toString() // LocalDate.toString() 即 ISO-8601：4 位年 + "-" + 月 + "-" + 日

/**
 * 是否**已达**账户上限（true = 不能再新增账户）。
 *
 * - `limit == null` → false：上限还没取到（启动首帧 / core 未就绪），此时一个字也不该提示；
 * - `limit < 0` → false：-1 = VIP 不限（VIP 方案 §9.4），**永不**出现「已达上限」；
 * - 其余 → `used >= limit`（免费档 limit=5 时行为与改造前一致）。
 */
fun isAtAccountLimit(limit: Long?, used: Int): Boolean =
    limit != null && limit >= 0 && used >= limit.toInt()

/** [isAtAccountLimit] 的反面（可新增账户）。 */
fun canAddAccount(limit: Long?, used: Int): Boolean = !isAtAccountLimit(limit, used)
