package com.jmail.app.ui.compose

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.jmail_api.ComposeInput
import uniffi.jmail_api.MessageRecord

/**
 * 撰写页（docs/10 §5.5：compact/medium 一致，全屏推栈 L3；A1）：
 * 顶栏（返回=自动存草稿 + 标题）→ 收件人/主题/正文输入 → 底部 primary「发送」。
 * 发送 = sendMailWithAttachments（内测附件恒空，SAF 选择器后置 W6+，链路保持接线）
 * → processOutbox → toast「已加入发件箱」+ popBack（brief C4 口径）。
 * 草稿缓冲：内容变更 5s 防抖 saveDraft 落核心 drafts（05 §4）；附件/定时发送/芯片输入
 * 抄送密送折叠：内测后置（报告登记）。
 */
@Composable
fun ComposeScreen(
    repo: MailRepository,
    quoteThreadId: Long?,
    quoteMessageId: Long?,
    forwardMode: Boolean,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme

    var to by rememberSaveable { mutableStateOf("") }
    var subject by rememberSaveable { mutableStateOf("") }
    var body by rememberSaveable { mutableStateOf("") }
    var toErr by remember { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var draftJob by remember { mutableStateOf<Job?>(null) }

    val accountId = repo.state.collectAsState().value.accounts.firstOrNull()?.id ?: -1L

    // 回复/转发预填（引用最新一封：头部 > 前缀，docs/10 §5.5 草稿缓冲前置：进页即有内容）
    LaunchedEffect(quoteMessageId) {
        val mid = quoteMessageId ?: return@LaunchedEffect
        val msg = runCatching {
            repo.threadMessages(quoteThreadId ?: return@LaunchedEffect)
                .firstOrNull { it.id == mid }
        }.getOrNull() ?: return@LaunchedEffect
        if (forwardMode) {
            subject = "Fwd: " + (msg.subject ?: "")
            body = buildForwardBody(msg)
        } else {
            subject = "Re: " + (msg.subject ?: "")
            body = buildReplyBody(msg)
            to = extractAddress(msg.fromText)
        }
    }

    // 草稿 5s 防抖（内存即存 + 5s 落核心 drafts；05 §4 口径）
    fun scheduleDraft() {
        draftJob?.cancel()
        if (accountId < 0) return
        draftJob = scope.launch {
            delay(5000)
            runCatching {
                repo.saveDraft(
                    ComposeInput(
                        accountId = accountId,
                        identityId = null,
                        to = splitRecipients(to),
                        cc = emptyList(),
                        bcc = emptyList(),
                        subject = subject.takeIf { it.isNotBlank() },
                        bodyText = body,
                        scheduledAt = null,
                        encrypt = false,
                    ),
                )
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        // 顶栏 56dp：返回（自动存草稿）+ 标题
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.topBarHeight)
                .padding(horizontal = JmailTokens.spacingXs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = {
                draftJob?.cancel()
                if (accountId >= 0 && (to.isNotBlank() || subject.isNotBlank() || body.isNotBlank())) {
                    scope.launch {
                        runCatching {
                            repo.saveDraft(
                                ComposeInput(
                                    accountId = accountId, identityId = null,
                                    to = splitRecipients(to), cc = emptyList(), bcc = emptyList(),
                                    subject = subject.takeIf { it.isNotBlank() }, bodyText = body,
                                    scheduledAt = null, encrypt = false,
                                ),
                            )
                        }
                        onDone()
                    }
                } else {
                    onDone()
                }
            }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.cd_back))
            }
            Text(
                text = stringResource(R.string.compose_title),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.onSurface,
            )
        }

        Column(
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
        ) {
            OutlinedTextField(
                value = to,
                onValueChange = { to = it; toErr = false; scheduleDraft() },
                label = { Text(stringResource(R.string.compose_to)) },
                isError = toErr,
                supportingText = if (toErr) {
                    { Text(stringResource(R.string.compose_field_to), color = scheme.error) }
                } else null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = subject,
                onValueChange = { subject = it; scheduleDraft() },
                label = { Text(stringResource(R.string.compose_subject)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = body,
                onValueChange = { body = it; scheduleDraft() },
                label = { Text(stringResource(R.string.compose_body_hint)) },
                minLines = 8,
                modifier = Modifier.fillMaxWidth(),
            )

            // 底部右下 primary「发送」（§5.5 结构）
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = JmailTokens.spacingLg)
                    .navigationBarsPadding(),
                horizontalArrangement = Arrangement.End,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = {
                        val recipients = splitRecipients(to)
                        toErr = recipients.isEmpty() || recipients.any { !it.contains("@") }
                        if (toErr) return@Button
                        sending = true
                        draftJob?.cancel()
                        scope.launch {
                            val ok = runCatching {
                                repo.sendMailWithAttachments(
                                    ComposeInput(
                                        accountId = accountId,
                                        identityId = null,
                                        to = recipients,
                                        cc = emptyList(),
                                        bcc = emptyList(),
                                        subject = subject.takeIf { it.isNotBlank() },
                                        bodyText = body,
                                        scheduledAt = null,
                                        encrypt = false,
                                    ),
                                )
                            }.isSuccess
                            sending = false
                            if (ok) {
                                repo.notify(R.string.compose_sent_toast)
                                onDone()
                            }
                            // 失败：事件总线浮出原文（snackbar），留在页面可重发
                        }
                    },
                    enabled = !sending && accountId >= 0,
                ) {
                    if (sending) {
                        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(JmailTokens.spacingSm))
                    }
                    Icon(Icons.AutoMirrored.Filled.Send, contentDescription = stringResource(R.string.cd_send))
                    Spacer(Modifier.width(JmailTokens.spacingSm))
                    Text(stringResource(if (sending) R.string.compose_sending else R.string.compose_send))
                }
            }
        }
    }
}

/** 收件人拆分（逗号/分号/空白分隔 → 规范化列表）。 */
private fun splitRecipients(raw: String): List<String> =
    raw.split(',', ';', ' ')
        .map { it.trim() }
        .filter { it.isNotBlank() }

/** fromText（"Name <a@b.c>" / "a@b.c"）→ 地址。 */
private fun extractAddress(fromText: String): String =
    Regex("<([^>]+)>").find(fromText)?.groupValues?.get(1) ?: fromText.trim()

/** 回复引用体（引用头 + 前 3 行 > 前缀；桌面同语义简化版）。 */
private fun buildReplyBody(m: MessageRecord): String =
    buildString {
        appendLine()
        appendLine()
        appendLine(m.fromText + " " + stringOfQuoteTime(m) + ":")
        m.bodyText.lineSequence().take(3).forEach { appendLine("> $it") }
        if (m.bodyText.lineSequence().count() > 3) appendLine("> …")
    }

private fun buildForwardBody(m: MessageRecord): String =
    buildString {
        appendLine()
        appendLine()
        appendLine("---------- Forwarded message ----------")
        appendLine("From: " + m.fromText)
        appendLine("Subject: " + (m.subject ?: ""))
        appendLine("Date: " + stringOfQuoteTime(m))
        appendLine()
        append(m.bodyText)
    }

private fun stringOfQuoteTime(m: MessageRecord): String = formatThreadTime(m.sentAt ?: m.receivedAt)
