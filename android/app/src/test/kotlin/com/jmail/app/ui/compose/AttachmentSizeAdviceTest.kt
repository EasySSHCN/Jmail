package com.jmail.app.ui.compose

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 大附件提示单测（R-20261211-021 ④）。
 *
 * 口径：core 不暴露服务器 SIZE → 用经验阈值 25MB + base64 膨胀后的**投递体积**估算；
 * 提示只警示不阻断（所以只测"要不要提示"，不测"能不能发"）。
 */
class AttachmentSizeAdviceTest {

    private val mb = 1024L * 1024L

    @Test
    fun estimate_includesBase64Inflation() {
        // 3MB 原文 → base64 约 4MB，再加 8KB MIME 开销
        val estimate = AttachmentSizeAdvice.estimateMessageBytes(3 * mb)
        assertTrue(estimate > 4 * mb)
        assertTrue(estimate < 4 * mb + 64 * 1024)
    }

    @Test
    fun estimate_emptyIsZero() {
        assertEquals(0L, AttachmentSizeAdvice.estimateMessageBytes(0, 0))
    }

    @Test
    fun smallAttachment_doesNotWarn() {
        assertFalse(AttachmentSizeAdvice.shouldWarn(1 * mb))
        // 10MB 原文 → 约 13.4MB 投递体积，仍低于 25MB
        assertFalse(AttachmentSizeAdvice.shouldWarn(10 * mb))
    }

    @Test
    fun largeAttachment_warns() {
        // 20MB 原文 → 约 26.7MB 投递体积 > 25MB 阈值（这正是本机当前 20MB 上限的边缘）
        assertTrue(AttachmentSizeAdvice.shouldWarn(20 * mb))
        assertTrue(AttachmentSizeAdvice.shouldWarn(25 * mb))
    }

    @Test
    fun bodyTextCountsTowardDeliverySize() {
        val attachments = 18 * mb
        assertFalse(AttachmentSizeAdvice.shouldWarn(attachments))
        // 正文 2MB 就能把它推过阈值
        assertTrue(AttachmentSizeAdvice.shouldWarn(attachments, bodyBytes = 2 * mb))
    }

    @Test
    fun knownServerLimitOverridesDefault() {
        // 服务器上限 10MB 时，5MB 附件（≈6.7MB 投递）仍安全
        assertFalse(AttachmentSizeAdvice.shouldWarn(5 * mb, serverLimitBytes = 10 * mb))
        // 8MB 附件（≈10.7MB 投递）超过该服务器上限 → 提示
        assertTrue(AttachmentSizeAdvice.shouldWarn(8 * mb, serverLimitBytes = 10 * mb))
        // 占位值/非法值回落到默认阈值
        assertTrue(
            AttachmentSizeAdvice.shouldWarn(
                30 * mb,
                serverLimitBytes = AttachmentSizeAdvice.UNKNOWN_SERVER_LIMIT,
            ),
        )
    }

    @Test
    fun noAttachments_neverWarns() {
        assertFalse(AttachmentSizeAdvice.shouldWarn(0L))
        assertFalse(AttachmentSizeAdvice.shouldWarn(0L, bodyBytes = 30 * mb))
    }

    @Test
    fun humanSize_isStable() {
        assertEquals("1.0 MB", AttachmentSizeAdvice.humanSize(1 * mb))
        assertEquals("26.7 MB", AttachmentSizeAdvice.humanSize((26.7 * mb).toLong()))
        assertEquals("512 KB", AttachmentSizeAdvice.humanSize(512 * 1024))
        assertEquals("12 B", AttachmentSizeAdvice.humanSize(12))
    }
}
