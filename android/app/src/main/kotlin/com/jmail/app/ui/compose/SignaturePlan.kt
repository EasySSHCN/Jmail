package com.jmail.app.ui.compose

/**
 * 发件签名拼接裁决（R-20261211-021 ②「签名预填 vs 双签名」）。
 *
 * ## 事实核对（先查再动手）
 * core `jmail-api` 的 `do_send_mail` **已经**在发送前把身份签名拼到正文尾部：
 * ```rust
 * // core/crates/jmail-api/src/lib.rs（do_send_mail）
 * let sig_text = identity.signature_text ... .or_else(|| signature_html → html_to_text);
 * match sig_text {
 *     Some(sig) => format!("{}\n\n-- \n{sig}", compose.body_text),   // RFC 3676 惯例 "-- " 分隔
 *     None => compose.body_text.clone(),
 * }
 * ```
 * 因此 Android 侧若再把 `signatureText` 预填进正文，用户收到的信里会出现**两份签名**。
 *
 * ## 结论
 * 默认路径（[CORE_AUTO_SIGNS] = true）下 UI **不预填**，只在撰写页给一行只读提示
 * 「签名将随发送自动附加」，让用户知道签名去哪了；
 * 若将来 core 改为不拼（CORE_AUTO_SIGNS = false），本函数自动切到 APPEND 路径，
 * 且 [append] 自带去重（正文尾部已是签名 → 不重复追加）。
 *
 * 纯函数（无 Android/无协程）→ JVM 单测覆盖 `SignaturePlanTest`。
 */
object SignaturePlan {

    /**
     * core 是否在发送时自动拼接签名 —— **已核实为 true**（见文件头引用）。
     * 这是唯一开关：改成 false 即启用 UI 侧预填（core 若回退该行为，改这一行即可）。
     */
    const val CORE_AUTO_SIGNS = true

    /** 单次保存/发送前该对正文做什么。 */
    enum class Action {
        /** 什么都不做（core 会拼 / 无签名 / 正文已含签名）。 */
        NOTHING,

        /** 把签名追加到正文尾部（仅 core 不拼时才会出现）。 */
        APPEND,

        /** 正文尾部已经是这份签名：**不重复追加**（防双签名的核心判据）。 */
        ALREADY_PRESENT,
    }

    /**
     * 裁决。
     *
     * @param body 当前正文
     * @param signatureText 所选身份的纯文本签名（null/空白 = 无签名）
     * @param coreAutoSigns core 是否自动拼接（真机固定传 [CORE_AUTO_SIGNS]；单测可指定）
     */
    fun decide(body: String, signatureText: String?, coreAutoSigns: Boolean = CORE_AUTO_SIGNS): Action {
        val sig = signatureText?.trim().orEmpty()
        if (sig.isEmpty()) return Action.NOTHING
        // core 负责拼 → UI 侧一律不碰正文（这是防双签名的第一层，也是默认路径）
        if (coreAutoSigns) return Action.NOTHING
        return if (endsWithSignature(body, sig)) Action.ALREADY_PRESENT else Action.APPEND
    }

    /**
     * 正文尾部是否已是该签名（忽略行尾空白与 `-- ` 分隔行差异）。
     * 判据：正文 trim 后以签名 trim 结尾即视为已含。
     */
    fun endsWithSignature(body: String, signatureText: String): Boolean {
        val sig = signatureText.trim()
        if (sig.isEmpty()) return false
        return body.trimEnd().endsWith(sig)
    }

    /**
     * 追加签名（幂等）：已含则不追加；否则按 RFC 3676 惯例用 `\n\n-- \n` 分隔 ——
     * 与 core 侧格式逐字符一致，避免「core 拼一次 + UI 拼一次」时两种分隔符混排。
     */
    fun append(body: String, signatureText: String?): String {
        val sig = signatureText?.trim().orEmpty()
        if (sig.isEmpty()) return body
        if (endsWithSignature(body, sig)) return body
        return "$body\n\n-- \n$sig"
    }

    /** 撰写页提示文案用的「签名摘要」（首行 + 行数），null = 无签名（不提示）。 */
    fun summary(signatureText: String?): Pair<String, Int>? {
        val lines = signatureText?.trim()?.lines()?.filter { it.isNotBlank() } ?: return null
        if (lines.isEmpty()) return null
        return lines.first().trim() to lines.size
    }
}
