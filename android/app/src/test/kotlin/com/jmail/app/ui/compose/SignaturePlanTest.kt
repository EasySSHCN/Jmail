package com.jmail.app.ui.compose

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 身份签名拼接去重单测（R-20261211-021 ②）。
 *
 * 已核对 core `do_send_mail` 会自动把 `identity.signature_text` 拼到正文尾部
 * （`"{body}\n\n-- \n{sig}"`），所以 Android 侧默认**不能**再预填 —— 否则用户收到双签名。
 */
class SignaturePlanTest {

    private val sig = "张三\n产品部 · +86 100-0000-0000"

    @Test
    fun coreAutoSigns_meansUiNeverTouchesBody() {
        assertEquals(SignaturePlan.Action.NOTHING, SignaturePlan.decide("正文", sig, coreAutoSigns = true))
        // 生产默认值同样必须是「不动」
        assertEquals(SignaturePlan.Action.NOTHING, SignaturePlan.decide("正文", sig))
        assertTrue(SignaturePlan.CORE_AUTO_SIGNS)
    }

    @Test
    fun noSignature_meansNothingToDo() {
        assertEquals(SignaturePlan.Action.NOTHING, SignaturePlan.decide("正文", null, coreAutoSigns = false))
        assertEquals(SignaturePlan.Action.NOTHING, SignaturePlan.decide("正文", "   ", coreAutoSigns = false))
    }

    @Test
    fun coreDoesNotSign_appendsWhenMissing() {
        assertEquals(SignaturePlan.Action.APPEND, SignaturePlan.decide("正文", sig, coreAutoSigns = false))
    }

    @Test
    fun coreDoesNotSign_butBodyAlreadyHasSignature_doesNotDuplicate() {
        val body = "正文\n\n-- \n$sig"
        assertEquals(
            SignaturePlan.Action.ALREADY_PRESENT,
            SignaturePlan.decide(body, sig, coreAutoSigns = false),
        )
    }

    @Test
    fun append_isIdempotent() {
        val once = SignaturePlan.append("正文", sig)
        assertTrue(once.startsWith("正文"))
        assertTrue(once.endsWith(sig))
        // 与 core 的分隔符逐字符一致（RFC 3676 "-- " 带尾空格）
        assertTrue(once.contains("\n\n-- \n"))
        // 再拼一次不应变化
        assertEquals(once, SignaturePlan.append(once, sig))
    }

    @Test
    fun append_blankSignatureReturnsBodyUnchanged() {
        assertEquals("正文", SignaturePlan.append("正文", null))
        assertEquals("正文", SignaturePlan.append("正文", "  "))
    }

    @Test
    fun endsWithSignature_toleratesTrailingWhitespace() {
        assertTrue(SignaturePlan.endsWithSignature("正文\n\n-- \n$sig\n\n", sig))
        assertFalse(SignaturePlan.endsWithSignature("正文", sig))
        assertFalse(SignaturePlan.endsWithSignature("正文", "  "))
    }

    @Test
    fun summary_reportsFirstLineAndLineCount() {
        val summary = SignaturePlan.summary("张三\n\n产品部\n电话")
        assertEquals("张三", summary?.first)
        assertEquals(3, summary?.second)
        assertNull(SignaturePlan.summary(null))
        assertNull(SignaturePlan.summary("   \n  "))
    }
}
