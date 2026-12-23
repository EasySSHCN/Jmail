package com.jmail.app.data

import android.content.Context
import android.util.Log
import com.jmail.app.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext
import uniffi.jmail_api.JmailCore
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * 进程单例 core 运行时（05 §3.1/§3.2 接线）：
 * - JmailCore(dbPath, dataDir, masterPassword) 三参构造（绑定生成代码唯一业务构造）；
 * - dataDir = noBackupFilesDir/jmail/（05 §4 红线：数据真源 Rust SQLite 落 noBackupFilesDir，
 *   随系统备份排除凭据与库文件）；
 * - masterPassword 走 [MasterSecretStore]（D-15 / 05 §3.2 AndroidKeyStoreBridge 落地）：
 *   Keystore KEK（AES-256-GCM，不可导出）封装为 `master.enc`；旧版明文 `master.pass` 首次
 *   启动一次性迁移并删除；release 无明文路径（Keystore 不可用即 fail-fast → 错误卡）；
 * - 所有门面调用固定 Dispatchers.IO（05 §3.2：核心内部 tokio 自管，UI 线程零阻塞）；
 * - so 加载/构造失败 → coreAvailable=false，页面降级错误卡 + 重试（不允许白屏 crash）。
 */
object CoreRuntime {

    private const val TAG = "JmailCore"

    private val _core = MutableStateFlow<JmailCore?>(null)
    /** 当前 core 实例；null = 未初始化或初始化失败（UI 走降级态）。 */
    val core: StateFlow<JmailCore?> = _core

    private val _initError = MutableStateFlow<CoreError?>(null)
    /** 初始化失败错误（错误卡文案数据面）；重试成功后清空。 */
    val initError: StateFlow<CoreError?> = _initError

    private val initializing = AtomicBoolean(false)

    /**
     * 初始化（幂等）：已成功即直接返回；失败可重复调用（重试按钮路径）。
     * 抛出与捕获均在调用方语义：成功返回 true；失败填充 [initError] 并返回 false。
     */
    suspend fun initialize(context: Context): Boolean {
        if (_core.value != null) return true
        if (!initializing.compareAndSet(false, true)) return _core.value != null
        try {
            withContext(Dispatchers.IO) {
                val dataDir = File(context.noBackupFilesDir, "jmail").apply { mkdirs() }
                val dbPath = File(dataDir, "jmail.db")
                val master = MasterSecretStore.loadOrCreate(context, dataDir)
                _core.value?.close()
                _core.value = JmailCore(
                    dbPath = dbPath.absolutePath,
                    dataDir = dataDir.absolutePath,
                    masterPassword = master.value,
                )
                _initError.value = null
                Log.i(TAG, "JmailCore ready: ${dataDir.absolutePath} master=${master.source}")
                DiagLog.add(TAG, "core 就绪（master 来源 ${master.source}）")
                // 匿名统计上报接线（R-20261214-004）：core 就绪即记录启动事件并尝试刷新队列（fail-silent）
                StatsReport.onCoreReady(context)
            }
            return true
        } catch (t: Throwable) {
            // so 缺失（UnsatisfiedLinkError）与门面构造失败（JmailException）统一降级：
            // JNA Native.load 失败通常被 uniffi 包装为 RuntimeException，一并兜住。
            _core.value = null
            // 安全存储不可恢复（P0）：给专用文案卡（含「请勿卸载应用 / 重启后重试」指引），
            // 走同一张错误卡 + 重试按钮；绝不静默、绝不覆盖既有密钥。
            _initError.value = if (t is MasterSecretStore.SecurityStorageException) {
                CoreError(
                    R.string.err_secure_store,
                    context.getString(R.string.err_secure_store_hint) + " · " + (t.message ?: ""),
                )
            } else {
                CoreError.init(t)
            }
            Log.w(TAG, "JmailCore init failed: ${t.javaClass.name}: ${t.message}")
            DiagLog.add(TAG, "core 初始化失败: ${t.javaClass.simpleName}: ${t.message}")
            return false
        } finally {
            initializing.set(false)
        }
    }

    /** 门面 suspend 调用统一 IO 调度 + 空核守卫（05 §3.2 约定）。 */
    suspend fun <T> call(block: suspend (JmailCore) -> T): T {
        val c = _core.value ?: throw IllegalStateException("core not initialized")
        return withContext(Dispatchers.IO) { block(c) }
    }
}
