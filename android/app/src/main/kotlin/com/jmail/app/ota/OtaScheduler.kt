package com.jmail.app.ota

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import java.util.concurrent.TimeUnit

/**
 * 自动检查调度（设置项「自动检查更新」四态）：
 * - 每次启动 → 由 [OtaManager.onAppLaunch] 的 3s 延迟检查承担（不注册周期任务）；
 * - 每天一次 / 每周一次 → WorkManager 唯一周期任务（24h / 168h，联网约束）；
 * - 关闭 → 取消周期任务；
 * - 隐私未同意 → 不注册并取消（05 §5.3 零联网门禁）。
 */
object OtaScheduler {

    private const val WORK_NAME = "jmail-ota-check"

    fun sync(context: Context) {
        val app = context.applicationContext
        if (!PrefsStore.privacyAccepted(app)) {
            cancel(app)
            return
        }
        val mode = OtaAutoCheckMode.fromName(PrefsStore.otaAutoCheckModeName(app))
        val intervalHours = when (mode) {
            OtaAutoCheckMode.DAILY -> 24L
            OtaAutoCheckMode.WEEKLY -> 168L
            else -> {
                cancel(app)
                return
            }
        }
        val request = PeriodicWorkRequestBuilder<OtaCheckWorker>(intervalHours, TimeUnit.HOURS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(app).enqueueUniquePeriodicWork(
            WORK_NAME,
            ExistingPeriodicWorkPolicy.UPDATE,
            request,
        )
    }

    fun cancel(context: Context) {
        runCatching { WorkManager.getInstance(context.applicationContext).cancelUniqueWork(WORK_NAME) }
    }
}

/** 周期检查 Worker：结果写入 OtaManager 状态/待更新候选（下次进前台可弹窗）。 */
class OtaCheckWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result {
        val context = applicationContext
        if (!PrefsStore.privacyAccepted(context)) return Result.success()
        val mode = OtaAutoCheckMode.fromName(PrefsStore.otaAutoCheckModeName(context))
        if (mode != OtaAutoCheckMode.DAILY && mode != OtaAutoCheckMode.WEEKLY) return Result.success()
        if (System.currentTimeMillis() < PrefsStore.otaNextAllowedAt(context)) {
            DiagLog.add("OTA", "周期检查跳过：失败退避中")
            return Result.success()
        }
        OtaManager.init(context)
        val phase = runCatching { OtaManager.checkNow(manual = false) }.getOrNull()
        return if (phase is OtaPhase.Failed) Result.retry() else Result.success()
    }
}
