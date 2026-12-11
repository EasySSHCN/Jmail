package com.jmail.app.ui.read

import java.util.Base64

/**
 * 正文远程图片策略接缝（docs/10 UC-11「图片代理默认关」+ 07 §13 追踪像素红线）。
 *
 * **R-20261211-012 修复（安全硬缺口）**：原实现 `PROXY_ENABLED = false`，用户点「显示图片」后
 * WebView **直连发件服务器**拉图 —— 这等于把「用户已读、读了几次、几点读的、公网 IP」重新
 * 交给发件方，追踪像素的阻断形同虚设。本版把「放行」重定义为：
 *
 *   放行 ≠ 直连，放行 = **经 core 取字节（`JmailCore.fetchRemoteImage`）后内联成 `data:` URI**。
 *
 * 为什么必须走 core（AGENTS 红线 2 + 07 §13）：
 * - core 侧是 reqwest 无 cookie jar、UA `Jmail/1.0 (+https://jmail.cn)`、10MB/15s、重定向 ≤3 的
 *   受控通道；UI 层自己再写一套 HTTP 客户端就是第二条协议栈（红线 2 明确禁止）。
 * - core 取回的字节不回传 cookie，不携带 WebView 的 Referer/UA 指纹，不暴露 WebView cookie 罐。
 *
 * 三层防线（默认与放行态都保留，且放行态更强）：
 * 1. `WebSettings.blockNetworkImage = true` **恒真**（不再随放行翻转）——WebView 永远不发图片网络请求；
 * 2. CSP：未放行 `img-src 'none'`；放行 `img-src data:`（**不再放 http/https**）——
 *    即使改写漏掉一张 `<img>`，CSP 也不允许它回连；
 * 3. 会话级放行名单（[isAllowed]，按 threadId）——不做全局开关，避免一次误点长期泄漏读信行为；
 *    另加 `shouldInterceptRequest` 兜底（见 ReadScreen）：任何 http(s) 子资源请求一律空响应。
 *
 * 本文件分两层，便于离线 JVM 单测：
 * - **纯规则层**（无 Android 依赖、无协程 IO）：[normalizeUrl] / [collectRemoteSrcs] /
 *   [stripSrcset] / [rewriteInline] / [sniffMime] / [dataUri] / [cspImgSrc]；
 * - **编排层**：[buildInlineHtml] 把「取图」抽象成注入的 `fetch` 函数（真机注入
 *   `repo.fetchRemoteImage`，单测注入假实现），因此取图流程同样可离线测。
 */
object ImageProxy {

    /**
     * 代理总开关（**语义已改**：true = 图片一律经 core 取字节内联，永不直连）。
     * 保留常量是为了让「是否允许任何远程图片取回」有一个唯一裁决点（假若将来回退直连，
     * 必须同时改 CSP 与 blockNetworkImage，三处齐动才可能泄漏——刻意的三重耦合）。
     */
    const val PROXY_ENABLED = true

    /** 单封内联张数上限（防一封邮件上百张图把内存与耗时打爆；超出部分静默不加载，不报错）。 */
    const val MAX_IMAGES = 24

    /** 单张图片字节上限（core 侧 10MB/15s 是通道上限，这里按阅读体验再收紧）。 */
    const val MAX_IMAGE_BYTES = 2 * 1024 * 1024

    /** 单封内联字节总上限（data: URI 全部驻留 WebView 内存）。 */
    const val MAX_TOTAL_BYTES = 6 * 1024 * 1024

    /** `src="…"` 属性（净化后的 HTML 由 ammonia 统一输出双引号；仍容忍单引号写法）。 */
    private val srcAttr = Regex(
        "(\\ssrc\\s*=\\s*)([\"'])([^\"']*)([\"'])",
        RegexOption.IGNORE_CASE,
    )

    /** `srcset="…"` 整属性（无法逐候选代理，一律剥除——见 [stripSrcset] 注释）。 */
    private val srcSetAttr = Regex("\\ssrcset\\s*=\\s*([\"'])[^\"']*([\"'])", RegexOption.IGNORE_CASE)

    private val allowedThreads = java.util.Collections.synchronizedSet(HashSet<Long>())

    /** 该会话是否已放行远程图片。 */
    fun isAllowed(threadId: Long): Boolean = allowedThreads.contains(threadId)

    /** 放行当前会话（用户点「显示图片」）：放行的是「经 core 取图内联」，不是直连。 */
    fun allow(threadId: Long) {
        allowedThreads.add(threadId)
    }

    /** 收回放行（会话关闭/用户手动关闭时可选调用）。 */
    fun revoke(threadId: Long) {
        allowedThreads.remove(threadId)
    }

    // ===================== 纯规则层（JVM 单测覆盖） =====================

