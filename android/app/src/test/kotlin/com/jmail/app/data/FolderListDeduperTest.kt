package com.jmail.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.jmail_api.FolderRecord
import uniffi.jmail_model.SpecialUse

/**
 * R-20261215-005（用例1）回归：侧栏文件夹同 special_use 双行去重（唯一性断言）。
 * 桩用真实类型（uniffi.jmail_api.FolderRecord，项目负责人/项目协调 2026-12-13 21:20 验证替身纪律）。
 */
class FolderListDeduperTest {

    private fun folder(
        id: Long,
        accountId: Long = 1L,
        remoteName: String,
        displayName: String,
        specialUse: SpecialUse? = null,
        isSynced: Boolean = false,
        isProtected: Boolean = false,
    ) = FolderRecord(
        id = id, accountId = accountId, remoteName = remoteName, displayName = displayName,
        specialUse = specialUse, uidvalidity = if (isSynced) 1234567890L else 0L, lastUid = 0L,
        isSynced = isSynced, parentId = null, isProtected = isProtected,
        // 2026-12-20：FolderRecord 新增 LIST 分隔符/可选性/Noinferiors 三字段（绑定已更新），补默认值恢复测试编译
        delimiter = null, isSelectable = true, isNoInferiors = false,
    )

    @Test
    fun sentJunkTrashDuplicates_collapseToOne() {
        // 复现 R-20261215-005 真机形态：protected 默认夹（本地建档）+ 服务器自报夹（LIST upsert）
        val input = listOf(
            folder(1, remoteName = "INBOX", displayName = "收件箱", specialUse = SpecialUse.INBOX, isSynced = true, isProtected = true),
            folder(2, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true),
            folder(3, remoteName = "Sent", displayName = "已发送", specialUse = SpecialUse.SENT, isSynced = true),
            folder(4, remoteName = "Junk", displayName = "垃圾邮件", specialUse = SpecialUse.JUNK, isProtected = true),
            folder(5, remoteName = "Junk E-mail", displayName = "垃圾邮件", specialUse = SpecialUse.JUNK, isSynced = true),
            folder(6, remoteName = "Deleted Messages", displayName = "已删除", specialUse = SpecialUse.TRASH, isProtected = true),
            folder(7, remoteName = "Trash", displayName = "已删除", specialUse = SpecialUse.TRASH, isSynced = true),
            folder(8, remoteName = "MyFolder", displayName = "我的文件夹"),
        )
        val out = FolderListDeduper.dedupe(input)
        // 唯一性断言：每组 special_use 恰好一行
        assertEquals(1, out.count { it.specialUse == SpecialUse.SENT })
        assertEquals(1, out.count { it.specialUse == SpecialUse.JUNK })
        assertEquals(1, out.count { it.specialUse == SpecialUse.TRASH })
        // 总数：8 → 5（INBOX + sent/junk/trash 各一 + 普通夹）
        assertEquals(5, out.size)
    }

    @Test
    fun keepPrefersSyncedRow_messagesStayVisible() {
        // 保留序 isSynced 优先：已同步行（远端消息所在）保留，protected 空壳行隐藏
        val local = folder(2, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true)
        val remote = folder(3, remoteName = "Sent", displayName = "已发送", specialUse = SpecialUse.SENT, isSynced = true)
        val out = FolderListDeduper.dedupe(listOf(local, remote))
        assertEquals(1, out.size)
        assertEquals(3L, out[0].id)
        assertTrue(out[0].isSynced)
    }

    @Test
    fun bothUnsynced_keepProtectedDefault() {
        val local = folder(2, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true)
        val remote = folder(9, remoteName = "Sent", displayName = "已发送", specialUse = SpecialUse.SENT)
        val out = FolderListDeduper.dedupe(listOf(local, remote))
        assertEquals(1, out.size)
        assertEquals(2L, out[0].id)
        assertTrue(out[0].isProtected)
    }

    @Test
    fun plainFoldersWithoutSpecialUse_neverDeduped() {
        val a = folder(10, remoteName = "Work", displayName = "Work")
        val b = folder(11, remoteName = "Work2", displayName = "Work2")
        assertEquals(listOf(a, b), FolderListDeduper.dedupe(listOf(a, b)))
    }

    @Test
    fun differentAccounts_sameSpecialUse_bothKept() {
        val acc1 = folder(1, accountId = 1, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true)
        val acc2 = folder(2, accountId = 2, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true)
        assertEquals(listOf(acc1, acc2), FolderListDeduper.dedupe(listOf(acc1, acc2)))
    }

    @Test
    fun duplicateWithinSameList_positionOfFirstKeptRowStable() {
        val local = folder(2, remoteName = "Sent Messages", displayName = "已发送", specialUse = SpecialUse.SENT, isProtected = true)
        val inbox = folder(1, remoteName = "INBOX", displayName = "收件箱", specialUse = SpecialUse.INBOX, isSynced = true, isProtected = true)
        val remote = folder(3, remoteName = "Sent", displayName = "已发送", specialUse = SpecialUse.SENT, isSynced = true)
        val out = FolderListDeduper.dedupe(listOf(inbox, local, remote))
        // 输出顺序保持 INBOX 在前；「已发送」原位置被替换为保留行
        assertEquals(listOf(1L, 3L), out.map { it.id })
    }
}
