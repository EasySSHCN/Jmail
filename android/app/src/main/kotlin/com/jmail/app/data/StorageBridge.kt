package com.jmail.app.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.Log
import java.io.File

/**
 * SAF ↔ 私有目录搬运桥（备份/恢复/导出的落地层）。
 *
 * 为什么需要它：core 的备份/导出 API（`backup(dir)` / `restore(zipPath)` / `exportMbox(folderId, path)`
 * / `exportEml(ids, dir)`）只吃**真实文件系统路径**，而 Android 用户可选的位置只能是 SAF
 * `content://`（`ACTION_OPEN_DOCUMENT_TREE` / `ACTION_OPEN_DOCUMENT`）。因此统一走
 * 「core 写私有临时文件 → 本桥字节流搬运到用户选的 SAF 位置」；恢复方向相反。
 *
 * 所有失败都返回 null/false 并 `Log.w`，由调用方给出可见错误（禁止静默）。
 */
object StorageBridge {

    private const val TAG = "JmailStorage"

    /** 从 SAF Uri 取显示名（取不到回退 fallback）。 */
    fun displayName(context: Context, uri: Uri, fallback: String = "jmail-file"): String =
        runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { c ->
                    if (c.moveToFirst()) {
                        val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        if (idx >= 0) c.getString(idx) else null
                    } else {
                        null
                    }
                }
        }.getOrNull()?.takeIf { it.isNotBlank() } ?: fallback

    /**
     * 把私有文件复制到用户选定的**目录树**（`ACTION_OPEN_DOCUMENT_TREE` 结果）。
     * @return 新建文档的 Uri；失败 null。
     */
    fun copyToTree(
        context: Context,
        treeUri: Uri,
        fileName: String,
        mimeType: String,
        source: File,
    ): Uri? = runCatching {
        val parent = DocumentsContract.buildDocumentUriUsingTree(
            treeUri,
            DocumentsContract.getTreeDocumentId(treeUri),
        )
        val created = DocumentsContract.createDocument(
            context.contentResolver,
            parent,
            mimeType,
            fileName,
        ) ?: throw IllegalStateException("createDocument 返回 null")
        context.contentResolver.openOutputStream(created)?.use { out ->
            source.inputStream().use { input -> input.copyTo(out) }
        } ?: throw IllegalStateException("openOutputStream 返回 null")
        created
    }.onFailure { Log.w(TAG, "复制到目录失败: ${it.javaClass.simpleName}: ${it.message}") }.getOrNull()

    /**
     * SAF 写入失败时的兜底落地点：写入公共「下载/Jmail/」目录（MediaStore Downloads，
     * API 29+；本工程 minSdk 29 ✓）。R-20261215-007：用户所选 SAF 目录可能因机型/授权
     * 拒绝写入（EPERM），此时功能仍应可用——落到用户可见的下载目录并如实报告位置。
     * @return 新建文档的 Uri；失败 null。
     */
    fun copyToDownloads(
        context: Context,
        fileName: String,
        mimeType: String,
        source: File,
    ): Uri? = runCatching {
        val values = android.content.ContentValues().apply {
            put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, fileName)
            put(android.provider.MediaStore.MediaColumns.MIME_TYPE, mimeType)
            put(
                android.provider.MediaStore.MediaColumns.RELATIVE_PATH,
                android.os.Environment.DIRECTORY_DOWNLOADS + "/Jmail",
            )
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: return@runCatching null
        resolver.openOutputStream(uri)?.use { out ->
            source.inputStream().use { input -> input.copyTo(out) }
        } ?: return@runCatching null
        uri
    }.onFailure { Log.w(TAG, "复制到下载目录失败: ${it.javaClass.simpleName}: ${it.message}") }.getOrNull()

    /** 把 SAF 选中的文档复制成本地文件（恢复/导入方向）。 */
    fun copyFromUri(context: Context, uri: Uri, dest: File): Boolean = runCatching {
        dest.parentFile?.mkdirs()
        context.contentResolver.openInputStream(uri)?.use { input ->
            dest.outputStream().use { out -> input.copyTo(out) }
        } ?: throw IllegalStateException("openInputStream 返回 null")
        true
    }.onFailure { Log.w(TAG, "从文档复制失败: ${it.javaClass.simpleName}: ${it.message}") }.isSuccess

    /** 备份/导出的私有暂存目录（用完由调用方清理）。 */
    fun stagingDir(context: Context, name: String): File =
        File(context.cacheDir, name).apply { mkdirs() }

    /** 清理暂存目录（失败仅日志，不影响结果）。 */
    fun cleanUp(dir: File) {
        runCatching { dir.deleteRecursively() }
            .onFailure { Log.w(TAG, "清理暂存目录失败: ${it.message}") }
    }
}
