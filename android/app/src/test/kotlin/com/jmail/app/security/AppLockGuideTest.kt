package com.jmail.app.security

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * R-20261215-008（用例4）回归：无生物凭据时必须给可行动引导（跳系统设置），非死提示。
 */
class AppLockGuideTest {

    @Test
    fun withCredential_normalFlow_noGuide() {
        assertEquals(AppLockGuide.Action.NONE, AppLockGuide.resolve(hasCredential = true))
    }

    @Test
    fun withoutCredential_guideToSystemSettings() {
        assertEquals(AppLockGuide.Action.OPEN_SYSTEM_SETTINGS, AppLockGuide.resolve(hasCredential = false))
    }

    @Test
    fun settingsActions_matchSystemConstantValues() {
        // 与 android.provider.Settings 系统常量逐字一致（字面量绕开 android stub，
        // 使纯 JVM 单测可断言真实值）
        assertEquals("android.settings.SECURITY_SETTINGS", AppLockGuide.ACTION_SECURITY_SETTINGS)
        assertEquals("android.settings.SETTINGS", AppLockGuide.ACTION_SETTINGS)
    }
}
