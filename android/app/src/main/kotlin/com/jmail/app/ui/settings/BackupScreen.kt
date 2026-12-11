package com.jmail.app.ui.settings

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
            val saved = StorageBridge.copyToTree(context, treeUri, name, "application/zip", source)
            StorageBridge.cleanUp(staging)
            if (saved == null) {
                error = context.getString(R.string.backup_failed, "SAF 复制失败")
            } else {
                status = context.getString(R.string.backup_done, name)
            }
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = context.getString(R.string.backup_failed, t.message ?: t.javaClass.simpleName)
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
            val saved = StorageBridge.copyToTree(context, treeUri, name, "application/mbox", File(path))
            StorageBridge.cleanUp(staging)
            status = if (saved == null) {
                context.getString(R.string.backup_failed, "SAF 复制失败")
            } else {
                context.getString(R.string.backup_export_done, name, bytes.toString())
            }
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = context.getString(R.string.backup_failed, t.message ?: t.javaClass.simpleName)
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
            files.forEach { path ->
                val f = File(path)
                if (!f.isFile) return@forEach
                val saved = StorageBridge.copyToTree(context, treeUri, f.name, "message/rfc822", f)
                if (saved != null) copied++
            }
            StorageBridge.cleanUp(staging)
            status = context.getString(R.string.backup_export_eml_done, copied, files.size)
        } catch (t: Throwable) {
            StorageBridge.cleanUp(staging)
            error = context.getString(R.string.backup_failed, t.message ?: t.javaClass.simpleName)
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
            error = context.getString(R.string.backup_failed, "读取所选备份文件失败")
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
            enabled = !busy,
            onClick = {
                pendingOp = BackupOp.EXPORT_MBOX
                folderPickerOpen = true
            },
        )
        JmailSettingRow(
            icon = Icons.Filled.AttachFile,
            label = stringResource(R.string.backup_export_eml),
            enabled = !busy,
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
