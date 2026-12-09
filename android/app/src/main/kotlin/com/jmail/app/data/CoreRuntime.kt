package com.jmail.app.data

import android.content.Context
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext
import uniffi.jmail_api.JmailCore
import java.io.File
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

/**
 * 进程单例 core 运行时（05 §3.1/§3.2 接线）：
 * - JmailCore(dbPath, dataDir, masterPassword) 三参构造（绑定生成代码唯一业务构造）；
 * - dataDir = noBackupFilesDir/jmail/（05 §4 红线：数据真源 Rust SQLite 落 noBackupFilesDir，
 *   随系统备份排除凭据与库文件）；
 * - masterPassword 内测简化口径（brief D-04a）：首启随机生成持久于 dataDir/master.pass
 *   （应用私有目录，非 root 不可读），Android Keystore AES-256-GCM 桥（D-15）后置 W7——
 *   届时 KEK 换 Keystore、secrets.enc 重包装，本文件只换密钥来源一行；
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
                val master = loadOrCreateMasterPassword(File(dataDir, "master.pass"))
                _core.value?.close()
                _core.value = JmailCore(
                    dbPath = dbPath.absolutePath,
                    dataDir = dataDir.absolutePath,
                    masterPassword = master,
                )
                _initError.value = null
                Log.i(TAG, "JmailCore ready: ${dataDir.absolutePath}")
            }
            return true
        } catch (t: Throwable) {
            // so 缺失（UnsatisfiedLinkError）与门面构造失败（JmailException）统一降级：
            // JNA Native.load 失败通常被 uniffi 包装为 RuntimeException，一并兜住。
            _core.value = null
            _initError.value = CoreError.init(t)
            Log.w(TAG, "JmailCore init failed: ${t.javaClass.name}: ${t.message}")
            return false
        } finally {
            initializing.set(false)
        }
    }

    /**
     * 便携主密码（portable-master-password 档，绑定注释：非 Windows + Some → Argon2id+XChaCha20）。
     * 首启随机 UUID 写入 master.pass；后续启动读回。W7 换 Keystore 后此文件退役。
     */
    private fun loadOrCreateMasterPassword(file: File): String {
        if (file.isFile) {
            val saved = file.readText().trim()
            if (saved.isNotEmpty()) return saved
        }
        val fresh = UUID.randomUUID().toString()
        file.writeText(fresh)
        return fresh
    }

    /** 门面 suspend 调用统一 IO 调度 + 空核守卫（05 §3.2 约定）。 */
    suspend fun <T> call(block: suspend (JmailCore) -> T): T {
        val c = _core.value ?: throw IllegalStateException("core not initialized")
        return withContext(Dispatchers.IO) { block(c) }
    }
}
