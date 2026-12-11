package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Label
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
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
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_api.LabelRecord
import uniffi.jmail_api.MessageRecord

/**
 * 标签页（core `listLabels/createLabel/deleteLabel/listMessagesByLabel`）。
 *
 * - 按账户分组列出标签，可新建（名称）/删除（返回受影响邮件数）；
 * - 点标签 → 列出该标签下邮件（`MessageRecord` 无 threadId，故此处**只读展示**，
 *   打开阅读需走会话——登记为 UI 限制，见交付报告）。
 * - 会话打标签入口在列表行长按菜单 / 阅读页（`JmailLabelPickerDialog`）。
 */
@Composable
fun LabelsScreen(repo: MailRepository, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val state by repo.state.collectAsState()
    val scheme = MaterialTheme.colorScheme

    var labels by remember { mutableStateOf<List<Pair<AccountSummaryRecord, LabelRecord>>?>(null) }
    var createOpen by remember { mutableStateOf(false) }
    var newName by remember { mutableStateOf("") }
    var createAccountId by remember { mutableStateOf(-1L) }
    var selected by remember { mutableStateOf<LabelRecord?>(null) }
    var messages by remember { mutableStateOf<List<MessageRecord>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val createFailedText = stringResource(R.string.labels_create_failed)

    suspend fun reload() {
        val accs = state.accounts
        val all = ArrayList<Pair<AccountSummaryRecord, LabelRecord>>()
        for (acc in accs) {
            repo.labels(acc.id).forEach { all += acc to it }
        }
        labels = all
        val current = selected
        if (current != null) {
            messages = repo.messagesByLabel(current.id)
        }
    }

    LaunchedEffect(Unit) { reload() }
    LaunchedEffect(state.accounts) { reload() }

    fun accountLabel(acc: AccountSummaryRecord): String =
        acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.labels_title), onBack = onBack)

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.labels_group_all),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.primary,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                enabled = state.accounts.isNotEmpty(),
                onClick = {
                    createAccountId = state.accounts.firstOrNull()?.id ?: -1L
                    newName = ""
                    createOpen = true
                },
            ) {
                Icon(Icons.Filled.Add, contentDescription = null)
                Spacer(Modifier.width(JmailTokens.spacingXs))
                Text(stringResource(R.string.labels_new))
            }
        }

        val rows = labels
        when {
            rows == null -> HintText(stringResource(R.string.list_loading))
            rows.isEmpty() -> HintText(stringResource(R.string.labels_empty))
            else -> rows.forEach { (acc, label) ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .clickable {
                            selected = label
                            messages = null
                            scope.launch { messages = repo.messagesByLabel(label.id) }
                        }
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.Filled.Label,
                        contentDescription = null,
                        tint = scheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.width(JmailTokens.spacingSm))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = label.name,
                            style = MaterialTheme.typography.bodyMedium,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = accountLabel(acc),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    IconButton(onClick = {
                        scope.launch {
                            val affected = repo.deleteLabel(label.id)
                            DiagLog.add("Labels", "删除标签 ${label.name}（影响 $affected 封）")
                            if (selected?.id == label.id) {
                                selected = null
                                messages = null
                            }
                            reload()
                        }
                    }) {
                        Icon(
                            Icons.Filled.Delete,
                            contentDescription = stringResource(R.string.labels_delete),
                            tint = scheme.onSurfaceVariant,
                        )
                    }
                }
                JmailSettingDivider()
            }
        }

        // 选中标签的邮件列表（只读展示）
        selected?.let { label ->
            Text(
                text = stringResource(R.string.labels_messages_title, label.name),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.primary,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingMd),
            )
            val list = messages
            when {
                list == null -> HintText(stringResource(R.string.list_loading))
                list.isEmpty() -> HintText(stringResource(R.string.labels_messages_empty))
                else -> list.forEach { m ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
                    ) {
                        Text(
                            text = m.subject ?: stringResource(R.string.read_no_subject),
                            style = MaterialTheme.typography.bodyMedium,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = m.fromText + " · " + formatThreadTime(m.sentAt ?: m.receivedAt),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        error?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = scheme.error,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            )
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }

    if (createOpen) {
        AlertDialog(
            onDismissRequest = { createOpen = false },
            title = { Text(stringResource(R.string.labels_new)) },
            text = {
                Column {
                    OutlinedTextField(
                        value = newName,
                        onValueChange = { newName = it },
                        label = { Text(stringResource(R.string.labels_new_hint)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (state.accounts.size > 1) {
                        Spacer(Modifier.height(JmailTokens.spacingSm))
                        Text(
                            text = stringResource(R.string.labels_account),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                        )
                        state.accounts.forEach { acc ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(JmailTokens.touchTargetMin)
                                    .clickable { createAccountId = acc.id },
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                androidx.compose.material3.RadioButton(
                                    selected = createAccountId == acc.id,
                                    onClick = { createAccountId = acc.id },
                                )
                                Spacer(Modifier.width(JmailTokens.spacingXs))
                                Text(
                                    text = accountLabel(acc),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = scheme.onSurface,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = newName.isNotBlank() && createAccountId > 0,
                    onClick = {
                        val name = newName.trim()
                        val accId = createAccountId
                        createOpen = false
                        scope.launch {
                            val created = repo.createLabel(accId, name)
                            if (created == null) {
                                error = createFailedText
                            } else {
                                DiagLog.add("Labels", "新建标签 $name（账户 $accId）")
                                error = null
                            }
                            reload()
                        }
                    },
                ) {
                    Text(stringResource(R.string.dialog_confirm))
                }
            },
            dismissButton = {
                TextButton(onClick = { createOpen = false }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }
}
