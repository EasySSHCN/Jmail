package com.jmail.app.ui.nav

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 0.8.25 阅读区残留修复（Android expanded 三栏）静态源码断言（纯 JVM，无设备/无 Robolectric）。
 * 覆盖：expandedReadId 在文件夹/账户切换、刷新、批量归档/删除/垃圾/移动、列表清空后清空；
 * ExpandedReadPane 不在列表兜底；单封删除/归档的 onEmpty 既有路径保留。
 * 说明：仅源码顺序/结构断言，不替代真机 UI 验证（本子代理未操作真机/通道）。
 */
class ReadingClearSourceTest {

    private fun appDir(): File {
        val cwd = File(System.getProperty("user.dir") ?: ".")
        val candidates = listOf(cwd, File(cwd, "app"), File(cwd, "android/app"))
        return candidates.firstOrNull { File(it, "src/main/res/values/strings.xml").exists() }
            ?: error("app module dir not found from $cwd")
    }

    private fun read(rel: String): String =
        File(appDir(), rel).readText(Charsets.UTF_8)

    private fun slice(src: String, startMarker: String, endMarker: String): String {
        val s = src.indexOf(startMarker)
        assertTrue("missing marker: $startMarker", s >= 0)
        val e = src.indexOf(endMarker, s + startMarker.length)
        assertTrue("missing end marker: $endMarker after $startMarker", e > s)
        return src.substring(s, e + endMarker.length)
    }

    private fun assertOrder(text: String, first: String, second: String, label: String) {
        val a = text.indexOf(first)
        val b = text.indexOf(second)
        assertTrue("$label: missing '$first'", a >= 0)
        assertTrue("$label: missing '$second'", b >= 0)
        assertTrue("$label: expected '$first' before '$second'", a < b)
    }

    @Test
    fun expandedReadIdHasUnifiedClearEntryAndListFallback() {
        val app = read("src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt")
        assertTrue(app.contains("fun clearReading() {"))
        assertTrue(app.contains("clearReading();") || app.contains("clearReading()"))
        // 列表加载完成（非 loading）后校验阅读 id 仍在当前列表，否则清空
        val listGuard = slice(
            app,
            "LaunchedEffect(state.threads, state.loadingThreads)",
            "expandedReadId = -1L",
        )
        assertOrder(
            listGuard,
            "state.threads.none { it.threadId == expandedReadId }",
            "expandedReadId = -1L",
            "list-empty/absent fallback clears expandedReadId",
        )
        // ExpandedReadPane 渲染兜底：不在列表且非 loading → 占位（不显示旧详情）
        assertTrue(
            app.contains("if (!state.loadingThreads && state.threads.none { it.threadId == threadId })"),
        )
        assertOrder(
            app,
            "state.threads.none { it.threadId == threadId }",
            "val (prevId, nextId) = threadNeighbors(state.threads, threadId)",
            "ExpandedReadPane fallback precedes detail render",
        )
        // 既有 onEmpty（单封删除/归档）路径保留
        assertTrue(app.contains("onEmpty = { expandedReadId = -1L }"))
    }

    @Test
    fun folderAndAccountSwitchClearReading() {
        val app = read("src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt")
        // 抽屉 + 常驻树两处 onSelectFolder
        val occurrences = Regex("onSelectFolder = \\{ folderId ->").findAll(app).map { it.range.first }.toList()
        assertTrue("expected 2 onSelectFolder handlers, got ${occurrences.size}", occurrences.size >= 2)
        for (i in occurrences.indices) {
            val start = occurrences[i]
            val end = app.indexOf("},", start).takeIf { it > start } ?: app.length
            val block = app.substring(start, minOf(end + 2, app.length))
            assertOrder(block, "clearReading()", "repo.selectFolder(folderId)", "onSelectFolder[$i]")
        }
        // 命令面板切账户
        val paletteSwitch = slice(app, "palette_switch_account", "goTab(JmailRoutes.MAIL)")
        assertOrder(paletteSwitch, "clearReading()", "repo.selectFolder(inbox?.id)", "palette account switch")
    }

    @Test
    fun refreshAndSyncEntryPointsClearReading() {
        val app = read("src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt")
        // F5
        val f5 = slice(app, "Key.F5 ->", "repo.syncNow()")
        assertOrder(f5, "clearReading()", "repo.syncNow()", "F5 sync")
        // 命令面板同步
        val paletteSync = slice(app, "palette_sync", "repo.syncNow()")
        assertOrder(paletteSync, "clearReading()", "repo.syncNow()", "palette sync")
        // 后台 IDLE 信号 → 前台 refreshAll
        val signals = slice(app, "SyncSignals.onRemoteChange.collect", "repo.refreshAll()")
        assertOrder(signals, "clearReading()", "repo.refreshAll()", "remote change refresh")
        // expanded MailboxScreen 获得清理回调（下拉刷新/菜单同步/芯片重试/空态重试）
        assertTrue(app.contains("onUserRefresh = { clearReading() }"))
    }

    @Test
    fun batchArchiveDeleteJunkMoveClearReading() {
        val app = read("src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt")
        val archive = slice(app, "fun batchArchive()", "exitMultiSelect()")
        assertOrder(archive, "clearReading()", "repo.moveThreads(ids, SpecialUse.ARCHIVE", "batchArchive")
        val delete = slice(app, "fun batchDelete()", "exitMultiSelect()")
        assertOrder(delete, "clearReading()", "repo.moveThreads(ids, SpecialUse.TRASH", "batchDelete")
        val junk = slice(app, "fun batchJunk()", "exitMultiSelect()")
        assertOrder(junk, "clearReading()", "repo.moveThreads(ids, SpecialUse.JUNK", "batchJunk")
        val move = slice(app, "fun batchMoveTo(folderId: Long)", "exitMultiSelect()")
        assertOrder(move, "clearReading()", "repo.moveThreadsToFolder(ids, folderId", "batchMoveTo")
    }

    @Test
    fun mailboxScreenRefreshPlumbingClearsBeforeSync() {
        val mailbox = read("src/main/kotlin/com/jmail/app/ui/mail/MailboxScreen.kt")
        assertTrue(mailbox.contains("onUserRefresh: () -> Unit = {}"))
        // 下拉刷新
        val pull = slice(mailbox, "PullToRefreshBox(", "ThreadList(")
        assertOrder(pull, "onUserRefresh()", "repo.syncNow()", "pull-to-refresh")
        // 顶栏菜单「立即同步」
        assertTrue(mailbox.contains("onSyncNow = onUserRefresh"))
        val topBar = slice(mailbox, "private fun MailboxTopBar(", "repo.syncNow()")
        assertOrder(topBar, "onSyncNow()", "repo.syncNow()", "top bar sync")
        // 同步芯片失败重试
        assertTrue(mailbox.contains("SyncChipRow(repo = repo, onRetry = onUserRefresh)"))
        val chip = slice(mailbox, "is MailRepository.SyncUiState.Failed ->", "repo.syncNow()")
        assertOrder(chip, "onRetry()", "repo.syncNow()", "sync chip retry")
        // 无网络空态重试
        assertTrue(mailbox.contains("onRetrySync = onUserRefresh"))
        val noNet = slice(mailbox, "JmailEmptyKind.NO_NETWORK", "JmailEmptyKind.FOLDER")
        assertOrder(noNet, "onRetrySync()", "repo.syncNow()", "no-network retry")
    }
}
