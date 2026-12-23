package com.jmail.app.ui.read

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlinx.coroutines.runBlocking

/**
 * 图片代理纯规则 + 取图编排单测（R-20261211-012）。
 *
 * 覆盖审计要求的「图片 URL 改写规则」：收集 / 规范化 / srcset 剥除 / 内联改写 /
 * 取不到时清空（绝不保留远程 URL 让 WebView 直连）/ MIME 嗅探 / CSP 口径。
 * 取图编排用注入的假 fetch（离线、无网络、无 Android 依赖）。
 */
class ImageProxyRulesTest {

    private val html = """
        <p>hello <img src="https://tracker.example.com/pixel.gif"></p>
        <img src='http://a.example.com/x.png' srcset="http://a.example.com/x1.png 1x, http://a.example.com/x2.png 2x">
        <img src="https://tracker.example.com/pixel.gif">
        <img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=">
        <img src="//cdn.example.com/proto.png">
        <img src="cid:inline-part-1">
    """.trimIndent()

    @Test
    fun normalizeUrl_acceptsHttpHttpsAndProtocolRelative() {
        assertEquals("https://a.example.com/x.png", ImageProxy.normalizeUrl("https://a.example.com/x.png"))
        assertEquals("http://a.example.com/x.png", ImageProxy.normalizeUrl("http://a.example.com/x.png"))
        // 协议相对按 https 处理
        assertEquals("https://cdn.example.com/p.png", ImageProxy.normalizeUrl("//cdn.example.com/p.png"))
        // fragment 去掉（同一图片不同锚点视为同一 URL）
        assertEquals("https://a.example.com/x.png", ImageProxy.normalizeUrl("https://a.example.com/x.png#frag"))
        // 前后空白容忍
        assertEquals("https://a.example.com/x.png", ImageProxy.normalizeUrl("  https://a.example.com/x.png "))
    }

    @Test
    fun normalizeUrl_rejectsNonRemoteSchemes() {
        assertNull(ImageProxy.normalizeUrl("data:image/png;base64,AAAA"))
        assertNull(ImageProxy.normalizeUrl("cid:part1"))
        assertNull(ImageProxy.normalizeUrl("file:///etc/passwd"))
        assertNull(ImageProxy.normalizeUrl("javascript:alert(1)"))
        assertNull(ImageProxy.normalizeUrl(""))
        assertNull(ImageProxy.normalizeUrl("http://"))
    }

    @Test
    fun collectRemoteSrcs_dedupesAndKeepsOrder() {
        val urls = ImageProxy.collectRemoteSrcs(html)
        assertEquals(
            listOf(
                "https://tracker.example.com/pixel.gif",
                "http://a.example.com/x.png",
                "https://cdn.example.com/proto.png",
            ),
            urls,
        )
        // data: 与 cid: 不进收集列表（本来就不需要取）
        assertFalse(urls.any { it.startsWith("data:") })
        assertFalse(urls.any { it.startsWith("cid:") })
    }

    @Test
    fun collectRemoteSrcs_capsAtMaxImages() {
        val many = (1..40).joinToString("") { "<img src=\"https://h$it.example.com/$it.png\">" }
        assertEquals(ImageProxy.MAX_IMAGES, ImageProxy.collectRemoteSrcs(many).size)
    }

    @Test
    fun stripSrcset_removesAttributeEntirely() {
        val stripped = ImageProxy.stripSrcset(html)
        assertFalse(stripped.contains("srcset", ignoreCase = true))
        // src 本体必须保留（后续按 src 单张代理）
        assertTrue(stripped.contains("src='http://a.example.com/x.png'"))
    }

    @Test
    fun rewriteInline_replacesMappedAndClearsUnmapped() {
        val target = "https://tracker.example.com/pixel.gif"
        val out = ImageProxy.rewriteInline(
            "<img src=\"$target\"><img src=\"https://other.example.com/y.png\">",
            mapOf(target to "data:image/gif;base64,AAAA"),
        )
        assertTrue(out.contains("src=\"data:image/gif;base64,AAAA\""))
        // 未取到的远程 URL 必须被清空（不留 URL = 不可能直连）
        assertTrue(out.contains("src=\"\""))
        assertFalse(out.contains("other.example.com"))
    }

