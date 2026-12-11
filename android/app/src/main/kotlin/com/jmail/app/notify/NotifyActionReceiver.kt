package com.jmail.app.notify

import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import com.jmail.app.data.CoreRuntime
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrivacyState
import kotlinx.coroutines.runBlocking
import uniffi.jmail_model.SpecialUse

/**
 * 通知内联动作接收器（R-20261111-011 ①：通知 Action）。
 *
 * 为什么需要：新邮件通知原先只有一个点击深链——用户想"看过了就别再提醒"必须先进 App、
 * 找到那封、点开、再返回；「归档」更是要 3~4 步。通知栏直接给两个动作（标记已读 / 归档）
 * 是桌面端（Windows 通知）已有的能力，移动端补齐后语义一致。
 *
 * 实现纪律：
 * - **只走 core 门面**（AGENTS 红线 2）：`listThreadMessages` / `setMessageFlags` /
 *   `listFolders` / `moveMessage`，零 SQL 零协议；
 * - 广播是 `goAsync` + `runBlocking` 的短任务（core 调用是挂起的），异常一律吞成诊断日志
 *   ——通知动作失败不能让系统弹出 ANR；
 * - 动作用完即取消该通知（用户已经处理，留着就是噪音）。
 */
class NotifyActionReceiver : BroadcastReceiver() {

    companion object {
        private const val TAG = "JmailNotifyAction"

        const val ACTION_MARK_READ = "com.jmail.app.action.NOTIFY_MARK_READ"
        const val ACTION_ARCHIVE = "com.jmail.app.action.NOTIFY_ARCHIVE"

        const val EXTRA_THREAD_ID = "jmail.extra.NOTIFY_THREAD_ID"
        const val EXTRA_NOTIFICATION_ID = "jmail.extra.NOTIFY_ID"
    }

    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action ?: return
        val threadId = intent.getLongExtra(EXTRA_THREAD_ID, -1L)
        val notificationId = intent.getIntExtra(EXTRA_NOTIFICATION_ID, -1)
        if (threadId <= 0) return
        val pending = goAsync()
        Thread {
            try {
                runBlocking {
                    // 通知动作必然发生在"用户已看到邮件"之后，但仍守隐私门禁：
                    // 未同意时连本地库都不该被这条外部入口驱动（纵深防御）
                    if (!PrivacyState.accepted()) {
                        DiagLog.add(TAG, "隐私未同意 → 忽略通知动作 $action")
                        return@runBlocking
                    }
                    if (!CoreRuntime.initialize(context.applicationContext)) {
                        DiagLog.add(TAG, "core 未就绪 → 通知动作 $action 丢弃")
                        return@runBlocking
                    }
                    when (action) {
                        ACTION_MARK_READ -> markThreadSeen(threadId)
                        ACTION_ARCHIVE -> archiveThread(threadId)
                    }
                }
            } catch (t: Throwable) {
                // 通知动作失败不打断用户：写诊断 + logcat，通知自然过期
                Log.w(TAG, "通知动作失败 $action: ${t.message}")
                DiagLog.add(TAG, "通知动作失败 $action: ${t.javaClass.simpleName}")
            } finally {
                if (notificationId > 0) {
                    runCatching {
                        context.getSystemService(NotificationManager::class.java)
                            ?.cancel(notificationId)
                    }
                }
                pending.finish()
            }
        }.start()
    }

    /** 整会话标记已读（会话内每封置 SEEN 位；与阅读页打开即已读同语义）。 */
    private suspend fun markThreadSeen(threadId: Long) {
        val messages = CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 200) }
        for (m in messages) {
            if (m.flags and MailRepository.FLAG_SEEN == 0L) {
                CoreRuntime.call { c ->
                    c.setMessageFlags(m.id, m.flags or MailRepository.FLAG_SEEN)
                }
            }
        }
        DiagLog.add(TAG, "通知动作：会话 $threadId 标记已读（${messages.size} 封）")
    }

    /** 整会话归档（各封 moveMessage 到该账户 ARCHIVE 夹；无归档夹则退到 TRASH 之外不做）。 */
    private suspend fun archiveThread(threadId: Long) {
        val messages = CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 200) }
        if (messages.isEmpty()) return
        val accountId = messages.first().accountId
        val folders = CoreRuntime.call { c -> c.listFolders(accountId) }
        val archive = folders.firstOrNull { it.specialUse == SpecialUse.ARCHIVE } ?: run {
            DiagLog.add(TAG, "通知动作：账户 $accountId 无归档夹 → 归档跳过")
            return
        }
        for (m in messages) {
            CoreRuntime.call { c -> c.moveMessage(m.id, archive.id) }
        }
        DiagLog.add(TAG, "通知动作：会话 $threadId 已归档到 ${archive.displayName}")
    }
}
