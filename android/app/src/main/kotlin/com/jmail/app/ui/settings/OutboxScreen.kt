package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.DraftItem
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.OutboxRecord
import uniffi.jmail_api.ScheduledRecord

/**
 * 发件箱 / 草稿箱页（用例10；docs/10 §6 L3 全屏推栈）。
 *
 * - **发件队列**：core `listOutbox`（state ∈ queued/retrying/failed/sent，含 attempts/lastError）；
 *   failed 可「重试」（`retryOutboxItem`），queued/retrying 可「撤销」（`cancelOutboxItem`），
 *   顶部「立即处理队列」= `processOutbox`（受限网络等场景手动推进）。
 * - **草稿箱（R-20261211-008 数据源纠偏）**：改读 core `list_drafts`（drafts 表，本机撰写页
 *   产生的真草稿），不再读 IMAP DRAFTS 文件夹的会话投影（旧数据源既空又与本机草稿重复）。
 *   每行给「继续写」+「删除草稿」——原先没有任何删除动作，草稿只增不减。
 * - 失败一律事件总线 snackbar 原文（`repo.notifyFailure`），不静默。
 */
@Composable
fun OutboxScreen(
    repo: MailRepository,
    onBack: () -> Unit,
    onOpenDraft: (draftId: Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val state by repo.state.collectAsState()
    var queue by remember { mutableStateOf<List<OutboxRecord>?>(null) }
    var drafts by remember { mutableStateOf<List<DraftItem>?>(null) }
    // 草稿门面绑定是否就绪（未再生时给可见说明，而不是让人以为"草稿丢了"）
    var draftsReady by remember { mutableStateOf(true) }
    var scheduled by remember { mutableStateOf<List<ScheduledRecord>?>(null) }
    var busy by remember { mutableStateOf(false) }

    // 状态标签（四语资源，组合内取一次）
    val queuedLabel = stringResource(R.string.outbox_state_queued)
    val retryingLabel = stringResource(R.string.outbox_state_retrying)
    val failedLabel = stringResource(R.string.outbox_state_failed)
    val sentLabel = stringResource(R.string.outbox_state_sent)

    fun stateLabel(raw: String): String = when (raw) {
        "queued" -> queuedLabel
        "retrying" -> retryingLabel
        "failed" -> failedLabel
        "sent" -> sentLabel
        else -> raw
    }

    suspend fun reload() {
        queue = repo.outboxItems()
        draftsReady = repo.draftsSupported()
        drafts = repo.listDrafts()
        scheduled = repo.scheduledMails()
    }

    LaunchedEffect(Unit) { reload() }

    fun accountLabel(accountId: Long): String {
        val acc = state.accounts.firstOrNull { it.id == accountId }
        return acc?.displayName?.takeIf { it.isNotBlank() } ?: acc?.email ?: accountId.toString()
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.outbox_title), onBack = onBack)

        // ===== 发件队列标题行（右侧「立即处理队列」）=====
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.outbox_section_queue),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.weight(1f),
            )
            if (busy) {
                CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
            } else {
                TextButton(onClick = {
                    busy = true
                    scope.launch {
                        repo.processOutboxNow()
                        reload()
                        busy = false
                    }
                }) {
                    Text(stringResource(R.string.outbox_process_now))
                }
            }
        }

        val q = queue
        when {
            q == null -> HintText(stringResource(R.string.list_loading))
            q.isEmpty() -> HintText(stringResource(R.string.outbox_empty_queue))
            else -> q.forEach { item ->
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = accountLabel(item.accountId),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Spacer(Modifier.width(JmailTokens.spacingSm))
                        Text(
                            text = stateLabel(item.state),
                            style = MaterialTheme.typography.labelLarge,
                            color = when (item.state) {
                                "failed" -> MaterialTheme.colorScheme.error
                                "sent" -> MaterialTheme.colorScheme.primary
                                else -> MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        )
                    }
                    if (item.recipients.isNotEmpty()) {
                        Text(
                            text = item.recipients.joinToString(", "),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Text(
                        text = stringResource(R.string.outbox_attempts, item.attempts.toInt()),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    item.lastError?.takeIf { it.isNotBlank() }?.let { err ->
                        Text(
                            text = err,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                        if (item.state == "failed") {
                            OutlinedButton(onClick = {
                                scope.launch {
                                    repo.retryOutbox(item.id)
                                    reload()
                                }
                            }) {
                                Text(stringResource(R.string.outbox_retry))
                            }
                        }
                        if (item.state == "queued" || item.state == "retrying") {
                            OutlinedButton(onClick = {
                                scope.launch {
                                    repo.cancelOutbox(item.id)
                                    reload()
                                }
                            }) {
                                Text(stringResource(R.string.outbox_cancel))
                            }
                        }
                    }
                }
                JmailSettingDivider()
            }
        }

        // ===== 草稿箱 =====
        Text(
            text = stringResource(R.string.outbox_section_drafts),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingMd),
        )
        val d = drafts
        when {
            d == null -> HintText(stringResource(R.string.list_loading))
            !draftsReady -> HintText(stringResource(R.string.outbox_drafts_binding_pending))
            d.isEmpty() -> HintText(stringResource(R.string.outbox_empty_drafts))
            else -> d.forEach { item ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = item.subject ?: stringResource(R.string.read_no_subject),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = formatThreadTime(item.updatedAt) +
                                if (item.to.isNotEmpty()) " · " + item.to.first() else "",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    // 继续写（核心已支持按 draft id 续写：updateDraft 走同一行，不再另起草稿）
                    TextButton(onClick = { onOpenDraft(item.id) }) {
                        Text(stringResource(R.string.outbox_draft_open))
                    }
                    // 删除草稿（R-20261211-008：原实现无任何删除动作，草稿只增不减）
                    TextButton(onClick = {
                        scope.launch {
                            repo.deleteDraft(item.id)
                            reload()
                        }
                    }) {
                        Text(
                            text = stringResource(R.string.outbox_draft_delete),
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
                JmailSettingDivider()
            }
        }

        // ===== 定时发送（core listScheduled / cancelScheduled）=====
        Text(
            text = stringResource(R.string.scheduled_section),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingMd),
        )
        val sc = scheduled
        when {
            sc == null -> HintText(stringResource(R.string.list_loading))
            sc.isEmpty() -> HintText(stringResource(R.string.scheduled_empty))
            else -> sc.forEach { item ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = item.subject ?: stringResource(R.string.read_no_subject),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = stringResource(
                                R.string.scheduled_at,
                                formatThreadTime(item.scheduledAt),
                            ) + (if (item.recipients.isNotEmpty()) " · " + item.recipients.first() else ""),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    TextButton(onClick = {
                        scope.launch {
                            repo.cancelScheduled(item.outboxId)
                            reload()
                        }
                    }) {
                        Text(stringResource(R.string.scheduled_cancel))
                    }
                }
                JmailSettingDivider()
            }
        }

        // 空态兜底动作：两栏都空时给刷新出口 + 说明（不静默空白页）
        if (q?.isEmpty() == true && d?.isEmpty() == true) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(JmailTokens.spacingLg),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        text = stringResource(R.string.outbox_draft_hint),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    OutlinedButton(onClick = {
                        scope.launch {
                            busy = true
                            reload()
                            busy = false
                        }
                    }) {
                        Icon(
                            Icons.Filled.Refresh,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(Modifier.width(JmailTokens.spacingXs))
                        Text(stringResource(R.string.outbox_refresh))
                    }
                }
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}

/** 空态/加载提示行（设置子页共用：outbox / labels / snooze）。 */
@Composable
internal fun HintText(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
    )
}
