package com.jmail.app.data

import android.content.Context
import android.util.Log
import com.jmail.app.BuildConfig
import java.io.File
import java.io.FileOutputStream
import java.io.RandomAccessFile
import java.security.SecureRandom
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/**
 * 主密码保管（D-15 / D-04a）。**安全契约（P0 修复后）**：
 *
 * 1. **绝不用新密码覆盖已存在的 `master.enc`**：`master.enc` 存在但 `KeystoreBridge.open()` 失败
 *    （TEE 瞬时故障 / 系统升级 / ROM 异常 / 换机恢复）时——若库里已有数据 → 直接
 *    [SecurityStorageException] fail-fast（UI 出「安全存储不可用」错误卡 + 重试），
 *    旧文件**原样保留**（人工取证可自行改名为 .bak，程序不动原件）。
 * 2. **只有库为空才允许新建主密码**：`jmail.db` / `-wal` / `-shm` / `-journal` 任一非空 = 有数据，
 *    此时缺少可解密钥一律拒绝生成（否则数据库换钥即永久报废）。
 * 3. **任何覆盖前先备份**：确需重建（库为空 + 旧 enc 解不开）时，先把旧文件改名为
 *    `master.enc.bak-<yyyyMMddHHmmss>`（同秒冲突追加 `-N`），仅保留最近 3 份。
 * 4. **明文擦除**：删除 `master.pass` 前用同长度随机字节覆写 + `fd.sync()`，再 unlink；
 *    `jmail/` 目录权限收紧为 owner-only（Android 无 chmod，用 setReadable/Writable/Executable
 *    的 owner-only 组合）。
 * 5. **release 明文残留自检**：`master.pass` 存在且 `master.enc` 不存在 → release 直接报错，
 *    绝不静默使用明文（debug 构建保留明文降级通道，仅本机开发用，有 `Log.w` 与诊断日志）。
 *
 * 决策逻辑抽在纯函数 [MasterSecretPolicy]（可在 JVM 单测里逐路径验证），本类只负责执行与加固。
 */
object MasterSecretStore {

    private const val TAG = "JmailMaster"

    const val SEALED_FILE = "master.enc"
    const val LEGACY_FILE = "master.pass"

    /** 最近保留的 `master.enc.bak-*` 份数。 */
    private const val KEEP_BACKUPS = 3

    /** 数据库足迹采样文件名（任一非空即视为「库里有数据」）。 */
    private val DATABASE_SIDECARS = listOf("jmail.db", "jmail.db-wal", "jmail.db-shm", "jmail.db-journal")

    /** 主密码来源（诊断包与日志用，不参与业务分支）。 */
    enum class Source { KEYSTORE, MIGRATED, DEBUG_PLAINTEXT, FRESH, REBUILT }

    data class MasterSecret(val value: String, val source: Source)

    /**
     * 安全存储不可恢复错误（绝不覆盖、绝不静默）：
     * UI 侧据此显示「安全存储不可用，请勿卸载应用；可尝试重启设备后重试」+ 重试按钮。
     */
    class SecurityStorageException(message: String, cause: Throwable? = null) :
        IllegalStateException(message, cause)

    /**
     * 读回或生成主密码。
     * @throws SecurityStorageException 需要人工介入的安全存储状态（见类注释 1/2/5）。
     */
    fun loadOrCreate(context: Context, dataDir: File): MasterSecret {
        dataDir.mkdirs()
        hardenDataDirPermissions(dataDir)
        val sealed = File(dataDir, SEALED_FILE)
        val legacy = File(dataDir, LEGACY_FILE)

        val secret = resolve(dataDir, sealed, legacy)
        // 释放前置守卫：返回前做一次「release 不允许只剩明文」的最终自检（不可达路径的兜底）
        if (MasterSecretPolicy.violatesReleasePlaintextGuard(
                debugBuild = BuildConfig.DEBUG,
                hasSealed = sealed.isFile,
                hasLegacy = legacy.isFile,
            )
        ) {
            DiagLog.add(TAG, "release 明文残留自检命中（master.pass 在、master.enc 不在）")
            throw SecurityStorageException(
                "检测到明文主密码残留（$LEGACY_FILE 存在且 $SEALED_FILE 缺失），release 构建拒绝启动",
            )
        }
        return secret
    }

