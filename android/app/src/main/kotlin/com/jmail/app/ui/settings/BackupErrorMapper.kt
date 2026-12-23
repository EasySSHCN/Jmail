package com.jmail.app.ui.settings

import androidx.annotation.StringRes
import com.jmail.app.R
import java.io.IOException
import java.io.FileNotFoundException
import java.lang.SecurityException

/**
 * R-20261215-007（用例3，项目负责人 主旨口径）：备份/导出失败文案本地化 + 失败分类。
 *
 * 原实现把 `t.message` 原文塞进 `backup_failed`，裸英文（如 "Operation not permitted"）
 * 直接透传 UI。本映射器把异常**分类**后映射到四语言资源键：
 * - [Failure.SAF_PERMISSION]：存储授权路径失败（SAF 授权未生效/目录受限/EPERM 类）；
 * - [Failure.STORAGE_IO]：本地读写失败；
 * - [Failure.OTHER]：其余错误 —— 走带原文占位的通用文案（保留排障信息）。
 *
 * 分类逻辑纯 JVM 可测；`messageRes` 返回资源 id，`usesFormatting` 告知 UI 该 id 是否带
 * `%1$s` 占位（SAF/IO 文案不带参数，误传参数会 crash）。
 */
object BackupErrorMapper {

    enum class Failure { SAF_PERMISSION, STORAGE_IO, OTHER }

    fun classify(t: Throwable): Failure {
        val msg = ((t.message ?: "") + " " + t.javaClass.simpleName).lowercase()
        return when {
            t is SecurityException -> Failure.SAF_PERMISSION
            "operation not permitted" in msg ||
                "eprem" in msg ||
                "permission" in msg ||
                "unauthorized" in msg -> Failure.SAF_PERMISSION
            t is FileNotFoundException || t is IOException -> Failure.STORAGE_IO
            else -> Failure.OTHER
        }
    }

    @StringRes
    fun messageRes(f: Failure): Int = when (f) {
        Failure.SAF_PERMISSION -> R.string.backup_err_saf_permission
        Failure.STORAGE_IO -> R.string.backup_err_storage
        Failure.OTHER -> R.string.backup_err_generic
    }

    /** OTHER 文案带 `%1$s` 占位（保留原文供排障），其余不带。 */
    fun usesFormatting(f: Failure): Boolean = f == Failure.OTHER
}

/**
 * 导出入口禁用规则（R-007 附带）：无会话上下文（文件夹列表为空）时禁用导出入口，
 * 而非放行后展示无意义的「0 封」。
 */
object BackupExportRules {
    fun exportEnabled(busy: Boolean, folderCount: Int): Boolean = !busy && folderCount > 0
}
