package com.jmail.app.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.FileNotFoundException
import java.io.IOException
import java.lang.RuntimeException
import java.lang.SecurityException

/**
 * R-20261215-007（用例3）回归：备份/导出失败分类与本地化键映射。
 * 桩用真实异常类型（SecurityException/IOException/FileNotFoundException），断言裸英文
 * "Operation not permitted" 归入 SAF_PERMISSION（本地化键），不再透传 UI。
 */
class BackupErrorMapperTest {

    @Test
    fun rawEpermMessage_mapsToSafPermission() {
        val t = IOException("Operation not permitted")
        assertEquals(BackupErrorMapper.Failure.SAF_PERMISSION, BackupErrorMapper.classify(t))
    }

    @Test
    fun securityException_mapsToSafPermission() {
        val t = SecurityException("Permission Denial: writing to content://...")
        assertEquals(BackupErrorMapper.Failure.SAF_PERMISSION, BackupErrorMapper.classify(t))
    }

    @Test
    fun fileNotFound_mapsToStorageIo() {
        val t = FileNotFoundException("No such file or directory")
        assertEquals(BackupErrorMapper.Failure.STORAGE_IO, BackupErrorMapper.classify(t))
    }

    @Test
    fun plainIoException_mapsToStorageIo() {
        val t = IOException("disk full")
        assertEquals(BackupErrorMapper.Failure.STORAGE_IO, BackupErrorMapper.classify(t))
    }

    @Test
    fun unknownThrowable_mapsToOther_withFormattingKey() {
        val t = RuntimeException("core join failed")
        assertEquals(BackupErrorMapper.Failure.OTHER, BackupErrorMapper.classify(t))
        assertTrue(BackupErrorMapper.usesFormatting(BackupErrorMapper.Failure.OTHER))
    }

    @Test
    fun safAndIoKeys_doNotTakeFormattingArg() {
        // SAF/IO 文案无 %1$s 占位：误传参数会 crash，映射器必须如实声明
        assertFalse(BackupErrorMapper.usesFormatting(BackupErrorMapper.Failure.SAF_PERMISSION))
        assertFalse(BackupErrorMapper.usesFormatting(BackupErrorMapper.Failure.STORAGE_IO))
    }
}
