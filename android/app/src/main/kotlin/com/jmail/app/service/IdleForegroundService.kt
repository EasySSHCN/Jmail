package com.jmail.app.service

import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.jmail.app.data.CoreRuntime
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrivacyGate
import com.jmail.app.data.SyncSignals
import com.jmail.app.notify.NotifyHelper
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_api.SyncEventRecord
import uniffi.jmail_api.SyncProgressCallback

/**
 * 实时收信前台服务（05 §5.2「第 2 级」）：`foregroundServiceType="dataSync"` + 常驻低调通知
 * （渠道 `sync_status`，IMPORTANCE_MIN）。
 *
 * **本波接真 IDLE**（core 已导出 `startIdle(accountId)` / `stopIdle(accountId)` /
 * `isIdleRunning(accountId)`，连接、29 分钟预算循环、断线退避重连全在 core 内部）：
 * 1. 启动时为每个启用账户 `startIdle`（返回 false = 已在运行，幂等）；
 * 2. IDLE **无回调参数**（真实签名只有 accountId），故壳侧补一层「数值变化探测」：
 *    每 [WATCH_INTERVAL_MS] 比较该账户会话总数，增长即发新邮件通知（深链到最新会话）
 *    并 `SyncSignals.emit` 让前台 UI 立即刷新；
 * 3. 全部账户 IDLE 启动失败（离线首次登录/服务器不支持 IDLE）→ 回退 [FALLBACK_INTERVAL_MS]
 *    周期的 `syncAccount` 轮询，并写诊断日志（降级可见，不静默）。
 *
 * Android 15（API 35）dataSync 6h/24h 限额：`onTimeout` → 停掉全部 IDLE → 发降级通知 →
 * `stopSelf()`，退回第 1 级 WorkManager 周期同步（05 §5.2）。
 */
class IdleForegroundService : Service() {

    companion object {
        private const val TAG = "JmailIdle"

        const val ACTION_START = "com.jmail.app.action.IDLE_START"
        const val ACTION_STOP = "com.jmail.app.action.IDLE_STOP"

        private const val NOTIFICATION_ID = 9101

        /** IDLE 在跑时的「变化探测」周期（不做网络请求，只读本地库）。 */
        private const val WATCH_INTERVAL_MS = 60_000L

        /** IDLE 不可用时的回退轮询周期（真拉取）。 */
        private const val FALLBACK_INTERVAL_MS = 120_000L

        fun start(context: Context) {
            val intent = Intent(context, IdleForegroundService::class.java).setAction(ACTION_START)
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, IdleForegroundService::class.java).setAction(ACTION_STOP)
            runCatching { context.startService(intent) }
                .onFailure { Log.w(TAG, "stop 请求下发失败: ${it.message}") }
        }

