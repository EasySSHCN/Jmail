package com.jmail.app.data

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * 诊断日志环形缓冲（05 §4「子系统日志经核心日志导出到诊断包」的壳侧落点）。
 *
 * Android 侧无 READ_LOGS（Play/国内商店均不授予），因此诊断包里的「日志摘要」= 本进程内
 * 我们自己记录的关键事件（core 初始化 / 同步结果 / 失败原文 / 迁移动作），上限 [MAX_LINES] 行。
 * 所有写入先经 [redact] 脱敏：邮箱地址打码、token/口令类长串打码，禁止把凭据带进诊断包。
 */
object DiagLog {

    private const val MAX_LINES = 240

    private val buffer = ArrayDeque<String>()

    private val emailRegex = Regex("([A-Za-z0-9._%+-])[A-Za-z0-9._%+-]*@([A-Za-z0-9.-]+\\.[A-Za-z]{2,})")

    /** 疑似 token / 授权码 / base64 blob（≥24 连续 base64url 字符）一律打码。 */
    private val tokenRegex = Regex("[A-Za-z0-9_\\-+/=]{24,}")

    fun add(tag: String, message: String) {
        val line = "${stamp()} $tag: ${redact(message)}"
        synchronized(buffer) {
            buffer.addLast(line)
            while (buffer.size > MAX_LINES) buffer.removeFirst()
        }
    }

    fun snapshot(): List<String> = synchronized(buffer) { buffer.toList() }

    fun clear() = synchronized(buffer) { buffer.clear() }

    private fun stamp(): String =
        SimpleDateFormat("MM-dd HH:mm:ss", Locale.US).format(Date())

    /** 邮箱打码：`alice@example.test` → `a***@qq.com`（保留域名与首字符，便于定位服务商）。 */
    fun maskEmail(raw: String): String =
        emailRegex.replace(raw) { m -> "${m.groupValues[1]}***@${m.groupValues[2]}" }

    /** 通用脱敏：邮箱打码 + 长 token 打码。 */
    fun redact(raw: String): String =
        tokenRegex.replace(maskEmail(raw)) { m ->
            val token = m.value
            token.take(4) + "***" + token.length
        }
}
