package com.jmail.app.ui.settings

import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.jmail.app.BuildConfig
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.notify.NotifyHelper
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * 诊断导出页（05 §4 诊断包；本波新增，替代原「无 onClick 死行」）。
 *
 * 生成内容 = 版本/构建/设备/ABI/语言 + 账户数（邮箱**打码**）+ 文件夹/会话/发件队列计数
 * + 关键偏好（脱敏）+ 进程内诊断日志环形缓冲（[DiagLog]，写入时已做邮箱与 token 打码）。
 * 保存走 `ACTION_CREATE_DOCUMENT`（用户自选位置，不自动落盘、不申请存储权限）。
 * 生成失败/写入失败一律可见红字提示（不静默）。
 */
@Composable
fun DiagnosticsScreen(repo: MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var report by remember { mutableStateOf<String?>(null) }
    var building by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }

    val fileName = remember {
        "jmail-diag-" + SimpleDateFormat("yyyyMMdd-HHmm", Locale.US).format(Date()) + ".txt"
    }

    val saveLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("text/plain"),
    ) { uri ->
        val payload = report
        if (uri == null || payload == null) return@rememberLauncherForActivityResult
        val ok = runCatching {
            context.contentResolver.openOutputStream(uri)?.use { out ->
                out.write(payload.toByteArray(Charsets.UTF_8))
            } ?: throw IllegalStateException("openOutputStream 返回 null")
        }.isSuccess
        error = if (ok) null else context.getString(R.string.diag_export_failed, "write failed")
        if (ok) DiagLog.add("Diag", "诊断包已导出")
    }

    LaunchedEffect(Unit) {
        building = true
        error = null
        report = runCatching { buildReport(context, repo) }.getOrElse { t ->
            error = context.getString(R.string.diag_export_failed, t.message ?: t.javaClass.simpleName)
            null
        }
        building = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        JmailSubPageBar(title = stringResource(R.string.diag_title), onBack = onBack)

        Text(
            text = stringResource(R.string.diag_summary_desc),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
        Spacer(Modifier.height(JmailTokens.spacingMd))

        OutlinedButton(
            onClick = {
                if (report == null) return@OutlinedButton
                saveLauncher.launch(fileName)
            },
            enabled = !building && report != null,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        ) {
            Text(stringResource(if (building) R.string.diag_building else R.string.diag_export))
        }
        Spacer(Modifier.height(JmailTokens.spacingMd))

        error?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            )
            Spacer(Modifier.height(JmailTokens.spacingSm))
        }

        // 预览（导出内容原文，用户可先检查有无敏感信息）
        report?.let { text ->
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = JmailTokens.gutterEdge)
                    .background(
                        MaterialTheme.colorScheme.surfaceVariant,
                        RoundedCornerShape(JmailTokens.radiusMd),
                    )
                    .padding(JmailTokens.spacingMd),
            ) {
                Text(
                    text = stringResource(R.string.diag_preview_title),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
                Spacer(Modifier.height(JmailTokens.spacingXs))
                Text(
                    text = text,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}

/** 组装诊断文本（全部敏感字段已打码；各数据源失败降级为 0/空，不抛给 UI 空白页）。 */
private suspend fun buildReport(context: android.content.Context, repo: MailRepository): String {
    val accounts = runCatching { repo.accounts() }.getOrDefault(emptyList())
    val outbox = runCatching { repo.outboxItems() }.getOrDefault(emptyList())
    // R-20261211-008：诊断包的草稿数改读 core 草稿表（旧 draftThreads 读的是 IMAP DRAFTS 会话，
    // 会把"服务器上的草稿文件夹内容"当成"本机草稿数"，诊断结论失真）
    val drafts = runCatching { repo.listDrafts() }.getOrDefault(emptyList())
    val folders = repo.state.value.folders
    val sb = StringBuilder()
    val now = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
    sb.appendLine("Jmail 诊断包 $now")
    sb.appendLine("version=${BuildConfig.VERSION_NAME} build=${BuildConfig.BUILD_TYPE} flavor=${BuildConfig.FLAVOR}")
    sb.appendLine("device=${Build.MANUFACTURER} ${Build.MODEL} android=${Build.VERSION.RELEASE} sdk=${Build.VERSION.SDK_INT}")
    sb.appendLine("abis=${Build.SUPPORTED_ABIS.joinToString(",")}")
    sb.appendLine("locale=${Locale.getDefault().toLanguageTag()} lang=${PrefsStore.appLanguage(context)}")
    sb.appendLine(
        "theme=${PrefsStore.themeModeName(context)} font=${PrefsStore.fontScale(context)} " +
            "density=${PrefsStore.listDensity(context)}",
    )
    sb.appendLine(
        "notifyGranted=${NotifyHelper.notificationsGranted(context)} " +
            "notify=${PrefsStore.notificationsEnabled(context)} " +
            "realtime=${PrefsStore.realtimeEnabled(context)} " +
            "interval=${PrefsStore.syncIntervalMinutes(context)}min",
    )
    sb.appendLine(
        "applock=${PrefsStore.appLockEnabled(context)} secureScreen=${PrefsStore.secureScreenEnabled(context)}",
    )
    sb.appendLine("--- accounts (${accounts.size}) ---")
    accounts.forEach { acc ->
        sb.appendLine("id=${acc.id} email=${DiagLog.maskEmail(acc.email)} provider=${acc.provider} enabled=${acc.isEnabled}")
    }
    sb.appendLine("folders=${folders.size} outbox=${outbox.size} drafts=${drafts.size}")
    sb.appendLine("--- recent events (${DiagLog.snapshot().size}) ---")
    DiagLog.snapshot().forEach { sb.appendLine(it) }
    return sb.toString()
}
