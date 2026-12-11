package com.jmail.app.work

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.jmail.app.data.CoreRuntime
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrivacyGate
import com.jmail.app.notify.NotifyHelper
import uniffi.jmail_api.SyncEventRecord
import uniffi.jmail_api.SyncProgressCallback
import uniffi.jmail_api.SyncReport

/**
 * 周期同步 Worker（05 §5.1「第 1 级」底座，永远在）。
 *
 * - 周期 15/30/60 分钟由设置页选择（[SyncScheduler] 以 UPDATE 策略防重复注册）；
 * - 每账户串行 `syncAccount`（核心保证单账户单飞行，Worker 不自建锁）；
 * - `pulledNew > 0` 时发新邮件通知，深链到该账户收件箱最新会话（thread_id 分组）；
 * - 指数退避由核心 `sync_state` 记录，Worker 失败只返回 retry 让 WorkManager 兜。
 */
class SyncWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

    companion object {
        private const val TAG = "JmailWork"
    }

    override suspend fun doWork(): Result {
        val context = applicationContext
        // R-20261211-022 第二道门禁：注册层已挡，但 Worker 可能在「同意 → 撤销同意/清数据」
        // 之前就被系统排上队，故执行层再判一次（纵深防御，且不消耗重试配额）。
        if (!PrivacyGate.evaluate(
                privacyAccepted = PrefsStore.privacyAccepted(context),
                notificationsGranted = NotifyHelper.notificationsGranted(context),
                realtimeEnabled = PrefsStore.realtimeEnabled(context),
            ).allowSyncWorker
        ) {
            DiagLog.add(TAG, "周期同步：隐私未同意 → 跳过本次（不 retry，避免退避抖动）")
            return Result.success()
        }
        if (!CoreRuntime.initialize(context)) {
            DiagLog.add(TAG, "周期同步：core 未就绪，交回 WorkManager 退避")
            return Result.retry()
        }
        val accounts = runCatching { CoreRuntime.call { it.listAccounts() } }.getOrElse { e ->
            DiagLog.add(TAG, "周期同步：读账户失败 ${e.javaClass.simpleName}")
            return Result.retry()
        }
        var pulled = 0L
        for (account in accounts) {
            if (!account.isEnabled) continue
            val report: SyncReport? = runCatching {
                CoreRuntime.call { core ->
                    core.syncAccount(account.id, object : SyncProgressCallback {
                        override fun onEvent(event: SyncEventRecord) = Unit
                    })
                }
            }.getOrElse { e ->
                DiagLog.add(TAG, "周期同步：账户 ${account.id} 失败 ${e.javaClass.simpleName}")
                // R-20261111-011 ③：`security` 渠道在 TOFU/证书异常时真发（此前无生产者）。
                // core 目前不经回调上报"证书指纹变了"，最直接的可观测信号就是同步失败的原文；
                // 用关键词判定 + 每账户进程内去重，宁可少发不误报。
                val detail = e.message.orEmpty()
                if (NotifyHelper.looksLikeTlsError(detail)) {
                    val label = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
                    DiagLog.add(TAG, "账户 ${account.id} 同步失败命中 TLS/证书关键词 → 安全提醒")
                    NotifyHelper.notifyTlsOnce(context, label, detail)
                }
                null
            }
            if (report != null && report.pulledNew > 0) {
                pulled += report.pulledNew
                val thread = runCatching { CoreRuntime.call { c -> c.listThreads(account.id, null, 0, 1) } }
                    .getOrDefault(emptyList())
                    .firstOrNull()
                val label = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
                NotifyHelper.newMail(
                    context = context,
                    accountId = account.id,
                    accountLabel = label,
                    threadId = thread?.threadId ?: 0L,
                    sender = thread?.fromText ?: label,
                    subject = thread?.subject ?: "",
                    count = report.pulledNew,
                )
            }
        }
        DiagLog.add(TAG, "周期同步完成 新邮件 $pulled")
        return Result.success()
    }
}
