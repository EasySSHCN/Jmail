package com.jmail.app.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Backup
import androidx.compose.material.icons.filled.MailOutline
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.data.StorageBridge
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.FolderRecord
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** 备份页待执行的 SAF 动作（先选目录/文件，回调里按此分派）。 */
private enum class BackupOp { BACKUP, EXPORT_MBOX, EXPORT_EML }

/**
 * 数据与备份页（05 §4 备份互导 D-23；本波接真实 core API）。
 *
 * core 的 `backup(dir)` / `restore(zipPath)` / `exportMbox(folderId, path)` / `exportEml(ids, dir)`
 * 只接受**文件系统路径**，用户可选位置只能是 SAF，故统一：core 写私有暂存 → [StorageBridge]
 * 搬运到用户选的目录树（恢复方向相反）。所有失败给可见红字 + snackbar 原文。
 */
@Composable
fun BackupScreen(repo: MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val state by repo.state.collectAsState()
    val scheme = MaterialTheme.colorScheme

    var busy by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var pendingOp by remember { mutableStateOf<BackupOp?>(null) }
    var exportFolder by remember { mutableStateOf<FolderRecord?>(null) }
    var folderPickerOpen by remember { mutableStateOf(false) }
    var restorePending by remember { mutableStateOf<File?>(null) }

    fun stamp(): String =
        SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())

    /**
     * R-20261215-007 统一失败文案：异常先经 [BackupErrorMapper] 分类映射到本地化键，
     * 裸英文（如 "Operation not permitted"）只在 OTHER 通用文案里保留原文供排障。
     */
    fun renderError(t: Throwable): String {
        val f = BackupErrorMapper.classify(t)
        return if (BackupErrorMapper.usesFormatting(f)) {
            context.getString(R.string.backup_err_generic, t.message ?: t.javaClass.simpleName)
        } else {
            context.getString(BackupErrorMapper.messageRes(f))
        }
    }

    /**
     * R-20261215-007 根因修复之一：SAF 目录授权只对回调窗口隐式生效，未做持久化——
     * 异步协程搬运时授权可能已失效/被机型限制，contentResolver 写入即报
     * "Operation not permitted"。选择成功后立即持久化读写授权。
     */
    fun persistTreePermission(uri: Uri) {
        runCatching {
            context.contentResolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            )
        }
    }

    /**
     * R-20261215-007 功能可用兜底：用户所选 SAF 目录写入被拒（EPERM/受限目录）时，
     * 落到公共「下载/Jmail/」目录（MediaStore），导出不再整体失败。
     * @return 成功落地的 Uri（SAF 或下载目录）；两者都失败 null。
     */
    fun copyWithFallback(treeUri: Uri, fileName: String, mimeType: String, source: File): Uri? =
        StorageBridge.copyToTree(context, treeUri, fileName, mimeType, source)
            ?: StorageBridge.copyToDownloads(context, fileName, mimeType, source)

    suspend fun doBackup(treeUri: Uri) {
        busy = true
        error = null
        status = null
        val staging = StorageBridge.stagingDir(context, "backup")
        try {
            val zipPath = repo.backupTo(staging.absolutePath)
            DiagLog.add("Backup", "core 备份产物: $zipPath")
            val source = File(zipPath)
            val name = "jmail-backup-${stamp()}.zip"
            val saved = copyWithFallback(treeUri, name, "application/zip", source)
            StorageBridge.cleanUp(staging)
            if (saved == null) {
                error = context.getString(R.string.backup_err_saf_permission)
            } else {
                status = context.getString(R.string.backup_done, name)
            }
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = renderError(t)
            repo.notifyFailure(t)
        } finally {
            busy = false
        }
    }

    suspend fun doRestore(zip: File) {
        busy = true
        error = null
        status = null
        try {
            val report = repo.restoreFrom(zip.absolutePath)
            status = if (report.rolledBack) {
                context.getString(R.string.backup_restore_rolled_back)
            } else {
                context.getString(
                    R.string.backup_restored,
                    "${report.messages}",
                    "${report.blobsRestored}",
                    report.manifest.coreVersion,
                )
            }
            DiagLog.add("Backup", "恢复完成 messages=${report.messages} blobs=${report.blobsRestored} rolledBack=${report.rolledBack}")
            runCatching { repo.refreshAll() }
        } catch (t: Throwable) {
            error = context.getString(R.string.backup_failed, t.message ?: t.javaClass.simpleName)
            repo.notifyFailure(t)
        } finally {
            runCatching { zip.delete() }
            busy = false
        }
    }

    suspend fun doExportMbox(treeUri: Uri, folder: FolderRecord) {
        busy = true
        error = null
        status = null
        val staging = StorageBridge.stagingDir(context, "mbox")
        try {
            val path = File(staging, "folder-${folder.id}.mbox").absolutePath
            val bytes = repo.exportMbox(folder.id, path)
            val name = "jmail-${folder.displayName}-${stamp()}.mbox"
            val saved = copyWithFallback(treeUri, name, "application/mbox", File(path))
            StorageBridge.cleanUp(staging)
            status = if (saved == null) {
                context.getString(R.string.backup_err_saf_permission)
            } else {
                context.getString(R.string.backup_export_done, name, bytes.toString())
            }
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = renderError(t)
            repo.notifyFailure(t)
        } finally {
            busy = false
        }
    }

    suspend fun doExportEml(treeUri: Uri, folder: FolderRecord) {
        busy = true
        error = null
        status = null
        val staging = StorageBridge.stagingDir(context, "eml")
        try {
            val messages = repo.messagesInFolder(folder.id, 200)
            if (messages.isEmpty()) {
                error = context.getString(R.string.backup_export_empty)
                return
            }
            val files = repo.exportEml(messages.map { it.id }, staging.absolutePath)
            var copied = 0
            var safDenied = false
            files.forEach { path ->
                val f = File(path)
                if (!f.isFile) return@forEach
                // R-20261215-007：SAF 目录被拒时逐封兜底到下载目录；全部失败才判导出失败
                val saved = StorageBridge.copyToTree(context, treeUri, f.name, "message/rfc822", f)
                    ?: StorageBridge.copyToDownloads(context, f.name, "message/rfc822", f)
                if (saved != null) copied++ else safDenied = true
            }
            StorageBridge.cleanUp(staging)
            if (copied == 0) {
                error = context.getString(R.string.backup_err_saf_permission)
            } else {
                if (safDenied) {
                    error = context.getString(R.string.backup_err_partial_downloads)
                }
                status = context.getString(R.string.backup_export_eml_done, copied, files.size)
            }
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = renderError(t)
            repo.notifyFailure(t)
        } finally {
            busy = false
        }
    }

    val pickTree = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree(),
    ) { uri ->
        val op = pendingOp
        pendingOp = null
        val folder = exportFolder
        exportFolder = null
        if (uri == null || op == null) return@rememberLauncherForActivityResult
        persistTreePermission(uri)
        when (op) {
            BackupOp.BACKUP -> scope.launch { doBackup(uri) }
            BackupOp.EXPORT_MBOX -> if (folder != null) scope.launch { doExportMbox(uri, folder) }
            BackupOp.EXPORT_EML -> if (folder != null) scope.launch { doExportEml(uri, folder) }
        }
    }

    val pickZip = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val name = StorageBridge.displayName(context, uri, "jmail-backup.zip")
        val dest = File(StorageBridge.stagingDir(context, "restore"), "restore-${stamp()}.zip")
        if (!StorageBridge.copyFromUri(context, uri, dest)) {
            error = context.getString(R.string.backup_err_restore_read)
            return@rememberLauncherForActivityResult
        }
        DiagLog.add("Backup", "已导入备份文件 $name（${dest.length()} B），等待确认恢复")
        restorePending = dest
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.backup_title), onBack = onBack)
        if (busy) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = JmailTokens.gutterEdge),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CircularProgressIndicator(modifier = Modifier.height(16.dp), strokeWidth = 2.dp)
                Text(
                    text = stringResource(R.string.diag_building),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = JmailTokens.spacingSm),
                )
            }
        }

        JmailGroupHeader(stringResource(R.string.backup_group))
        JmailSettingRow(
            icon = Icons.Filled.Backup,
            label = stringResource(R.string.backup_now),
            enabled = !busy,
            onClick = {
                pendingOp = BackupOp.BACKUP
                pickTree.launch(null)
            },
        )
        JmailSettingRow(
            icon = Icons.Filled.Restore,
            label = stringResource(R.string.backup_restore),
            enabled = !busy,
            onClick = { pickZip.launch(arrayOf("application/zip", "application/octet-stream", "*/*")) },
        )
        JmailSettingDivider()

        JmailGroupHeader(stringResource(R.string.backup_group_export))
        JmailSettingRow(
            icon = Icons.Filled.MailOutline,
            label = stringResource(R.string.backup_export_mbox),
            summary = exportFolder?.displayName,
            // R-007 附带：无会话上下文（无文件夹）时禁用导出入口，避免无效点击与无意义 0
            enabled = BackupExportRules.exportEnabled(busy, state.folders.size),
            onClick = {
                pendingOp = BackupOp.EXPORT_MBOX
                folderPickerOpen = true
            },
        )
        JmailSettingRow(
            icon = Icons.Filled.AttachFile,
            label = stringResource(R.string.backup_export_eml),
            enabled = BackupExportRules.exportEnabled(busy, state.folders.size),
            onClick = {
                pendingOp = BackupOp.EXPORT_EML
                folderPickerOpen = true
            },
        )

        status?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = scheme.primary,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            )
        }
        error?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = scheme.error,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            )
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }

    // 文件夹选择（导出目标）
    if (folderPickerOpen) {
        AlertDialog(
            onDismissRequest = { folderPickerOpen = false; pendingOp = null },
            title = { Text(stringResource(R.string.backup_pick_folder)) },
            text = {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    val folders = state.folders
                    if (folders.isEmpty()) {
                        Text(
                            text = stringResource(R.string.backup_no_folder),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                        )
                    }
                    folders.forEach { folder ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(JmailTokens.settingRowHeight)
                                .clickable {
                                    exportFolder = folder
                                    folderPickerOpen = false
                                    pickTree.launch(null)
                                },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = folder.displayName,
                                style = MaterialTheme.typography.bodyMedium,
                                color = scheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            },
            confirmButton = {},
            dismissButton = {
                TextButton(onClick = { folderPickerOpen = false; pendingOp = null }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }

    // 恢复二次确认（D-23：覆盖式恢复，必须显式确认）
    restorePending?.let { zip ->
        AlertDialog(
            onDismissRequest = { restorePending = null },
            title = { Text(stringResource(R.string.backup_restore_confirm_title)) },
            text = { Text(stringResource(R.string.backup_restore_confirm_body)) },
            confirmButton = {
                TextButton(onClick = {
                    val target = zip
                    restorePending = null
                    scope.launch { doRestore(target) }
                }) {
                    Text(stringResource(R.string.dialog_confirm))
                }
            },
            dismissButton = {
                TextButton(onClick = { restorePending = null }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }
}
