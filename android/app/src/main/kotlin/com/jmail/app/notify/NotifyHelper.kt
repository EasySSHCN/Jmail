package com.jmail.app.notify

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.jmail.app.MainActivity
import com.jmail.app.R
import com.jmail.app.data.PrefsStore
import java.util.Calendar
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * 通知发出一层（05 §6：渠道矩阵 / 免打扰 / 锁屏预览 / thread_id 分组折叠 / 点击深链）。
 *
 * 纪律：
 * - 所有入口先过 [allowed]（通知开关 + 运行时权限 + 账户静音 + 免打扰时段），拦截原因写诊断日志；
 * - 锁屏预览关闭时用 `setPublicVersion` 把锁屏内容降级为「新邮件 N 封」（05 §6 隐私模板）；
 * - 点击深链 = `MainActivity` + `EXTRA_THREAD_ID`，[DeepLink] 中转给 Compose 导航。
 */
object NotifyHelper {

    const val EXTRA_THREAD_ID = "jmail.extra.THREAD_ID"
    private const val PERMISSION_REQUEST_CODE = 4101

    private val _notifySeq = MutableStateFlow(1)

    /** 通知权限状态（设置页展示/首启申请判定用）。 */
    fun notificationsGranted(context: Context): Boolean {
        val granted = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
        return granted && NotificationManagerCompat.from(context).areNotificationsEnabled()
    }

