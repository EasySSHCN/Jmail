package com.jmail.app.data

/**
 * 主密码保管的**纯决策表**（无 Android 依赖 → 可在 JVM 单测里逐路径验证）。
 *
 * 背景（P0）：旧实现在 `master.enc` 存在但解封失败时，会落进「生成新随机主密码并覆盖」
 * 分支——用新密码盖掉唯一副本，随后 core unlock 失败，用户的 `jmail.db` 永久不可读。
 * 因此把「该做什么」抽成可测的纯函数，`MasterSecretStore` 只负责按判定执行 + 落盘加固。
 *
 * 判定优先级（自上而下，命中即返回）：
 * 1. 有 `master.enc` 且能解封 → 用它（正常路径）。
 * 2. 有 `master.enc` 但解不开：
 *    - 库已有数据（db/-wal/-journal 任一非空）→ **拒绝覆盖**（fail-fast，留 .bak 仅用于人工取证时也不动原件）。
 *    - 库为空/不存在（真正的新装或建库前失败）→ 允许重建，但调用方**必须先备份**旧 enc。
 * 3. 无 `master.enc`、有 `master.pass` → 迁移（封装成功并回读校验后擦除明文）。
 * 4. 两者都没有：库有数据 → 拒绝生成新密码（否则数据库换钥即废）；库空 → 生成新密码。
 */
internal object MasterSecretPolicy {

    /** 一次采样得到的磁盘事实。 */
    data class State(
        val hasSealed: Boolean,
        val sealedOpened: Boolean,
        val hasLegacy: Boolean,
        /** jmail.db / -wal / -shm / -journal 的最大长度；0 = 无库或空库。 */
        val databaseBytes: Long,
        val debugBuild: Boolean,
    )

    enum class Action {
        /** 直接用解封得到的明文。 */
        USE_SEALED,

        /** 把 master.pass 封装成 master.enc（回读校验）后擦除明文。 */
        MIGRATE_LEGACY,

        /** 生成新主密码；若存在旧的（解不开的）master.enc，调用方必须先改名备份。 */
        REBUILD_FRESH,

        /** master.enc 存在但解不开且库有数据 → 拒绝任何覆盖。 */
        FAIL_SEALED_BROKEN,

        /** 库有数据但没有任何密钥文件 → 拒绝生成新密码。 */
        FAIL_DB_WITHOUT_SECRET,
    }

    fun decide(state: State): Action {
        if (state.hasSealed) {
            if (state.sealedOpened) return Action.USE_SEALED
            return if (state.databaseBytes > 0L) Action.FAIL_SEALED_BROKEN else Action.REBUILD_FRESH
        }
        if (state.hasLegacy) return Action.MIGRATE_LEGACY
        return if (state.databaseBytes > 0L) Action.FAIL_DB_WITHOUT_SECRET else Action.REBUILD_FRESH
    }

    /** 重建前是否需要备份已有（解不开的）master.enc。 */
    fun needsBackupBeforeRebuild(state: State): Boolean =
        state.hasSealed && !state.sealedOpened

    /**
     * release 明文残留自检：`master.pass` 在而 `master.enc` 不在，且非 debug 构建 → 违规。
     * （debug 明文降级是本机开发通道，release 不允许静默用明文启动。）
     */
    fun violatesReleasePlaintextGuard(
        debugBuild: Boolean,
        hasSealed: Boolean,
        hasLegacy: Boolean,
    ): Boolean = !debugBuild && hasLegacy && !hasSealed

    /** 备份文件名：`<sealed>.bak-<yyyyMMddHHmmss>`（时间戳保证可排序、可人工定位）。 */
    fun backupFileName(sealedName: String, stamp: String): String = "$sealedName.bak-$stamp"

    /**
     * 备份轮转：只保留最近 [keep] 份，返回**应删除**的文件名（最旧优先）。
     * 文件名按字典序即时间序（yyyyMMddHHmmss 定长），同秒冲突的 `-N` 后缀也排在后面。
     */
    fun pruneCandidates(
        sealedName: String,
        existingNames: Collection<String>,
        keep: Int,
    ): List<String> {
        if (keep < 0) return emptyList()
        val prefix = "$sealedName.bak-"
        val backups = existingNames.filter { it.startsWith(prefix) }.sorted()
        val excess = backups.size - keep
        return if (excess <= 0) emptyList() else backups.take(excess)
    }
}
