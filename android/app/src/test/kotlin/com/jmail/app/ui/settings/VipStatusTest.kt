package com.jmail.app.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * VIP 三态 / 到期日格式化 / 账户上限判据的纯 JVM 单测（无 Robolectric、无 Compose）。
 *
 * 为什么这些断言值得存在：这三条判据决定「VIP 用户会不会被自己的 UI 拦住」以及
 * 「界面上的到期日会不会和 core 的 message 打架」——都属真机一眼看不出的错，
 * 只能在纯函数层锁死。
 *
 * 到期日用例直接对齐 core 的孪生测试
 * （`core/crates/jmail-api/src/vip.rs` → `expiry_date_formats_utc8_calendar` /
 *  `expiry_date_uses_utc8_boundary`），两端同一个日期才算过。
 */
class VipStatusTest {

    // ── ① 四态判定（含 S11 吊销态）────────────────────────────────────

    @Test
    fun threeStateMapping() {
        assertEquals(VipUiState.ACTIVE, vipUiStateOf(valid = true, expired = false))
        assertEquals(VipUiState.EXPIRED, vipUiStateOf(valid = false, expired = true))
        assertEquals(VipUiState.INACTIVE, vipUiStateOf(valid = false, expired = false))
        // 防御性：上游若同时置 true，已激活优先（绝不能把有效用户显示成过期）
        assertEquals(VipUiState.ACTIVE, vipUiStateOf(valid = true, expired = true))
    }

    @Test
    fun revokedMappingUsesCoreMessagePrefix() {
        // S11 §11.3.6：core 命中撤销表 → valid=false / expired=false / 文案 REVOKED: 前缀
        assertEquals(
            VipUiState.REVOKED,
            vipUiStateOf(valid = false, expired = false, message = "REVOKED:该激活码已被吊销，请联系购买渠道（原因：leaked）"),
        )
        // 不传 message（旧三态调用面）→ 退化为 INACTIVE，不误判
        assertEquals(VipUiState.INACTIVE, vipUiStateOf(valid = false, expired = false, message = null))
        // 非 REVOKED 文案（如验签失败）→ 仍是 INACTIVE
        assertEquals(VipUiState.INACTIVE, vipUiStateOf(valid = false, expired = false, message = "激活码格式不对"))
        // 前缀必须精确匹配（小写/缺冒号不判吊销）
        assertEquals(VipUiState.INACTIVE, vipUiStateOf(valid = false, expired = false, message = "revoked:x"))
        assertEquals(VipUiState.INACTIVE, vipUiStateOf(valid = false, expired = false, message = "REVOKEDx"))
        // valid 优先：有效码即使带前缀也绝不能判吊销
        assertEquals(VipUiState.ACTIVE, vipUiStateOf(valid = true, expired = false, message = "REVOKED:x"))
    }

    // ── ② 到期日 = 人话日期（UTC+8，与 core 逐字一致）────────────────────

    @Test
    fun expiryDateFormatsUtc8Calendar() {
        // 2027-12-15T00:00:00Z（VIP 方案 §9.2 的示例日期）
        assertEquals("2027-12-15", formatExpiryDate(1_828_828_800))
        // 闰日：2028-02-29T12:00:00Z
        assertEquals("2028-02-29", formatExpiryDate(1_835_438_400))
        // 上一个闰日：2024-02-29T00:00:00Z
        assertEquals("2024-02-29", formatExpiryDate(1_709_164_800))
        // 非闰年的 2 月 28 日
        assertEquals("2027-02-28", formatExpiryDate(1_803_772_800))
        // 纪元起点
        assertEquals("1970-01-01", formatExpiryDate(0))
    }

    @Test
    fun expiryDateUsesUtc8DayBoundary() {
        // UTC+8 日界在 UTC 16:00：2024-02-29T16:00:00Z 起算次日
        assertEquals("2024-03-01", formatExpiryDate(1_709_222_400))
        // 前一秒仍是 UTC+8 的 2024-02-29（偏移方向没写反）
        assertEquals("2024-02-29", formatExpiryDate(1_709_222_399))
        // 2024-03-01T00:00:00Z 在 UTC+8 已是 08:00，日期不变
        assertEquals("2024-03-01", formatExpiryDate(1_709_251_200))
    }

    @Test
    fun expiryDateIsNotRawUnixSeconds() {
        // 反例断言：界面上不允许出现裸 unix 秒
        val formatted = formatExpiryDate(1_828_828_800)
        assertFalse(formatted.contains("1828828800"))
        assertEquals(10, formatted.length) // yyyy-MM-dd
    }

    // ── ③ 账户上限判据（-1 = 不限 / null = 未取到）──────────────────────

    @Test
    fun freeTierLimitBehavesAsBefore() {
        // 免费档 limit=5：4 个可加、5 个不可加（与改造前 used >= 5 判据一致）
        assertFalse(isAtAccountLimit(5, 4))
        assertTrue(canAddAccount(5, 4))
        assertTrue(isAtAccountLimit(5, 5))
        assertFalse(canAddAccount(5, 5))
        assertTrue(isAtAccountLimit(5, 6)) // 降级后超额的存量账户：依然「不能新增」
    }

    @Test
    fun vipUnlimitedNeverBlocks() {
        // -1 = 不限：任何账户数都不算「已达上限」，也就不该出现任何上限提示
        assertFalse(isAtAccountLimit(-1, 0))
        assertFalse(isAtAccountLimit(-1, 5))
        assertFalse(isAtAccountLimit(-1, 99))
        assertTrue(canAddAccount(-1, 99))
    }

    @Test
    fun unknownLimitNeverBlocks() {
        // null = 还没取到（启动首帧 / core 未就绪）：保守放行，绝不误报「已达上限」
        assertFalse(isAtAccountLimit(null, 0))
        assertFalse(isAtAccountLimit(null, 42))
        assertTrue(canAddAccount(null, 42))
    }
}
