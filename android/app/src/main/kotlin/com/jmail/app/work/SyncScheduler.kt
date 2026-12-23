package com.jmail.app.work

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrivacyGate
import com.jmail.app.notify.NotifyHelper
import java.util.concurrent.TimeUnit

/**
 * 周期同步调度（05 §5.1）：默认 15 min，设置页可选 15/30/60；
 * `ExistingPeriodicWorkPolicy.UPDATE` 防重复注册并即时应用新周期（不丢已排队的跑次）。
 */
object SyncScheduler {

    private const val WORK_NAME = "jmail-periodic-sync"

    /**
     * 按偏好注册/更新周期任务（应用启动、设置页改周期、开关切换时调用）。
     *
     * **R-20261211-022 硬门禁**：隐私未同意时**不注册**（返回 false），并把已存在的同名任务
     * 取消掉 —— 原实现首帧无条件注册，等于「没同意就先排好联网计划」，与本产品
     * 「同意前零联网」的承诺直接冲突。同意后由 JmailApp 立即补一次调度（见其隐私确认回调）。
     */
    fun schedule(context: Context): Boolean {
        val decision = PrivacyGate.evaluate(
            privacyAccepted = PrefsStore.privacyAccepted(context),
            notificationsGranted = NotifyHelper.notificationsGranted(context),
            realtimeEnabled = PrefsStore.realtimeEnabled(context),
        )
        if (!decision.allowSyncWorker) {
            DiagLog.add("Sync", "隐私未同意 → 不注册周期同步（并按门禁撤销既有注册）")
            cancel(context)
            return false
        }
        val minutes = PrefsStore.syncIntervalMinutes(context)
        val request = PeriodicWorkRequestBuilder<SyncWorker>(minutes.toLong(), TimeUnit.MINUTES)
            // 邮件同步不限制充电/电量（05 §5.1：约束默认不限电量，用户可选仅 Wi-Fi 后排波次）
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(
            WORK_NAME,
            ExistingPeriodicWorkPolicy.UPDATE,
            request,
        )
        return true
    }

    fun cancel(context: Context) {
        WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
    }
}