    private fun resolve(dataDir: File, sealed: File, legacy: File): MasterSecret {
        val opened: String? = if (sealed.isFile) readSealed(sealed) else null
        val dbBytes = databaseFootprint(dataDir)
        val state = MasterSecretPolicy.State(
            hasSealed = sealed.isFile,
            sealedOpened = opened != null,
            hasLegacy = legacy.isFile,
            databaseBytes = dbBytes,
            debugBuild = BuildConfig.DEBUG,
        )
        return when (MasterSecretPolicy.decide(state)) {
            MasterSecretPolicy.Action.USE_SEALED -> {
                val value = opened ?: throw SecurityStorageException("master.enc 解封结果为空")
                DiagLog.add(TAG, "master.enc 解封成功")
                MasterSecret(value, Source.KEYSTORE)
            }

            MasterSecretPolicy.Action.FAIL_SEALED_BROKEN -> {
                Log.w(TAG, "master.enc 存在但无法解封，且库内有数据（${dbBytes}B）→ 拒绝覆盖")
                DiagLog.add(TAG, "master.enc 解封失败 + 库有数据（${dbBytes}B）→ fail-fast，未改动任何密钥文件")
                throw SecurityStorageException(
                    "$SEALED_FILE 存在但无法解封（Keystore KEK 失效或文件损坏），库里已有数据，" +
                        "拒绝生成新主密码以免永久丢失邮件",
                )
            }

            MasterSecretPolicy.Action.FAIL_DB_WITHOUT_SECRET -> {
                Log.w(TAG, "库内有数据但无任何密钥文件 → 拒绝生成新主密码")
                DiagLog.add(TAG, "库有数据（${dbBytes}B）但缺少 $SEALED_FILE → fail-fast")
                throw SecurityStorageException(
                    "库里已有数据但缺少 $SEALED_FILE（密钥文件丢失），拒绝生成新主密码",
                )
            }

            MasterSecretPolicy.Action.REBUILD_FRESH -> {
                // 库为空：允许重建；若旧 enc 解不开，先改名备份（绝不覆盖原件）
                if (MasterSecretPolicy.needsBackupBeforeRebuild(state)) {
                    val bak = backupSealedBeforeOverride(sealed)
                        ?: throw SecurityStorageException("无法备份 $SEALED_FILE，拒绝覆盖")
                    Log.i(TAG, "旧 master.enc 已备份：${bak.name}")
                }
                val fresh = UUID.randomUUID().toString()
                if (writeSealed(sealed, fresh)) {
                    Log.i(TAG, "已生成并封装新主密码（库为空，安全重建）")
                    DiagLog.add(TAG, "主密码生成（Keystore 封装，库为空）")
                    return MasterSecret(fresh, if (state.hasSealed) Source.REBUILT else Source.FRESH)
                }
                return plaintextFallbackOrFail(fresh, legacy, "库为空、Keystore 不可用")
            }

            MasterSecretPolicy.Action.MIGRATE_LEGACY -> {
                val text = runCatching { legacy.readText().trim() }.getOrNull()
                if (text.isNullOrEmpty()) {
                    // 明文文件在但内容为空：等同于没有密钥
                    if (dbBytes > 0L) {
                        throw SecurityStorageException(
                            "$LEGACY_FILE 为空且库内已有数据，拒绝生成新主密码",
                        )
                    }
                    wipeAndDelete(legacy)
                    val fresh = UUID.randomUUID().toString()
                    if (writeSealed(sealed, fresh)) {
                        DiagLog.add(TAG, "空明文文件已清理并生成新主密码")
                        return MasterSecret(fresh, Source.FRESH)
                    }
                    return plaintextFallbackOrFail(fresh, legacy, "空明文文件、Keystore 不可用")
                }
                migrate(text, sealed, legacy)
            }
        }
    }

