package com.jmail.app.data

import android.content.Context
import android.os.Build
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * 匿名设备统计上报接线（R-20261214-004 · 0.8.22 批次）。
 *
 * 红线（Jmail/AGENTS.md §3.2）：UI/平台层零协议、零 SQL——本对象只调 core/bindings
 * （UniFFI）的 stats 原语（statsReportEvent / statsFlush / statsSetEnabled），全部网络、
 * 加密、退避、离线排队都在 core stats.rs 内实现；fail-silent：任何异常吞掉只留日志。
 *
 * 采集白名单（与 core stats.rs STATS_ALLOWED_FIELDS / website st_allowed_fields 三侧一致）：
 * 仅 客户端类型 / 软件版本 / 系统架构 / 系统语言代码 / 启动次数 / 首次上报。
 * **禁采集**：任何个人数据、邮件内容、账户地址、服务器配置。匿名 ID 由 core 本地随机生成。
 *
 * 开关：SharedPreferences `stats_enabled`（默认 true = 匿名聚合口径，待隐私政策终裁）；
 * 关闭 ⇒ core 端立即清空队列且不外发一字节。
 */
object StatsReport {
    private const val TAG = "JmailStats"
    private const val PREFS = "jmail_stats"
    private const val KEY_ENABLED = "stats_enabled"
    private const val KEY_LAUNCHES = "launch_count"
    private const val KEY_FIRST_SEEN = "first_seen"

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /** core 就绪后调用（CoreRuntime.initialize 成功路径）；幂等、fail-silent。 */
    fun onCoreReady(context: Context) {
        val app = context.applicationContext
        scope.launch {
            try {
                val core = CoreRuntime.core.first { it != null } ?: return@launch
                val prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                val enabled = prefs.getBoolean(KEY_ENABLED, true)
                runCatching { core.statsSetEnabled(enabled) }
                if (!enabled) return@launch // 关闭态：不记事件、不外发
                val launches = prefs.getLong(KEY_LAUNCHES, 0L) + 1
                val firstSeen = prefs.getString(KEY_FIRST_SEEN, null)
                    ?: SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
                prefs.edit().putLong(KEY_LAUNCHES, launches).putString(KEY_FIRST_SEEN, firstSeen).apply()
                val fields = listOf(
                    "客户端类型", "android",
                    "软件版本", app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: "",
                    "系统架构", Build.SUPPORTED_ABIS.firstOrNull() ?: "",
                    "系统语言代码", Locale.getDefault().toString(),
                    "启动次数", launches.toString(),
                    "首次上报", firstSeen,
                )
                runCatching { core.statsReportEvent(fields) }
                runCatching { core.statsFlush() } // 12h 去抖 + 退避在 core 内；失败静默
            } catch (t: Throwable) {
                Log.d(TAG, "stats fail-silent: ${t.javaClass.simpleName}: ${t.message}")
            }
        }
    }

    /** 开关读写（设置页接线用；关闭立即清空队列零外发）。 */
    fun setEnabled(context: Context, enabled: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_ENABLED, enabled).apply()
        scope.launch {
            try {
                CoreRuntime.core.first { it != null }?.statsSetEnabled(enabled)
            } catch (_: Throwable) { /* fail-silent */ }
        }
    }

    fun isEnabled(context: Context): Boolean =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY_ENABLED, true)
}
