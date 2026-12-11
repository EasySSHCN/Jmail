package com.jmail.app.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.LabelRecord
import java.util.Calendar

/**
 * 会话级「标签」多选（core 标签语义在 message 级；本对话框对会话内每封应用同一标签集）。
 * 数据面：`listLabels(accountId)` + 会话内各封 `messageLabels(id)` 并集作为初始勾选。
 */
@Composable
fun JmailLabelPickerDialog(
    repo: MailRepository,
    accountId: Long,
    threadId: Long,
    onDismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var labels by remember { mutableStateOf<List<LabelRecord>?>(null) }
    var selected by remember { mutableStateOf<Set<Long>>(emptySet()) }
    var saving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(accountId, threadId) {
        labels = repo.labels(accountId)
        selected = repo.threadLabelIds(threadId).toSet()
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.labels_pick_title)) },
        text = {
            val list = labels
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                if (list == null) {
                    Text(
                        text = stringResource(R.string.list_loading),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else if (list.isEmpty()) {
                    Text(
                        text = stringResource(R.string.labels_pick_empty),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    list.forEach { label ->
                        val checked = label.id in selected
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(JmailTokens.settingRowHeight)
                                .clickable {
                                    selected = if (checked) selected - label.id else selected + label.id
                                },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = {
                                    selected = if (checked) selected - label.id else selected + label.id
                                },
                            )
                            Spacer(Modifier.width(JmailTokens.spacingSm))
                            Text(
                                text = label.name,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                error?.let { msg ->
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = labels != null && !saving,
                onClick = {
                    saving = true
                    scope.launch {
                        val changed = runCatching { repo.setThreadLabels(threadId, selected.toList()) }
                        saving = false
                        changed.onSuccess { n ->
                            DiagLog.add("Labels", "会话 $threadId 标签更新，影响 $n 封")
                            onDismiss()
                        }.onFailure { t ->
                            error = t.message ?: t.javaClass.simpleName
                        }
                    }
                },
            ) {
                Text(stringResource(R.string.dialog_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.dialog_cancel)) }
        },
    )
}

/** 稍后处理预设（1 小时 / 明天 09:00 / 下周同一时间）。 */
@Composable
fun JmailSnoozeDialog(
    repo: MailRepository,
    threadId: Long,
    onDismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val failedText = stringResource(R.string.snooze_failed)

    fun untilOf(kind: Int): Long = Calendar.getInstance().apply {
        when (kind) {
            0 -> add(Calendar.HOUR_OF_DAY, 1)
            1 -> {
                add(Calendar.DAY_OF_YEAR, 1)
                set(Calendar.HOUR_OF_DAY, 9)
                set(Calendar.MINUTE, 0)
                set(Calendar.SECOND, 0)
            }
            else -> add(Calendar.DAY_OF_YEAR, 7)
        }
    }.timeInMillis

    fun apply(kind: Int) {
        busy = true
        error = null
        scope.launch {
            val ok = repo.snoozeThread(threadId, untilOf(kind))
            busy = false
            if (ok) {
                DiagLog.add("Snooze", "会话 $threadId 稍后处理（kind=$kind）")
                onDismiss()
            } else {
                error = failedText
            }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.snooze_title)) },
        text = {
            Column {
                listOf(
                    stringResource(R.string.snooze_1h),
                    stringResource(R.string.snooze_tomorrow),
                    stringResource(R.string.snooze_week),
                ).forEachIndexed { index, label ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(JmailTokens.settingRowHeight)
                            .clickable(enabled = !busy) { apply(index) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
                error?.let { msg ->
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.dialog_cancel)) }
        },
    )
}
