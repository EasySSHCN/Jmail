package com.jmail.app.ui.settings

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * R-20261215-007 附带：无会话上下文（文件夹列表空）时导出入口禁用规则。
 */
class BackupExportRulesTest {

    @Test
    fun noFolders_disablesExport() {
        assertFalse(BackupExportRules.exportEnabled(busy = false, folderCount = 0))
    }

    @Test
    fun foldersPresent_enablesExport() {
        assertTrue(BackupExportRules.exportEnabled(busy = false, folderCount = 1))
    }

    @Test
    fun busy_disablesExport_evenWithFolders() {
        assertFalse(BackupExportRules.exportEnabled(busy = true, folderCount = 3))
    }
}
