package com.jmail.app.ui.read

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.core.content.FileProvider
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.AttachmentRecord
import uniffi.jmail_api.MessageRecord
import java.io.File

/**
 * 阅读页附件条（05 §4 附件语义 / docs/10 §5.3 邮件卡附件区）。
 *
 * 数据源 = `MessageRecord.attachments`（core 已下发 id/filename/mimeType/size/isInline）；
 * 取字节 = core `getAttachmentBytes`（blob 已落盘直读；未落盘联网 FETCH BODY[part]，**只读不落盘**）。
 * 两个动作：
 * - **打开**：字节写 `cacheDir/attachments/<id>_<filename>` → FileProvider content:// → `ACTION_VIEW`
 *   交给系统应用打开（05 §4：不内置查看器，免解析器攻击面）。
 * - **保存**：`ACTION_CREATE_DOCUMENT` 让用户选位置后写字节（离线/无匹配 App 时的兜底）。
 * 失败一律**可见**（行下半行红字 + 事件总线 snackbar），不静默。
 */
@Composable
fun MessageAttachmentBar(
    repo: MailRepository,
    message: MessageRecord,
    modifier: Modifier = Modifier,
) {
    val attachments = message.attachments
    if (attachments.isEmpty()) return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    var busyId by remember { mutableStateOf(-1L) }
    var errorText by remember { mutableStateOf<String?>(null) }
    // 保存动作：字节先读到内存再交给 CREATE_DOCUMENT（用户选完位置才写，避免双读）
    var pendingSave by remember { mutableStateOf<Pair<AttachmentRecord, ByteArray>?>(null) }

    fun readBytes(att: AttachmentRecord, onReady: (ByteArray) -> Unit) {
        busyId = att.id
        errorText = null
        scope.launch {
            val bytes = runCatching { repo.attachmentBytes(message.id, att.id) }
                .onFailure { t ->
                    val detail = t.message ?: t.javaClass.simpleName
                    errorText = context.getString(R.string.read_attachment_failed, detail)
                    DiagLog.add("Attachment", "读取附件失败 id=${att.id}: ${t.javaClass.simpleName}: $detail")
                    repo.notifyFailure(t)
                }
                .getOrNull()
            busyId = -1L
            if (bytes != null) onReady(bytes)
        }
    }

    fun openWithSystem(att: AttachmentRecord, bytes: ByteArray) {
        val file = writeCache(context, att, bytes)
        if (file == null) {
            errorText = context.getString(R.string.read_attachment_failed, "cache write failed")
            return
        }
        val uri = runCatching {
            FileProvider.getUriForFile(context, context.packageName + ".fileprovider", file)
        }.getOrElse { e ->
            errorText = context.getString(R.string.read_attachment_failed, e.message ?: e.javaClass.simpleName)
            return
        }
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, att.mimeType.ifBlank { "application/octet-stream" })
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        try {
            context.startActivity(intent)
        } catch (e: ActivityNotFoundException) {
            errorText = context.getString(R.string.read_attachment_no_app)
            DiagLog.add("Attachment", "ACTION_VIEW 无匹配 App: ${att.mimeType}")
        }
    }

    val saveLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream"),
    ) { uri ->
        val payload = pendingSave
        pendingSave = null
        if (uri == null || payload == null) return@rememberLauncherForActivityResult
        val (att, bytes) = payload
        val ok = runCatching {
            context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
                ?: throw IllegalStateException("openOutputStream 返回 null")
        }.isSuccess
        if (!ok) {
            errorText = context.getString(R.string.read_attachment_failed, "write to document failed")
        } else {
            errorText = null
        }
    }

    Column(modifier = modifier.fillMaxWidth()) {
        Text(
            text = stringResource(R.string.read_attachments_title, attachments.size),
            style = MaterialTheme.typography.labelLarge,
            color = scheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(JmailTokens.spacingXs))
        attachments.forEach { att ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(JmailTokens.settingRowHeight)
                    .background(scheme.surfaceVariant, RoundedCornerShape(JmailTokens.radiusMd))
                    .padding(horizontal = JmailTokens.spacingMd),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.Filled.InsertDriveFile,
                    contentDescription = null,
                    tint = scheme.onSurfaceVariant,
                    modifier = Modifier.size(JmailTokens.avatarSize / 2),
                )
                Spacer(Modifier.width(JmailTokens.spacingSm))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = att.filename,
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = formatSize(att.size),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
                if (busyId == att.id) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(18.dp),
                        strokeWidth = 2.dp,
                        color = scheme.primary,
                    )
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs)) {
                        Icon(
                            Icons.Filled.Download,
                            contentDescription = stringResource(R.string.read_attachment_open),
                            tint = scheme.primary,
                            modifier = Modifier
                                .size(JmailTokens.touchTargetMin)
                                .clickable {
                                    readBytes(att) { bytes -> openWithSystem(att, bytes) }
                                }
                                .padding(JmailTokens.spacingMd),
                        )
                        Text(
                            text = stringResource(R.string.read_attachment_save),
                            style = MaterialTheme.typography.labelLarge,
                            color = scheme.primary,
                            modifier = Modifier
                                .height(JmailTokens.touchTargetMin)
                                .clickable {
                                    readBytes(att) { bytes ->
                                        pendingSave = att to bytes
                                        saveLauncher.launch(att.filename)
                                    }
                                }
                                .padding(horizontal = JmailTokens.spacingSm, vertical = JmailTokens.spacingMd),
                        )
                    }
                }
            }
            Spacer(Modifier.height(JmailTokens.spacingXs))
        }
        errorText?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = scheme.error,
            )
        }
    }
}

/** 附件字节落应用私有 cache（FileProvider 根 = cacheDir/attachments）。 */
private fun writeCache(context: Context, att: AttachmentRecord, bytes: ByteArray): File? = runCatching {
    val dir = File(context.cacheDir, "attachments").apply { mkdirs() }
    val safeName = att.filename.replace(Regex("[^A-Za-z0-9._\\-\\u4e00-\\u9fa5]"), "_").ifBlank { "attachment" }
    File(dir, "${att.id}_$safeName").apply { writeBytes(bytes) }
}.onFailure { Log.w("JmailAttach", "cache 写入失败: ${it.message}") }.getOrNull()

/** 附件大小（B/KB/MB，标签页与列表同口径）。 */
internal fun formatSize(bytes: Long): String = when {
    bytes < 1024 -> "$bytes B"
    bytes < 1024 * 1024 -> String.format(java.util.Locale.US, "%.1f KB", bytes / 1024.0)
    else -> String.format(java.util.Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
}

/** 上下文里的宿主 Activity（错误跳转/外部打开用；找不到返回 null 由调用方降级）。 */
internal fun Context.findActivity(): Activity? {
    var cur: Context = this
    while (cur is android.content.ContextWrapper) {
        if (cur is Activity) return cur
        cur = cur.baseContext
    }
    return null
}