    /** 明文 → 封装迁移（回读校验通过才擦除明文；回读失败删除刚写的坏文件并保留明文）。 */
    private fun migrate(text: String, sealed: File, legacy: File): MasterSecret {
        if (writeSealed(sealed, text)) {
            if (readSealed(sealed) == text) {
                if (wipeAndDelete(legacy)) {
                    Log.i(TAG, "明文主密码已迁移到 master.enc 并擦除 $LEGACY_FILE")
                    DiagLog.add(TAG, "$LEGACY_FILE → $SEALED_FILE 迁移完成（明文已覆写擦除）")
                } else {
                    // 明文擦除失败也要留痕（只读文件系统 / SELinux 异常）
                    Log.w(TAG, "迁移完成但 $LEGACY_FILE 擦除失败")
                    DiagLog.add(TAG, "迁移完成但明文擦除失败（文件仍存在）")
                }
                return MasterSecret(text, Source.MIGRATED)
            }
            // 封装后回读不一致：删掉这次刚写的坏 enc，避免下次启动误判「有 enc 但解不开」
            runCatching { sealed.delete() }
                .onFailure { Log.w(TAG, "删除回读失败的 master.enc 失败: ${it.message}") }
            Log.w(TAG, "$SEALED_FILE 回读校验不一致，已删除新文件并保留明文")
            DiagLog.add(TAG, "迁移回读校验失败：删除坏 enc，保留 $LEGACY_FILE")
        }
        return plaintextFallbackOrFail(text, legacy, "迁移封装失败")
    }

    /** Keystore 不可用：debug 明文降级（有日志）；release 直接抛错（UI 错误卡 + 重试）。 */
    private fun plaintextFallbackOrFail(value: String, legacy: File, note: String): MasterSecret {
        if (!BuildConfig.DEBUG) {
            DiagLog.add(TAG, "$note：Keystore 不可用且 release 禁止明文 → 报错")
            throw SecurityStorageException("Android Keystore 不可用，无法安全保存主密码（release 不允许明文落盘）")
        }
        Log.w(TAG, "$note：debug 构建降级为明文 ${legacy.name}（release 无此路径）")
        DiagLog.add(TAG, "debug 降级：主密码以明文 $LEGACY_FILE 落盘")
        runCatching { legacy.writeText(value) }
            .onFailure { Log.w(TAG, "debug 明文写入失败: ${it.message}") }
        return MasterSecret(value, Source.DEBUG_PLAINTEXT)
    }

    /**
     * 覆盖式重建前的备份：`master.enc` → `master.enc.bak-<yyyyMMddHHmmss>`（同秒冲突追加 `-N`），
     * 成功后轮转只留最近 [KEEP_BACKUPS] 份。rename 失败时退回「复制 + 删除原件」，两步都失败返回 null。
     */
    private fun backupSealedBeforeOverride(sealed: File): File? {
        if (!sealed.isFile) return null
        val stamp = SimpleDateFormat("yyyyMMddHHmmss", Locale.US).format(Date())
        val base = File(sealed.parentFile, MasterSecretPolicy.backupFileName(SEALED_FILE, stamp))
        var target = base
        var suffix = 1
        while (target.exists() && suffix < 10) {
            target = File(base.parentFile, "${base.name}-$suffix")
            suffix++
        }
        val renamed = sealed.renameTo(target)
        val copied = if (renamed) {
            true
        } else {
            runCatching { sealed.copyTo(target, overwrite = true) }.isSuccess && sealed.delete()
        }
        if (!copied) {
            Log.w(TAG, "备份 $SEALED_FILE 失败（rename/copy 均不可用），拒绝继续")
            DiagLog.add(TAG, "备份 $SEALED_FILE 失败，拒绝覆盖")
            return null
        }
        pruneBackups(sealed.parentFile)
        DiagLog.add(TAG, "旧 $SEALED_FILE 已备份为 ${target.name}（保留最近 $KEEP_BACKUPS 份）")
        return target
    }

