package com.jmail.app.notify

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.core.content.getSystemService
import com.jmail.app.R

/**
 * 通知渠道（05 §6 渠道矩阵，全部可单独关闭；渠道名走四语资源）。
 *
 * mail_new        HIGH  新邮件（横幅+声音；按 thread_id 分组折叠；带「标记已读/归档」动作）
 * send_failed     DEFAULT 发件重试耗尽（D-14 failed 队列）—— 由 `MailRepository.processOutboxNow`
 *                          的失败态真实产出
 * sync_status     MIN   前台服务常驻（dataSync）
 * security        DEFAULT TOFU 证书变更 / 反钓鱼高危 —— 由 SyncWorker（TLS 关键词）与阅读页
 *                          （高危 riskFlags，一次性）真实产出
 *
 * **R-20261111-011 ④**：原第五个渠道 `mail_important`（Pro 智能通知）已**移除** ——
 * 判定源（core 智能通知规则打分）尚未落地，该渠道从创建起就没有任何生产者，属于"空转渠道"：
 * 它会出现在系统通知设置里让用户以为能关掉某类提醒，实际永远不会有通知。
 * 待 Pro 判定源落地时再连同 [NotifyChannels.ensure] 一起加回（届时必须同时接入生产者）。
 */
object NotifyChannels {

    const val MAIL_NEW = "mail_new"
    const val SEND_FAILED = "send_failed"
    const val SYNC_STATUS = "sync_status"
    const val SECURITY = "security"

    /** 幂等创建（Application 启动 / 首启同意隐私后调用）。 */
    fun ensure(context: Context) {
        val manager = context.getSystemService<NotificationManager>() ?: return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return // minSdk 29，保留分支便于静态检查
        val channels = listOf(
            channel(
                MAIL_NEW,
                context.getString(R.string.notify_channel_mail_new),
                NotificationManager.IMPORTANCE_HIGH,
                context.getString(R.string.notify_channel_mail_new_desc),
            ),
            channel(
                SEND_FAILED,
                context.getString(R.string.notify_channel_send_failed),
                NotificationManager.IMPORTANCE_DEFAULT,
                context.getString(R.string.notify_channel_send_failed_desc),
            ),
            channel(
                SYNC_STATUS,
                context.getString(R.string.notify_channel_sync_status),
                NotificationManager.IMPORTANCE_MIN,
                context.getString(R.string.notify_channel_sync_status_desc),
            ),
            channel(
                SECURITY,
                context.getString(R.string.notify_channel_security),
                NotificationManager.IMPORTANCE_DEFAULT,
                context.getString(R.string.notify_channel_security_desc),
            ),
        )
        manager.createNotificationChannels(channels)
        // 清掉历史安装里残留的 mail_important 渠道（Android 不会自动删除已建渠道，
        // 老用户升级后仍会在系统通知设置里看到一个永远不会有通知的渠道）
        runCatching { manager.deleteNotificationChannel(LEGACY_MAIL_IMPORTANT) }
    }

    /** 历史渠道 id（v0.7.x 建过但从未有生产者；R-20261111-011 ④ 移除）。 */
    private const val LEGACY_MAIL_IMPORTANT = "mail_important"

    private fun channel(id: String, name: String, importance: Int, description: String) =
        NotificationChannel(id, name, importance).apply {
            this.description = description
            enableVibration(importance >= NotificationManager.IMPORTANCE_HIGH)
        }
}
