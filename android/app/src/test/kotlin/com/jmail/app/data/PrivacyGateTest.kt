package com.jmail.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 隐私同意硬门禁单测（R-20261211-022）。
 *
 * 审计核心要求：**未同意时任何联网入口都必须关**，而且这条判定不能靠「通知权限」
 * 间接达成（通知权限在 Android 12 以下恒真）。
 */
class PrivacyGateTest {

    @Test
    fun notAccepted_blocksEverythingRegardlessOfOtherFlags() {
        // 三种外围组合都要一致 —— 未同意是绝对条件
        val cases = listOf(
            Triple(false, true, true),
            Triple(false, false, true),
            Triple(false, true, false),
        )
        for ((notifyGranted, realtime) in cases.map { it.second to it.third }) {
            val d = PrivacyGate.evaluate(
                privacyAccepted = false,
                notificationsGranted = notifyGranted,
                realtimeEnabled = realtime,
            )
            assertFalse("未同意不得注册周期 Worker", d.allowSyncWorker)
            assertFalse("未同意不得启动实时服务", d.allowIdleService)
            assertFalse("未同意不得进向导", d.allowWizard)
            assertFalse("未同意不得发起 core 网络调用", d.allowNetwork)
            assertTrue("未同意必须给可见提示", d.needConsentPrompt)
        }
    }

    @Test
    fun accepted_allowsWorkerAndNetwork() {
        val d = PrivacyGate.evaluate(true, notificationsGranted = true, realtimeEnabled = true)
        assertTrue(d.allowSyncWorker)
        assertTrue(d.allowNetwork)
        assertTrue(d.allowWizard)
        assertFalse(d.needConsentPrompt)
    }

    @Test
    fun acceptedButNoNotificationPermission_keepsWorkerBlocksForegroundService() {
        // 前台服务必须有常驻通知（05 §5.2），无通知权限则不起服务；但周期同步不受影响
        val d = PrivacyGate.evaluate(true, notificationsGranted = false, realtimeEnabled = true)
        assertTrue(d.allowSyncWorker)
        assertFalse(d.allowIdleService)
    }

    @Test
    fun acceptedButRealtimeOff_blocksForegroundService() {
        val d = PrivacyGate.evaluate(true, notificationsGranted = true, realtimeEnabled = false)
        assertTrue(d.allowSyncWorker)
        assertFalse(d.allowIdleService)
    }

    @Test
    fun blockedDecision_hasNoAllowanceLeak() {
        val blocked = PrivacyGate.Decision.BLOCKED
        assertFalse(
            blocked.allowSyncWorker || blocked.allowIdleService ||
                blocked.allowWizard || blocked.allowNetwork,
        )
        assertEquals(true, blocked.needConsentPrompt)
        // 对照：已同意常量无提示
        assertEquals(false, PrivacyGate.Decision.CONSENTED.needConsentPrompt)
    }
}