    /**
     * URL 规范化：只接受 http/https（含协议相对 `//host/path`，按 https 处理）。
     * 返回 null = 不可取（data:/file:/javascript:/其它 scheme 一律拒绝——防净化漏网）。
     */
    fun normalizeUrl(raw: String): String? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null
        val lowered = trimmed.lowercase()
        val absolute = when {
            lowered.startsWith("https://") || lowered.startsWith("http://") -> trimmed
            lowered.startsWith("//") -> "https:$trimmed"
            else -> return null
        }
        // 去掉 fragment：同一图片不同锚点应视为同一 URL（缓存与去重口径）
        return absolute.substringBefore('#').takeIf { it.length > "https://".length }
    }

    /**
     * 收集正文里的远程图片 URL（去重、保持首次出现顺序）。
     *
     * 只收 http/https/协议相对；`data:` 已在正文里的图片原样保留（不需要再取），
     * 因此不进入返回列表，也就不会被改写。
     */
    fun collectRemoteSrcs(html: String): List<String> {
        val seen = LinkedHashSet<String>()
        for (match in srcAttr.findAll(html)) {
            val normalized = normalizeUrl(match.groupValues[3]) ?: continue
            if (seen.size >= MAX_IMAGES && normalized !in seen) continue
            seen.add(normalized)
        }
        return seen.toList()
    }

    /**
     * 剥除 `srcset`：一个 srcset 含多档候选（`a.png 1x, a@2x.png 2x`），逐候选代理会让
     * 「哪一档被加载」不可控，且代理后 select 语义已无意义（data: URI 无 intrinsic 描述符），
     * 故整属性删除、回落到 `src` 单张代理路径。这同时堵住「用 srcset 绕过 src 改写的追踪像素」。
     */
    fun stripSrcset(html: String): String = srcSetAttr.replace(html, "")

    /**
     * 按 url → data: URI 映射改写 `src`；未命中映射的远程 URL 一律**置空**（不保留原 URL）——
     * 取图失败时宁可留空图位，也不把 URL 交回 WebView 去直连（否则安全修复被静默回退）。
     * 已在正文中的 `data:` / 非 http(s) 的 src 原样保留。
     */
    fun rewriteInline(html: String, inline: Map<String, String>): String =
        srcAttr.replace(html) { m ->
            val prefix = m.groupValues[1]
            val quote = m.groupValues[2]
            val rawValue = m.groupValues[3]
            val normalized = normalizeUrl(rawValue)
            when {
                normalized == null -> m.value // 非远程（data:/相对路径等）：原样
                inline.containsKey(normalized) -> prefix + quote + inline.getValue(normalized) + quote
                else -> prefix + quote + quote // 远程但未取到：清空，绝不直连
            }
        }

    /** 图片 MIME 嗅探（魔数；不引 BitmapFactory 以保持纯 JVM 可测）。 */
    fun sniffMime(bytes: ByteArray): String {
        if (bytes.size >= 3 &&
            bytes[0] == 0xFF.toByte() && bytes[1] == 0xD8.toByte() && bytes[2] == 0xFF.toByte()
        ) {
            return "image/jpeg"
        }
        if (bytes.size >= 8 &&
            bytes[0] == 0x89.toByte() && bytes[1] == 'P'.code.toByte() &&
            bytes[2] == 'N'.code.toByte() && bytes[3] == 'G'.code.toByte()
        ) {
            return "image/png"
        }
        if (bytes.size >= 6 && bytes[0] == 'G'.code.toByte() && bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte()
        ) {
            return "image/gif"
        }
        if (bytes.size >= 12 && bytes[0] == 'R'.code.toByte() && bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte() && bytes[3] == 'F'.code.toByte() &&
            bytes[8] == 'W'.code.toByte() && bytes[9] == 'E'.code.toByte() &&
            bytes[10] == 'B'.code.toByte() && bytes[11] == 'P'.code.toByte()
        ) {
            return "image/webp"
        }
        if (bytes.size >= 2 && bytes[0] == 'B'.code.toByte() && bytes[1] == 'M'.code.toByte()) {
            return "image/bmp"
        }
        val head = String(bytes, 0, minOf(bytes.size, 256), Charsets.ISO_8859_1).lowercase()
        if (head.contains("<svg")) return "image/svg+xml"
        // 未知类型按 octet-stream：浏览器不会把它当图片渲染（宁可裂图也不猜测执行）
        return "application/octet-stream"
    }

    /** base64 `data:` URI 组装。 */
    fun dataUri(mime: String, bytes: ByteArray): String =
        "data:$mime;base64," + Base64.getEncoder().encodeToString(bytes)

    /** CSP `img-src`：未放行 `'none'`；放行**只允许 data:**（内联后的图片），不放 http/https。 */
    fun cspImgSrc(allowed: Boolean): String = if (allowed) "data:" else "'none'"

    // ===================== 编排层（取图函数注入，可离线测） =====================

    /** [buildInlineHtml] 结果（`html` 为可直接交给 WebView 的正文；计数用于诊断日志与单测断言）。 */
    data class InlineResult(
        val html: String,
        /** 成功内联张数。 */
        val inlined: Int,
        /** 取图失败（core 返回 null / 抛错 / 超限）而被清空的张数。 */
        val skipped: Int,
        /** 内联字节总量。 */
        val bytes: Int,
    )

    /**
     * 取图并内联：`src` → `data:` URI。
     *
     * @param fetch 取图函数（真机 = `MailRepository.fetchRemoteImage` → core `fetchRemoteImage`）；
     *              返回 null 表示取不到（离线/超时/非图片），该图留空位。
     */
    suspend fun buildInlineHtml(
        html: String,
        fetch: suspend (String) -> ByteArray?,
    ): InlineResult {
        val stripped = stripSrcset(html)
        val urls = collectRemoteSrcs(stripped)
        val inline = LinkedHashMap<String, String>()
        var skipped = 0
        var bytes = 0
        for (url in urls) {
            if (bytes >= MAX_TOTAL_BYTES) {
                skipped++
                continue
            }
            val data = try {
                fetch(url)
            } catch (t: Throwable) {
                null
            }
            if (data == null || data.isEmpty() || data.size > MAX_IMAGE_BYTES) {
                skipped++
                continue
            }
            val mime = sniffMime(data)
            if (mime == "application/octet-stream") {
                // 非图片字节：不内联（避免把 HTML/脚本当 img 塞进文档）
                skipped++
                continue
            }
            inline[url] = dataUri(mime, data)
            bytes += data.size
        }
        return InlineResult(
            html = rewriteInline(stripped, inline),
            inlined = inline.size,
            skipped = skipped,
            bytes = bytes,
        )
    }
}
