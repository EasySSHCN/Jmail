package com.jmail.app.ui.settings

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
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.SnoozeRecord

/**
 * 稍后处理列表（core `listSnoozed` / `unsnoozeThread`）。
 * 入口：列表行长按菜单「稍后处理」（`JmailSnoozeDialog`）→ 本页可提前收回。
 */
@Composable
fun SnoozeScreen(repo: MailRepository, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    var rows by remember { mutableStateOf<List<SnoozeRecord>?>(null) }

    suspend fun reload() {
        rows = repo.snoozedThreads()
    }

    LaunchedEffect(Unit) { reload() }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.snooze_list_title), onBack = onBack)
        val list = rows
        when {
            list == null -> HintText(stringResource(R.string.list_loading))
            list.isEmpty() -> HintText(stringResource(R.string.snooze_empty))
            else -> list.forEach { item ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = item.subject.ifBlank { stringResource(R.string.read_no_subject) },
                            style = MaterialTheme.typography.bodyMedium,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = item.fromText + " · " +
                                stringResource(R.string.snooze_until, formatThreadTime(item.snoozedUntil)),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    TextButton(onClick = {
                        scope.launch {
                            repo.unsnoozeThread(item.threadId)
                            reload()
                        }
                    }) {
                        Text(stringResource(R.string.snooze_cancel))
                    }
                }
                JmailSettingDivider()
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}
