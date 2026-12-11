package com.jmail.app.data

import com.jmail.app.data.MasterSecretPolicy.Action
import com.jmail.app.data.MasterSecretPolicy.State
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 主密码保管决策表单测（P0 回归护栏）。
 *
 * 覆盖 lead 要求的三条路径：
 * ① 正常迁移（现有行为不变）—— `master.pass` → 封装迁移；
 * ② `master.enc` 存在但解封失败 → **不覆盖 + 抛错**（库有数据时 fail-fast）；
 * ③ 全新安装 → 生成新主密码。
 * 另补：解不开但库为空 = 允许重建（且必须先备份）、库有数据但无任何密钥 = 拒绝生成、
 * release 明文残留自检、备份命名与 3 份轮转策略。
 */
class MasterSecretPolicyTest {

    // ===== ① 正常路径：master.enc 能解封 → 直接用 =====
    @Test
    fun sealedOpened_usesSealed() {
        val state = State(
            hasSealed = true,
            sealedOpened = true,
            hasLegacy = false,
            databaseBytes = 1024,
            debugBuild = false,
        )
        assertEquals(Action.USE_SEALED, MasterSecretPolicy.decide(state))
        assertFalse(MasterSecretPolicy.needsBackupBeforeRebuild(state))
    }

    // ===== ① 迁移路径：无 enc、有明文（存量大升级） =====
    @Test
    fun legacyOnly_migrates() {
        val state = State(
            hasSealed = false,
            sealedOpened = false,
            hasLegacy = true,
            databaseBytes = 4096,
            debugBuild = false,
        )
        assertEquals(Action.MIGRATE_LEGACY, MasterSecretPolicy.decide(state))
        // 迁移路径不需要备份（没有 enc 可覆盖），且不触发 release 明文守卫（迁移后会擦除明文）
        assertFalse(MasterSecretPolicy.needsBackupBeforeRebuild(state))
    }

    // ===== ② P0：enc 在但解不开 + 库有数据 → 拒绝覆盖 =====
    @Test
    fun sealedBroken_withData_failsWithoutOverwrite() {
        val state = State(
            hasSealed = true,
            sealedOpened = false,
            hasLegacy = false,
            databaseBytes = 8192,
            debugBuild = false,
        )
        assertEquals(Action.FAIL_SEALED_BROKEN, MasterSecretPolicy.decide(state))
        // debug 构建同样 fail-fast（开发机数据同样不该被覆盖）
        assertEquals(
            Action.FAIL_SEALED_BROKEN,
            MasterSecretPolicy.decide(state.copy(debugBuild = true)),
        )
    }

    // ===== ② 变体：enc 解不开但库为空（建库前就失败）→ 允许重建，但必须先备份 =====
    @Test
    fun sealedBroken_withoutData_rebuilds_withBackup() {
        val state = State(
            hasSealed = true,
            sealedOpened = false,
            hasLegacy = false,
            databaseBytes = 0,
            debugBuild = false,
        )
        assertEquals(Action.REBUILD_FRESH, MasterSecretPolicy.decide(state))
        assertTrue(MasterSecretPolicy.needsBackupBeforeRebuild(state))
    }

    // ===== ③ 全新安装：什么都没有 → 生成 =====
    @Test
    fun freshInstall_generates() {
        val state = State(
            hasSealed = false,
            sealedOpened = false,
            hasLegacy = false,
            databaseBytes = 0,
            debugBuild = false,
        )
        assertEquals(Action.REBUILD_FRESH, MasterSecretPolicy.decide(state))
        assertFalse(MasterSecretPolicy.needsBackupBeforeRebuild(state))
    }

    // ===== 库有数据但无任何密钥文件 → 拒绝生成（换钥即废库） =====
    @Test
    fun databaseWithoutSecret_fails() {
        val state = State(
            hasSealed = false,
            sealedOpened = false,
            hasLegacy = false,
            databaseBytes = 65536,
            debugBuild = false,
        )
        assertEquals(Action.FAIL_DB_WITHOUT_SECRET, MasterSecretPolicy.decide(state))
    }

    // ===== release 明文残留自检 =====
    @Test
    fun releasePlaintextGuard() {
        // release + 只有明文 + 无 enc → 违规
        assertTrue(
            MasterSecretPolicy.violatesReleasePlaintextGuard(
                debugBuild = false, hasSealed = false, hasLegacy = true,
            ),
        )
        // debug → 允许（本机开发通道）
        assertFalse(
            MasterSecretPolicy.violatesReleasePlaintextGuard(
                debugBuild = true, hasSealed = false, hasLegacy = true,
            ),
        )
        // 有 enc（即便明文本也还在，等下次清理）→ 不算违规
        assertFalse(
            MasterSecretPolicy.violatesReleasePlaintextGuard(
                debugBuild = false, hasSealed = true, hasLegacy = true,
            ),
        )
        // 两者都没有 → 走全新安装分支，不算违规
        assertFalse(
            MasterSecretPolicy.violatesReleasePlaintextGuard(
                debugBuild = false, hasSealed = false, hasLegacy = false,
            ),
        )
    }

    // ===== 备份命名与 3 份轮转 =====
    @Test
    fun backupFileName_hasSortableStamp() {
        assertEquals(
            "master.enc.bak-20261211134500",
            MasterSecretPolicy.backupFileName("master.enc", "20261211134500"),
        )
    }

    @Test
    fun prune_keepsLatestThree() {
        val names = listOf(
            "master.enc",
            "master.enc.tmp",
            "master.enc.bak-20261201090000",
            "master.enc.bak-20261202100000",
            "master.enc.bak-20261203110000",
            "master.enc.bak-20261204120000",
            "master.enc.bak-20261204120000-1",
            "jmail.db",
        )
        val toDelete = MasterSecretPolicy.pruneCandidates("master.enc", names, keep = 3)
        // 5 份备份、保留 3 → 删最旧 2 份；非备份文件一律不动
        assertEquals(
            listOf("master.enc.bak-20261201090000", "master.enc.bak-20261202100000"),
            toDelete,
        )
    }

    @Test
    fun prune_noopWhenWithinLimit() {
        val names = listOf("master.enc.bak-20261201090000", "master.enc.bak-20261202100000")
        assertTrue(MasterSecretPolicy.pruneCandidates("master.enc", names, keep = 3).isEmpty())
    }
}