        /** 收尾专用作用域：服务作用域会被 cancel，退订 IDLE 必须在独立作用域跑完。 */
        private val teardown = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var loopJob: Job? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                DiagLog.add(TAG, "实时收信：用户关闭 → 停止全部 IDLE 通道")
                loopJob?.cancel()
                stopAllIdleAsync { stopSelf() }
                return START_NOT_STICKY
            }
            else -> startForegroundAndLoop()
        }
        return START_STICKY
    }

    private fun startForegroundAndLoop() {
        val notification = NotifyHelper.syncStatusNotification(
            this,
            getString(com.jmail.app.R.string.notify_sync_realtime_detail),
        )
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, type)
        DiagLog.add(TAG, "实时收信前台服务启动（dataSync / IDLE）")
        if (loopJob?.isActive == true) return
        loopJob = scope.launch { runLoop() }
    }

    private suspend fun loadAccounts(): List<AccountSummaryRecord> =
        runCatching { CoreRuntime.call { it.listAccounts() } }.getOrElse { e ->
            Log.w(TAG, "读账户失败: ${e.message}")
            DiagLog.add(TAG, "实时收信：读账户失败 ${e.javaClass.simpleName}")
            emptyList()
        }

    private suspend fun runLoop() {
        // R-20261211-022 第三道门禁：服务可能被 START_STICKY 复活或从设置页开关拉起，
        // 未同意隐私时立即自停（IMAP 长连接是本产品最大的出站面）。
        val decision = PrivacyGate.evaluate(
            privacyAccepted = PrefsStore.privacyAccepted(this),
            notificationsGranted = NotifyHelper.notificationsGranted(this),
            realtimeEnabled = PrefsStore.realtimeEnabled(this),
        )
        if (!decision.allowIdleService) {
            DiagLog.add(TAG, "实时收信：隐私未同意或开关关闭 → 服务自停（零联网）")
            stopSelf()
            return
        }
        if (!CoreRuntime.initialize(this)) {
            DiagLog.add(TAG, "实时收信：core 初始化失败，服务自停")
            stopSelf()
            return
        }
        val accounts = loadAccounts().filter { it.isEnabled }
        if (accounts.isEmpty()) {
            DiagLog.add(TAG, "实时收信：无启用账户，服务自停")
            stopSelf()
            return
        }

        var started = 0
        for (account in accounts) {
            val ok = runCatching { CoreRuntime.call { it.startIdle(account.id) } }.getOrElse { e ->
                Log.w(TAG, "账户 ${account.id} startIdle 失败: ${e.message}")
                DiagLog.add(TAG, "IDLE 启动失败 账户${account.id}: ${e.javaClass.simpleName}")
                false
            }
            if (ok) started++
        }
        DiagLog.add(TAG, "IDLE 通道：新启动 $started/${accounts.size}（false = 已在运行）")

        // 已运行的通道也算成功（幂等：二次进入服务时 startIdle 全返回 false）
        val running = accounts.count { acc ->
            runCatching { CoreRuntime.call { it.isIdleRunning(acc.id) } }.getOrDefault(false)
        }
        if (running > 0) {
            watchLoop(accounts)
        } else {
            DiagLog.add(TAG, "IDLE 全部不可用 → 回退周期轮询同步")
            fallbackPollLoop(accounts)
        }
    }

    /**
     * IDLE 在跑：只做「本地会话数增长探测」——网络与协议全在 core，壳侧零额外请求。
     * 增长 → 通知（深链）+ UI 刷新信号。
     */
    private suspend fun watchLoop(accounts: List<AccountSummaryRecord>) {
        val baseline = LinkedHashMap<Long, Long>()
        for (acc in accounts) baseline[acc.id] = threadCount(acc.id)
        while (scope.isActive) {
            if (!PrefsStore.realtimeEnabled(this)) {
                DiagLog.add(TAG, "实时收信：开关已关闭 → 停止通道")
                stopAllIdleAsync { stopSelf() }
                return
            }
            delay(WATCH_INTERVAL_MS)
            for (acc in accounts) {
                val now = threadCount(acc.id)
                val prev = baseline[acc.id]
                if (prev == null) {
                    baseline[acc.id] = now
                    continue
                }
                if (now > prev) {
                    baseline[acc.id] = now
                    onRemoteChange(acc, now - prev)
                }
            }
        }
    }

    private suspend fun threadCount(accountId: Long): Long =
        runCatching { CoreRuntime.call { it.listThreadsCount(accountId, null) } }
            .getOrElse { e ->
                Log.w(TAG, "读会话数失败（账户 $accountId）: ${e.message}")
                -1L
            }

    /** 有新会话：发通知 + 通知 UI 刷新（IDLE 无回调，这是壳侧的等效事件面）。 */
    private suspend fun onRemoteChange(account: AccountSummaryRecord, delta: Long) {
        val label = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
        val latest = runCatching {
            val inbox = CoreRuntime.call { c -> c.listFolders(account.id) }
                .firstOrNull { it.specialUse == uniffi.jmail_model.SpecialUse.INBOX }
            CoreRuntime.call { c -> c.listThreads(account.id, inbox?.id, 0, 1) }.firstOrNull()
        }.getOrNull()
        DiagLog.add(TAG, "IDLE 变更 账户${account.id} +${delta} 会话")
        SyncSignals.emit(account.id)
        NotifyHelper.newMail(
            context = this,
            accountId = account.id,
            accountLabel = label,
            threadId = latest?.threadId ?: 0L,
            sender = latest?.fromText ?: label,
            subject = latest?.subject ?: "",
            count = delta,
        )
    }

    /** IDLE 不可用时的降级路径：周期 `syncAccount`（真拉取）。 */
    private suspend fun fallbackPollLoop(accounts: List<AccountSummaryRecord>) {
        while (scope.isActive) {
            if (!PrefsStore.realtimeEnabled(this)) {
                DiagLog.add(TAG, "实时收信：开关已关闭 → 停止回退轮询")
                stopSelf()
                return
            }
            for (account in accounts) {
                val before = threadCount(account.id)
                runCatching {
                    CoreRuntime.call { core ->
                        core.syncAccount(account.id, object : SyncProgressCallback {
                            override fun onEvent(event: SyncEventRecord) = Unit
                        })
                    }
                }.onFailure { e ->
                    Log.w(TAG, "账户 ${account.id} 轮询同步失败: ${e.message}")
                    DiagLog.add(TAG, "回退轮询：账户${account.id} 失败 ${e.javaClass.simpleName}")
                }
                val after = threadCount(account.id)
                if (before >= 0 && after > before) onRemoteChange(account, after - before)
            }
            delay(FALLBACK_INTERVAL_MS)
        }
    }

    /** 停掉全部 IDLE 通道（独立作用域跑完，不受服务作用域 cancel 影响）。 */
    private fun stopAllIdleAsync(onDone: () -> Unit = {}) {
        teardown.launch {
            runCatching {
                val accounts = CoreRuntime.call { it.listAccounts() }
                for (account in accounts) {
                    runCatching { CoreRuntime.call { c -> c.stopIdle(account.id) } }
                        .onFailure { e ->
                            Log.w(TAG, "stopIdle 失败（账户 ${account.id}）: ${e.message}")
                        }
                }
            }.onFailure { Log.w(TAG, "退订 IDLE 时读账户失败: ${it.message}") }
            DiagLog.add(TAG, "全部 IDLE 通道已停止")
            onDone()
        }
    }

    /** Android 15 dataSync 额度耗尽：停 IDLE → 降级通知 → 自停（回退周期同步）。 */
    override fun onTimeout(startId: Int, fgsType: Int) {
        DiagLog.add(TAG, "Android 15 dataSync 额度耗尽 → 降级周期同步")
        loopJob?.cancel()
        stopAllIdleAsync()
        NotifyHelper.realtimeDegraded(this)
        stopSelf(startId)
    }

    override fun onDestroy() {
        loopJob?.cancel()
        scope.cancel()
        // 服务被系统杀掉时也尽量把 IDLE 通道收回（独立作用域，不阻塞主线程）
        stopAllIdleAsync()
        DiagLog.add(TAG, "实时收信前台服务结束")
        super.onDestroy()
    }
}
