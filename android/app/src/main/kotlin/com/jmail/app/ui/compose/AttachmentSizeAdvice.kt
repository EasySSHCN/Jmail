package com.jmail.app.ui.compose

/**
 * 大附件投递风险提示（R-20261211-021 ④）。
 *
 * ## 背景
 * 是否「投递失败」取决于 **发送服务器（SMTP）的 SIZE 上限**，而 core 目前不向 UI 暴露该上限
 * （没有 `server_size_limit` 门面；见交付报告「遗留」）。既然读不到真值，就不能假装知道，
 * 也不能拿它当阻断条件 —— 用户辛苦选的附件不该被一个猜测拦下。
 *
 * ## 做法
 * 用「通用经验阈值 + 明确的措辞」给出**非阻断可视提示**：
 * - 经验阈值 25MB：主流公共邮箱（QQ/163/Gmail/Outlook）单封上限普遍在 20~50MB 区间，25MB 是
 *   最常见的「开始危险」区；
 * - 计算口径按 **投递后的大小**：附件字节走 base64（约 ×1.37）再加上 MIME 头/分隔边界开销，
 *   SMTP 服务器看到的正是这个膨胀后的体积，用原始字节数判断会系统性低估；
 * - 提示只描述风险（"超大附件可能投递失败"），不让发送按钮变灰。
 *
 * 纯函数（无 Android/无协程）→ JVM 单测覆盖 `AttachmentSizeAdviceTest`。
 */
object AttachmentSizeAdvice {

    /** 未知服务器上限的占位值（core 未暴露 SIZE 时用）。 */
    const val UNKNOWN_SERVER_LIMIT = -1L

    /** 通用经验阈值：单封 25MB（= 26214400 字节）。 */
    const val DEFAULT_SMTP_LIMIT_BYTES = 25L * 1024 * 1024

    /** MIME 多部分固定开销（边界/头/编码换行，按 8KB 估，远大于实际，取保守侧）。 */
    private const val MIME_OVERHEAD_BYTES = 8L * 1024

    /**
     * 估算投递体积：附件原文 → base64（4/3 上取整）+ 正文 + MIME 开销。
     * 为什么取 4/3：base64 每 3 字节变 4 字符，另加换行；这里不叠换行（8KB 开销已覆盖）。
     */
    fun estimateMessageBytes(attachmentBytes: Long, bodyBytes: Long = 0L): Long {
        if (attachmentBytes <= 0L && bodyBytes <= 0L) return 0L
        val encoded = (attachmentBytes / 3L + 1L) * 4L
        return encoded + bodyBytes + MIME_OVERHEAD_BYTES
    }

    /**
     * 是否该提示「超大附件可能投递失败」。
     *
     * @param serverLimitBytes 服务器 SIZE 上限；[UNKNOWN_SERVER_LIMIT]（或不合理值）时用经验阈值
     */
    fun shouldWarn(
        attachmentBytes: Long,
        bodyBytes: Long = 0L,
        serverLimitBytes: Long = UNKNOWN_SERVER_LIMIT,
    ): Boolean {
        if (attachmentBytes <= 0L) return false
        val limit = if (serverLimitBytes > 0L) serverLimitBytes else DEFAULT_SMTP_LIMIT_BYTES
        return estimateMessageBytes(attachmentBytes, bodyBytes) > limit
    }

    /** 提示里展示给用户的体积文案（人类可读，MB 一位小数；不足 1MB 用 KB）。 */
    fun humanSize(bytes: Long): String = when {
        bytes >= 1024L * 1024L -> String.format(java.util.Locale.US, "%.1f MB", bytes / 1024.0 / 1024.0)
        bytes >= 1024L -> String.format(java.util.Locale.US, "%.0f KB", bytes / 1024.0)
        else -> "$bytes B"
    }
}