    /** 备份轮转：按文件名（时间序）只保留最近 [KEEP_BACKUPS] 份。 */
    private fun pruneBackups(dir: File) {
        val files = dir.listFiles() ?: return
        val names = files.map { it.name }
        val toDelete = MasterSecretPolicy.pruneCandidates(SEALED_FILE, names, KEEP_BACKUPS)
        if (toDelete.isEmpty()) return
        toDelete.forEach { name ->
            files.firstOrNull { it.name == name }?.let { old ->
                val ok = old.delete()
                Log.i(TAG, "轮转删除旧备份 $name: ${if (ok) "ok" else "failed"}")
                DiagLog.add(TAG, "轮转删除旧备份 $name（${if (ok) "ok" else "failed"}）")
            }
        }
    }

    /**
     * 原子写封装文件：先写 `master.enc.tmp` + `fd.sync()`，再 rename。
     * **拒绝覆盖已存在的目标**（重建路径已把旧文件改名备份）——这是本 P0 的最后一道闸。
     */
    private fun writeSealed(target: File, plain: String): Boolean {
        if (target.exists()) {
            Log.w(TAG, "writeSealed 拒绝覆盖已存在的 ${target.name}")
            DiagLog.add(TAG, "writeSealed 拒绝覆盖已存在的 ${target.name}")
            return false
        }
        val sealedBytes = KeystoreBridge.seal(plain.toByteArray(Charsets.UTF_8)) ?: return false
        val tmp = File(target.parentFile, "${target.name}.tmp")
        val ok = runCatching {
            target.parentFile?.mkdirs()
            FileOutputStream(tmp).use { out ->
                out.write(sealedBytes)
                out.flush()
                out.fd.sync()
            }
            if (!tmp.renameTo(target)) throw IllegalStateException("rename 失败")
            true
        }.onFailure {
            Log.w(TAG, "写 ${target.name} 失败: ${it.message}")
            runCatching { tmp.delete() }
        }.getOrDefault(false)
        return ok
    }

    private fun readSealed(target: File): String? {
        val raw = runCatching { target.readBytes() }.getOrNull() ?: return null
        val plain = KeystoreBridge.open(raw) ?: return null
        return String(plain, Charsets.UTF_8).takeIf { it.isNotEmpty() }
    }

    /** 同长度随机字节覆写 + `fd.sync()`，再 unlink（降低明文残留可恢复性）。 */
    private fun wipeAndDelete(file: File): Boolean {
        if (!file.isFile) return file.delete()
        val length = file.length().toInt().coerceIn(1, 1 shl 20)
        runCatching {
            RandomAccessFile(file, "rw").use { raf ->
                val junk = ByteArray(length)
                SecureRandom().nextBytes(junk)
                raf.seek(0L)
                raf.write(junk)
                raf.fd.sync()
            }
        }.onFailure { Log.w(TAG, "明文覆写失败: ${it.message}") }
        val deleted = file.delete()
        if (!deleted) Log.w(TAG, "明文文件删除失败: ${file.absolutePath}")
        return deleted
    }

    /** 目录权限收紧到 owner-only（Android 无 chmod，用三组 setXxx(ownerOnly) 组合实现 700）。 */
    private fun hardenDataDirPermissions(dir: File) {
        runCatching {
            dir.setReadable(false, false)
            dir.setWritable(false, false)
            dir.setExecutable(false, false)
            dir.setReadable(true, true)
            dir.setWritable(true, true)
            dir.setExecutable(true, true)
        }.onFailure { Log.w(TAG, "目录权限收紧失败: ${it.message}") }
    }

    /** 库足迹：db 及其 sidecar 的最大长度（任一非空即视为「库里有数据」）。 */
    private fun databaseFootprint(dataDir: File): Long =
        DATABASE_SIDECARS.maxOfOrNull { File(dataDir, it).length() } ?: 0L
}