    @Test
    fun rewriteInline_keepsNonRemoteAndDataSources() {
        val out = ImageProxy.rewriteInline("<img src=\"data:image/png;base64,AA\">", emptyMap())
        assertTrue(out.contains("data:image/png;base64,AA"))
    }

    /** 真 PNG 签名（8 字节 `\x89PNG\r\n\x1a\n`）：sniffMime 要求满 8 字节，避免 4 字节误判。 */
    private val pngHeader = byteArrayOf(
        0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(),
        0x0D, 0x0A, 0x1A, 0x0A,
    )

    @Test
    fun sniffMime_detectsCommonFormats() {
        val png = pngHeader
        val jpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte())
        val gif = "GIF89a".toByteArray(Charsets.ISO_8859_1)
        val webp = byteArrayOf(
            'R'.code.toByte(), 'I'.code.toByte(), 'F'.code.toByte(), 'F'.code.toByte(),
            0, 0, 0, 0,
            'W'.code.toByte(), 'E'.code.toByte(), 'B'.code.toByte(), 'P'.code.toByte(),
        )
        assertEquals("image/png", ImageProxy.sniffMime(png))
        assertEquals("image/jpeg", ImageProxy.sniffMime(jpeg))
        assertEquals("image/gif", ImageProxy.sniffMime(gif))
        assertEquals("image/webp", ImageProxy.sniffMime(webp))
        // 非图片字节：不内联（避免把 HTML/脚本塞进 img）
        assertEquals(
            "application/octet-stream",
            ImageProxy.sniffMime("<html><script>".toByteArray()),
        )
    }

    @Test
    fun cspImgSrc_onlyEverAllowsDataWhenPermitted() {
        assertEquals("'none'", ImageProxy.cspImgSrc(false))
        // 放行态也不放 http/https —— 这是「不直连」的硬保证
        assertEquals("data:", ImageProxy.cspImgSrc(true))
    }

    @Test
    fun buildInlineHtml_inlinesFetchedAndCountsSkips() = runBlocking {
        val fetch: suspend (String) -> ByteArray? = { url ->
            when {
                url.contains("pixel.gif") -> pngHeader
                else -> null // 模拟取图失败
            }
        }
        val result = ImageProxy.buildInlineHtml(html, fetch)
        // 去重后共 3 个远程 URL：只有 pixel.gif 取到 → 1 张内联，2 张跳过
        assertEquals(1, result.inlined)
        assertEquals(2, result.skipped)
        assertTrue(result.bytes > 0)
        assertTrue(result.html.contains("data:image/png;base64,"))
        // pixel.gif 在正文出现两次 → 两处 src 都被改成同一个 data: URI（不是只改一处）
        assertEquals(2, Regex("data:image/png;base64,").findAll(result.html).count())
        assertFalse(result.html.contains("srcset", ignoreCase = true))
        // 取不到的远程 URL 必须被清空，而不是留原样给 WebView 直连
        assertFalse(result.html.contains("http://a.example.com/x.png"))
    }

    @Test
    fun buildInlineHtml_skipsOversizeAndNonImage() = runBlocking {
        val big = ByteArray(ImageProxy.MAX_IMAGE_BYTES + 1) { 0x89.toByte() }
        val html2 = "<img src=\"https://a.example.com/big.png\">" +
            "<img src=\"https://a.example.com/txt.png\">"
        val result = ImageProxy.buildInlineHtml(html2) { url ->
            if (url.contains("big")) big else "<html>".toByteArray()
        }
        assertEquals(0, result.inlined)
        assertEquals(2, result.skipped)
    }

    @Test
    fun buildInlineHtml_toleratesFetchThrowing() = runBlocking {
        val result = ImageProxy.buildInlineHtml("<img src=\"https://a.example.com/x.png\">") {
            throw IllegalStateException("network down")
        }
        assertEquals(0, result.inlined)
        assertEquals(1, result.skipped)
        assertFalse(result.html.contains("a.example.com"))
    }

    @Test
    fun allowList_isPerThread() {
        ImageProxy.allow(7L)
        assertTrue(ImageProxy.isAllowed(7L))
        assertFalse(ImageProxy.isAllowed(8L))
        ImageProxy.revoke(7L)
        assertFalse(ImageProxy.isAllowed(7L))
    }
}