    /** 首启隐私同意后申请一次 POST_NOTIFICATIONS（05 §6；拒绝则降级为应用内红点）。 */
    fun requestPermission(activity: Activity) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (notificationsGranted(activity)) return
        ActivityCompat.requestPermissions(
            activity,
            arrayOf(Manifest.permission.POST_NOTIFICATIONS),
            PERMISSION_REQUEST_CODE,
        )
    }

    /** 统一闸门：开关 / 权限 / 账户静音 / 免打扰。 */
    private fun allowed(context: Context, accountId: Long?): Boolean {
        if (!PrefsStore.notificationsEnabled(context)) return false
        if (!notificationsGranted(context)) return false
        if (accountId != null && accountId in PrefsStore.mutedAccountIds(context)) return false
        if (inQuietHours(context)) return false
        return true
    }

    private fun inQuietHours(context: Context): Boolean {
        if (!PrefsStore.quietHoursEnabled(context)) return false
        val cal = Calendar.getInstance()
        val now = cal.get(Calendar.HOUR_OF_DAY) * 60 + cal.get(Calendar.MINUTE)
        val start = PrefsStore.quietStartMinute(context)
        val end = PrefsStore.quietEndMinute(context)
        return if (start <= end) now in start until end else (now >= start || now < end)
    }

    private fun deepLinkIntent(context: Context, threadId: Long): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_VIEW
            putExtra(EXTRA_THREAD_ID, threadId)
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        return PendingIntent.getActivity(
            context,
            (threadId % Int.MAX_VALUE).toInt(),
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /**
     * 通知动作 PendingIntent（R-20261111-011 ①）：显式广播到 [NotifyActionReceiver]。
     * requestCode 用 threadId 二次取模 + action 偏移，保证同会话的「已读」「归档」互不覆盖。
     */
    private fun actionIntent(
        context: Context,
        threadId: Long,
        action: String,
        notificationId: Int,
    ): PendingIntent {
        val intent = Intent(context, NotifyActionReceiver::class.java).apply {
            this.action = action
            putExtra(NotifyActionReceiver.EXTRA_THREAD_ID, threadId)
            putExtra(NotifyActionReceiver.EXTRA_NOTIFICATION_ID, notificationId)
        }
        val seed = (threadId % 100_000).toInt() * 10 + notificationId
        return PendingIntent.getBroadcast(
            context,
            seed,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /** 新邮件通知（按 thread_id 分组折叠；count > 1 时补一条组摘要）。 */
    fun newMail(
        context: Context,
        accountId: Long,
        accountLabel: String,
        threadId: Long,
        sender: String,
        subject: String,
        count: Long,
    ) {
        if (!allowed(context, accountId)) return
        val manager = NotificationManagerCompat.from(context)
        val lockPreview = PrefsStore.lockScreenPreview(context)
        val title = if (lockPreview) "$accountLabel · $sender" else context.getString(R.string.notify_new_mail_title)
        val body = if (lockPreview) subject else context.getString(R.string.notify_new_mail_body, count.toInt())
        val groupKey = "jmail_thread_$threadId"

        // 通知内联动作（R-20261111-011 ①）：标记已读 / 归档 —— 不打开 App 就能处理掉，
        // 与桌面端通知动作语义对齐；失败在 [NotifyActionReceiver] 内落诊断日志。
        val childId = (threadId % 100_000).toInt() + 1000
        val child = NotificationCompat.Builder(context, NotifyChannels.MAIL_NEW)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setGroup(groupKey)
            .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_SUMMARY)
            .setAutoCancel(true)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setContentIntent(deepLinkIntent(context, threadId))
            .addAction(
                0,
                context.getString(R.string.notify_action_mark_read),
                actionIntent(context, threadId, NotifyActionReceiver.ACTION_MARK_READ, childId),
            )
            .addAction(
                0,
                context.getString(R.string.notify_action_archive),
                actionIntent(context, threadId, NotifyActionReceiver.ACTION_ARCHIVE, childId),
            )
            .setVisibility(
                if (lockPreview) NotificationCompat.VISIBILITY_PUBLIC
                else NotificationCompat.VISIBILITY_PRIVATE,
            )
            .setPublicVersion(publicVersion(context, count))
            .build()

        manager.notify(childId, child)

        if (count > 1) {
            val summary = NotificationCompat.Builder(context, NotifyChannels.MAIL_NEW)
                .setSmallIcon(android.R.drawable.ic_dialog_email)
                .setContentTitle(context.getString(R.string.notify_new_mail_group_title))
                .setContentText(context.getString(R.string.notify_new_mail_body, count.toInt()))
                .setGroup(groupKey)
                .setGroupSummary(true)
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_SUMMARY)
                .setAutoCancel(true)
                .setContentIntent(deepLinkIntent(context, threadId))
                .build()
            manager.notify(threadId.toInt(), summary)
        }
        _notifySeq.value += 1
    }

    /** 锁屏公开版本（05 §6 PublicVersion：仅「新邮件 N 封」，零发件人/主题泄漏）。 */
    private fun publicVersion(context: Context, count: Long): Notification =
        NotificationCompat.Builder(context, NotifyChannels.MAIL_NEW)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(context.getString(R.string.notify_new_mail_title))
            .setContentText(context.getString(R.string.notify_new_mail_body, count.toInt()))
            .build()

    /** 发件失败（重试耗尽，D-14 failed 队列）。 */
    fun sendFailed(context: Context, failed: Long, detail: String) {
        if (!allowed(context, null)) return
        val notif = NotificationCompat.Builder(context, NotifyChannels.SEND_FAILED)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(context.getString(R.string.notify_send_failed_title, failed.toInt()))
            .setContentText(detail)
            .setStyle(NotificationCompat.BigTextStyle().bigText(detail))
            .setAutoCancel(true)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setContentIntent(deepLinkIntent(context, -1L))
            .build()
        NotificationManagerCompat.from(context).notify(2201, notif)
    }

    /** 安全提醒（TOFU 证书变更 / 反钓鱼高危）。
     *
     *  R-20261111-011 ③：本方法此前**无任何调用方**（渠道空转）。现在有两个真实生产者：
     *  1. [com.jmail.app.work.SyncWorker] 同步失败且错误文本命中 TLS/证书关键词 → TOFU/证书异常；
     *  2. 阅读页遇到高危 riskFlags（SPF/DKIM/DMARC fail 或仿冒位）→ [notifyRiskOnce]（同一会话只发一次）。
     */
    fun security(context: Context, title: String, body: String) {
        if (!allowed(context, null)) return
        val notif = NotificationCompat.Builder(context, NotifyChannels.SECURITY)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setAutoCancel(true)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .build()
        NotificationManagerCompat.from(context).notify(2301, notif)
    }

    /** 已提醒过高危风险的会话（进程内去重：同会话只打扰一次，用户再看不再弹）。 */
    private val riskNotified = java.util.Collections.synchronizedSet(HashSet<Long>())

    /**
     * 反钓鱼高危提醒（一次性）：`riskFlags` 命中「可确定性判伪」的位才发。
     *
     * 位口径（docs/07 §12 + ADR v0.3b 5 位现行口径）：bit0 显示名仿冒 / bit1 Punycode 同形字 /
     * bit3 链接文本与真实 URL 不一致 / bit5 SPF fail / bit6 DKIM fail / bit7 DMARC fail。
     * 取值保守 —— 只把「fail 与仿冒」当高危，"无法验证（none/softfail）"不弹通知（噪声太大）。
     */
    fun notifyRiskOnce(
        context: Context,
        threadId: Long,
        riskFlags: Long,
        subject: String?,
    ) {
        if (riskFlags == 0L) return
        val critical = 1L or (1L shl 1) or (1L shl 3) or (1L shl 5) or (1L shl 6) or (1L shl 7)
        if (riskFlags and critical == 0L) return
        if (!riskNotified.add(threadId)) return
        security(
            context = context,
            title = context.getString(R.string.notify_security_risk_title),
            body = context.getString(
                R.string.notify_security_risk_body,
                subject?.takeIf { it.isNotBlank() } ?: context.getString(R.string.read_no_subject),
            ),
        )
    }

    /**
     * 证书/TLS 异常提醒（TOFU 变更的最直接可观测信号）。
     *
     * core 侧 TOFU 判定在 rustls 验证器内完成，目前不向壳侧抛结构化事件（无 `cert_changed`
     * 回调，见交付报告遗留）；因此以「同步失败 + 错误文本命中证书/TLS 关键词」为触发条件，
     * 宁可少发也不误报 —— 一旦 core 补事件，把本方法改为事件驱动即可，通知侧无需改。
     */
    fun notifyTlsOnce(context: Context, accountLabel: String, detail: String) {
        if (!tlsNotified.add(accountLabel)) return
        security(
            context = context,
            title = context.getString(R.string.notify_security_tls_title, accountLabel),
            body = detail.take(300),
        )
    }

    /** 已提醒过 TLS 异常的账户（进程内去重）。 */
    private val tlsNotified = java.util.Collections.synchronizedSet(HashSet<String>())

    /** 错误文本是否指向证书/TLS 问题（多语言关键词，与 core 错误原文对齐）。 */
    fun looksLikeTlsError(detail: String): Boolean {
        val text = detail.lowercase()
        return listOf("certificate", "cert", "tls", "ssl", "handshake", "证书", "自签名", "unknown issuer")
            .any { text.contains(it) }
    }

    /** 前台服务常驻通知（渠道 sync_status，IMPORTANCE_MIN：无声，可单独关闭）。 */
    fun syncStatusNotification(context: Context, detail: String): Notification =
        NotificationCompat.Builder(context, NotifyChannels.SYNC_STATUS)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(context.getString(R.string.notify_sync_running))
            .setContentText(detail)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .setSilent(true)
            .build()

    /** Android 15 dataSync 额度耗尽降级提示（05 §5.2：onTimeout → 切周期同步 + 通知）。 */
    fun realtimeDegraded(context: Context) {
        if (!allowed(context, null)) return
        val notif = NotificationCompat.Builder(context, NotifyChannels.SYNC_STATUS)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(context.getString(R.string.sync_degraded_title))
            .setContentText(context.getString(R.string.sync_degraded_body))
            .setStyle(
                NotificationCompat.BigTextStyle().bigText(context.getString(R.string.sync_degraded_body)),
            )
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(2101, notif)
    }
}

/**
 * 通知点击深链中转（Notification → MainActivity Intent extra → Compose 导航）。
 * 单进程单值：Compose 侧消费后 [consume] 置空，避免重复跳转。
 */
object DeepLink {
    private val _threadId = MutableStateFlow<Long?>(null)
    val threadId: StateFlow<Long?> = _threadId

    fun post(id: Long) {
        if (id > 0) _threadId.value = id
    }

    fun consume() {
        _threadId.value = null
    }
}
