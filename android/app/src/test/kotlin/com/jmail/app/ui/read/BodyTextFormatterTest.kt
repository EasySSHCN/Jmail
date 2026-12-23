package com.jmail.app.ui.read

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * R-20261215-006（用例2）回归：纯文本正文显示前规范化（无空格长串场景 + 畸形控制字符）。
 */
class BodyTextFormatterTest {

    @Test
    fun longUnbreakableAsciiRun_passesThroughUntouched() {
        // 触发场景：等宽英文长串（无空格折行）——规范化层必须原样保留，折行交给 Compose softWrap
        val long = "A".repeat(5000)
        assertEquals(long, BodyTextFormatter.normalize(long))
    }

    @Test
    fun mixedLongRunsAcrossLines_preserved() {
        val body = "A".repeat(2000) + "\n" + "B".repeat(2000) + "\n中文无空格长行" + "字".repeat(1000)
        assertEquals(body, BodyTextFormatter.normalize(body))
    }

    @Test
    fun crlfCollapsesToLf_withoutDoubling() {
        assertEquals("a\nb", BodyTextFormatter.normalize("a\r\nb"))
    }

    @Test
    fun loneCr_becomesLf() {
        assertEquals("a\nb", BodyTextFormatter.normalize("a\rb"))
        assertEquals("a\n", BodyTextFormatter.normalize("a\r"))
    }

    @Test
    fun controlChars_stripped_excludingLfAndTab() {
        val dirty = "a\u0000b\u000Bc\u000Cd\u007Fe\u009Ff"
        assertEquals("abcdef", BodyTextFormatter.normalize(dirty))
        assertEquals("a\n\tb", BodyTextFormatter.normalize("a\n\tb"))
    }

    @Test
    fun normalText_unchanged() {
        val normal = "你好，世界！Hello world.\n第二行\t缩进。"
        assertEquals(normal, BodyTextFormatter.normalize(normal))
    }

    @Test
    fun emptyString_unchanged() {
        assertEquals("", BodyTextFormatter.normalize(""))
    }

    @Test
    fun normalizedOutput_containsNoStrippedControlChars() {
        val dirty = "x".repeat(500) + "\u0001\u0002\u001F" + "\r\n" + "y".repeat(500)
        val out = BodyTextFormatter.normalize(dirty)
        assertTrue(out.contains("\n"))
        assertFalse(out.any { it < ' ' && it != '\n' && it != '\t' })
        assertEquals(1001, out.length)
    }
}
