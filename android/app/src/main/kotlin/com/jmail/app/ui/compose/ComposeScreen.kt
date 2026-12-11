package com.jmail.app.ui.compose

import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AlternateEmail
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.DraftSession
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.read.formatSize
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.jmail_api.ComposeInput
import uniffi.jmail_api.IdentityRecord
import uniffi.jmail_api.MailAttachment
import uniffi.jmail_api.MessageRecord
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale

/** 已选附件（发送时转 [MailAttachment]；DataB64 常驻内存，附件 ≤ [MAX_TOTAL_BYTES]）。 */
private data class PickedAttachment(
    val filename: String,
    val mimeType: String,
    val size: Long,
    val dataB64: String,
)

/** 单封附件上限 10MB / 合计 20MB（超出给可见错误，不静默丢）。 */
private const val MAX_SINGLE_BYTES = 10L * 1024 * 1024
private const val MAX_TOTAL_BYTES = 20L * 1024 * 1024

/**
 * 撰写页（docs/10 §5.5：compact/medium 一致，全屏推栈 L3；A1）：
 * 顶栏（返回=自动存草稿 + 标题）→ **发件身份条（账户 + 身份，可切换）** → 收件人/主题/正文
 * → 附件条（SAF 多选）→ 底部 primary「发送」。
 *
 * 发件账户解析顺序（修 P0「回复用错账户」）：
 * 1. 回复/转发：取被引用**邮件记录**的 `accountId`（阅读页数据）；
 * 2. 会话级：取该会话首封的 `accountId`；
 * 3. 新写邮件：当前选中账户（[PrefsStore] 无选中项时取第一个账户），可由用户切换。
 * 身份：`listIdentities(accountId)` 拉账户内身份清单（默认身份优先），选中项随
 * `ComposeInput.identityId` 下发；清单为空（老账户无独立身份行）时回退「账户默认身份」
 * 并在 UI 明示（identityId = null = core 用 `default_identity`）。
 */
@Composable
fun ComposeScreen(
    repo: MailRepository,
    quoteThreadId: Long?,
    quoteMessageId: Long?,
    forwardMode: Boolean,
    draftMessageId: Long? = null,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val scheme = MaterialTheme.colorScheme
    val state by repo.state.collectAsState()

    var to by rememberSaveable { mutableStateOf("") }
    var subject by rememberSaveable { mutableStateOf("") }
    var body by rememberSaveable { mutableStateOf("") }
    // R-034（HTML 撰写）：编辑模式 = 纯文本 / HTML 源码。切到 HTML 时 `body` 存 HTML 源码，
    // 下发 `ComposeInput.bodyHtml`（core 走 multipart/alternative），纯文本兜底由
    // `htmlToPlainFallback` 去标签生成。`htmlSource` 保留上次的 HTML 源码，
    // 让「HTML → 纯文本 → 又切回 HTML」不丢格式（纯文本阶段编辑的内容以它为准回填）。
    var bodyIsHtml by rememberSaveable { mutableStateOf(false) }
    var htmlSource by rememberSaveable { mutableStateOf("") }
    var toErr by remember { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var draftJob by remember { mutableStateOf<Job?>(null) }
    var accountId by rememberSaveable { mutableStateOf(-1L) }
    var identityMenuOpen by remember { mutableStateOf(false) }
    // 发件身份（core listIdentities；-1 = 回退账户默认身份，identityId 传 null）
    var identities by remember { mutableStateOf<List<IdentityRecord>>(emptyList()) }
    var identityId by rememberSaveable { mutableStateOf(-1L) }
    var attachments by remember { mutableStateOf<List<PickedAttachment>>(emptyList()) }
    var attachmentError by remember { mutableStateOf<String?>(null) }
    var quoteApplied by rememberSaveable { mutableStateOf(false) }

    // ===== 草稿去重（R-20261211-008 ②）：首存 INSERT 记住 draftId，之后一律 UPDATE =====
    // 现状缺陷：5s 防抖每次都 saveDraft（纯 INSERT），一封信写几分钟就堆出 N 行只差半句的草稿。
    // 修法：draftId 一旦拿到就只走 updateDraft（core 覆盖 subject/正文/收件人，保留归属与创建时间）。
    var draftId by rememberSaveable { mutableStateOf(-1L) }
    // updateDraft 绑定是否就绪（绑定待再生期 = false → 后续保存跳过而不堆行，见 DraftSession）
    var draftUpdateReady by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        draftUpdateReady = runCatching { repo.draftUpdateSupported() }.getOrDefault(false)
    }

    // 默认账户：当前选中账户（抽屉/文件夹锚）→ 否则第一个账户；回复场景由下方引用解析覆盖
    LaunchedEffect(state.accounts, state.currentFolderAccountId) {
        if (accountId < 0) {
            val preferred = state.currentFolderAccountId?.takeIf { id ->
                state.accounts.any { it.id == id }
            }
            accountId = preferred ?: state.accounts.firstOrNull()?.id ?: -1L
        }
    }

    // 身份清单（账户切换即重载；选中项失效则回落默认身份）
    LaunchedEffect(accountId) {
        identities = if (accountId > 0) repo.identities(accountId) else emptyList()
        if (identities.none { it.id == identityId }) {
            identityId = identities.firstOrNull { it.isDefault }?.id
                ?: identities.firstOrNull()?.id
                ?: -1L
        }
    }

    // 回复/转发/续写草稿预填（引用最新一封：头部 > 前缀，docs/10 §5.5 草稿缓冲前置：进页即有内容）
    LaunchedEffect(quoteMessageId, quoteThreadId, draftMessageId) {
        if (quoteApplied) return@LaunchedEffect
        // 续写草稿：参数是 **core 草稿表 rowid**（R-20261211-008 数据源纠偏后，
        // 发件箱页草稿区来自 list_drafts，不再是 IMAP DRAFTS 会话的 message id）。
        // 拿到即回填 draftId → 之后的每次保存都 UPDATE 这份草稿，不会另起新行。
        if (draftMessageId != null) {
            val draft = runCatching { repo.draftById(draftMessageId) }.getOrNull()
            if (draft != null) {
                draftId = draft.id
                accountId = draft.accountId
                identityId = draft.identityId ?: -1L
                subject = draft.subject ?: ""
                // R-034：存过 HTML 正文 = 上次编辑在 HTML 模式，优先回填 HTML 源码
                val draftHtml = draft.bodyHtml
                body = draftHtml ?: draft.bodyText
                htmlSource = draftHtml ?: ""
                bodyIsHtml = draftHtml != null
                to = draft.to.joinToString(", ")
                quoteApplied = true
            }
            return@LaunchedEffect
        }
        val mid = quoteMessageId
        if (mid == null) return@LaunchedEffect
        val msg = runCatching {
            repo.threadMessages(quoteThreadId ?: return@LaunchedEffect)
                .firstOrNull { it.id == mid }
        }.getOrNull() ?: return@LaunchedEffect
        // 发件账户 = 被引用邮件所属账户（修「恒取 accounts.firstOrNull()」）
        if (msg.accountId > 0) accountId = msg.accountId
        if (forwardMode) {
            subject = "Fwd: " + (msg.subject ?: "")
            body = buildForwardBody(msg)
        } else {
            subject = "Re: " + (msg.subject ?: "")
            body = buildReplyBody(msg)
            to = extractAddress(msg.fromText)
        }
        quoteApplied = true
    }

    fun buildComposeInput(): ComposeInput = ComposeInput(
        accountId = accountId,
        // 选中的发件身份；-1 = 该账户无独立身份记录 → null = core 用账户默认身份
        identityId = identityId.takeIf { it > 0 },
        to = splitRecipients(to),
        cc = emptyList(),
        bcc = emptyList(),
        subject = subject.takeIf { it.isNotBlank() },
        // R-034：HTML 模式下 body 是 HTML 源码 → bodyHtml 带上（core 发
        // multipart/alternative），bodyText 用去标签兜底（不支持 HTML 的客户端可读）。
        bodyText = if (bodyIsHtml) htmlToPlainFallback(body) else body,
        bodyHtml = body.takeIf { bodyIsHtml && it.isNotBlank() },
        scheduledAt = null,
        encrypt = false,
    )

    /**
     * 单次落库（首存 INSERT / 后续 UPDATE / 空内容跳过 / 绑定待再生跳过）。
     * 决策纯逻辑在 [DraftSession.decide]，此处只做副作用与诊断。
     *
     * 注意：Kotlin 局部函数不能前向引用，故本函数必须定义在 [scheduleDraft] 之前。
     */
    suspend fun saveDraftNow() {
        if (accountId < 0) return
        val action = DraftSession.decide(
            currentDraftId = draftId,
            hasContent = DraftSession.hasContent(to, subject, body),
            updateSupported = draftUpdateReady,
        )
        when (action) {
            DraftSession.Action.SKIP_EMPTY -> Unit
            DraftSession.Action.INSERT -> {
                runCatching { repo.saveDraft(buildComposeInput()) }
                    .onSuccess { id ->
                        draftId = id
                        DiagLog.add("Compose", "草稿首存 draftId=$id（后续保存走 UPDATE）")
                    }
                    .onFailure { e ->
                        DiagLog.add("Compose", "草稿保存失败 ${e.javaClass.simpleName}: ${e.message}")
                    }
            }
            DraftSession.Action.UPDATE -> {
                val ok = runCatching { repo.updateDraft(draftId, buildComposeInput()) }.getOrDefault(false)
                if (!ok) DiagLog.add("Compose", "草稿 updateDraft 失败 draftId=$draftId")
            }
            DraftSession.Action.SKIP_BINDING_PENDING -> {
                // 绑定未再生：宁可本次不保存，也不 INSERT 第二行（重复草稿是用户可见脏数据）
                DiagLog.add("Compose", "updateDraft 绑定待再生 → 跳过本次草稿保存（不堆行）draftId=$draftId")
            }
        }
    }

    // 草稿 5s 防抖（内存即存 + 5s 落核心 drafts；05 §4 口径）
    fun scheduleDraft() {
        draftJob?.cancel()
        if (accountId < 0) return
        draftJob = scope.launch {
            delay(5000)
            saveDraftNow()
        }
    }

    // SAF 多选附件 → 读字节 → base64（MailAttachment.dataB64）
    val pickAttachments = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris ->
        if (uris.isNullOrEmpty()) return@rememberLauncherForActivityResult
        attachmentError = null
        var total = attachments.sumOf { it.size }
        val added = ArrayList<PickedAttachment>()
        for (uri in uris) {
            val picked = readPicked(context, uri)
            if (picked == null) {
                attachmentError = context.getString(R.string.compose_attachment_read_failed, uri.toString())
                continue
            }
            if (picked.size > MAX_SINGLE_BYTES) {
                attachmentError = context.getString(R.string.compose_attachment_too_large, picked.filename)
                continue
            }
            if (total + picked.size > MAX_TOTAL_BYTES) {
                attachmentError = context.getString(R.string.compose_attachment_total_too_large)
                continue
            }
            total += picked.size
            added += picked
        }
        if (added.isNotEmpty()) attachments = attachments + added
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
                if (accountId >= 0 &&
                    DraftSession.hasContent(to, subject, body)
                ) {
                    scope.launch {
                        // 退出时落库同样走决策（首存 INSERT / 续写 UPDATE），不再无条件 INSERT
                        saveDraftNow()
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

        // 发件账户条（P0：回复必须用原账户；新写可用当前账户并切换）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.settingRowHeight)
                .clickable(enabled = state.accounts.size > 1) { identityMenuOpen = true }
                .padding(horizontal = JmailTokens.gutterEdge),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                Icons.Filled.Person,
                contentDescription = null,
                tint = scheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
            Text(
                text = stringResource(R.string.compose_account),
                style = MaterialTheme.typography.labelMedium,
                color = scheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
            val selected = state.accounts.firstOrNull { it.id == accountId }
            val label = selected?.let { acc ->
                val name = acc.displayName?.takeIf { it.isNotBlank() }
                if (name != null) "$name <${acc.email}>" else acc.email
            } ?: stringResource(R.string.compose_identity_none)
            Text(
                text = label,
                style = MaterialTheme.typography.bodyMedium,
                color = if (accountId >= 0) scheme.onSurface else scheme.error,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            if (state.accounts.size > 1) {
                Box {
                    TextButton(onClick = { identityMenuOpen = true }) {
                        Text(
                            text = stringResource(R.string.compose_identity_switch),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                    DropdownMenu(expanded = identityMenuOpen, onDismissRequest = { identityMenuOpen = false }) {
                        state.accounts.forEach { acc ->
                            DropdownMenuItem(
                                text = {
                                    Text(
                                        text = acc.displayName?.takeIf { it.isNotBlank() }
                                            ?.let { "$it <${acc.email}>" } ?: acc.email,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                },
                                onClick = {
                                    accountId = acc.id
                                    identityMenuOpen = false
                                    scheduleDraft()
                                },
                            )
                        }
                    }
                }
            }
        }

        // 发件身份条（core listIdentities：账户内多身份；无身份记录时明示「账户默认身份」）
        var identityMenuOpen2 by remember { mutableStateOf(false) }
        val currentIdentity = identities.firstOrNull { it.id == identityId }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.settingRowHeight)
                .clickable(enabled = identities.size > 1) { identityMenuOpen2 = true }
                .padding(horizontal = JmailTokens.gutterEdge),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                Icons.Filled.AlternateEmail,
                contentDescription = null,
                tint = scheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
            Text(
                text = stringResource(R.string.compose_identity),
                style = MaterialTheme.typography.labelMedium,
                color = scheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
            val identityLabel = when {
                currentIdentity != null -> {
                    val name = currentIdentity.displayName?.takeIf { it.isNotBlank() }
                    val suffix = if (currentIdentity.isDefault) {
                        " · " + stringResource(R.string.compose_identity_default_badge)
                    } else {
                        ""
                    }
                    (if (name != null) "$name <${currentIdentity.email}>" else currentIdentity.email) + suffix
                }
                accountId >= 0 && identities.isEmpty() -> stringResource(R.string.compose_identity_fallback)
                else -> stringResource(R.string.compose_identity_none)
            }
            Text(
                text = identityLabel,
                style = MaterialTheme.typography.bodyMedium,
                color = scheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            if (identities.size > 1) {
                Box {
                    TextButton(onClick = { identityMenuOpen2 = true }) {
                        Text(
                            text = stringResource(R.string.compose_identity_switch),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                    DropdownMenu(expanded = identityMenuOpen2, onDismissRequest = { identityMenuOpen2 = false }) {
                        identities.forEach { identity ->
                            DropdownMenuItem(
                                text = {
                                    Text(
                                        text = (identity.displayName?.takeIf { it.isNotBlank() }
                                            ?.let { "$it <${identity.email}>" } ?: identity.email) +
                                            if (identity.isDefault) {
                                                " · " + stringResource(R.string.compose_identity_default_badge)
                                            } else {
                                                ""
                                            },
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                },
                                onClick = {
                                    identityId = identity.id
                                    identityMenuOpen2 = false
                                    scheduleDraft()
                                },
                            )
                        }
                    }
                }
            }
        }

        // 签名去向说明（R-20261211-021 ②）：core do_send_mail 会自动把身份签名拼到正文尾部
        // （`-- ` 分隔，已核对 lib.rs），因此这里**只提示不预填** —— 预填会变双签名。
        val sigSummary = SignaturePlan.summary(currentIdentity?.signatureText)
        if (sigSummary != null) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = JmailTokens.gutterEdge),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = if (SignaturePlan.CORE_AUTO_SIGNS) {
                        stringResource(R.string.compose_signature_auto, sigSummary.second)
                    } else {
                        stringResource(R.string.compose_signature_prepend, sigSummary.second)
                    },
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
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
            // R-034（HTML 撰写）：纯文本 / HTML 源码切换（最小可用，不做富文本工具栏）。
            // 切到 HTML 后正文框里就是 HTML 源码原样编辑；发送时 core 组
            // multipart/alternative（text/html + 去标签 text/plain 兜底）。
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs),
            ) {
                FilterChip(
                    selected = !bodyIsHtml,
                    onClick = {
                        if (bodyIsHtml) {
                            // HTML → 纯文本：留档 HTML 源码，正文换成去标签版本
                            // （避免把标签当正文发出去；切回 HTML 时再还原源码）
                            htmlSource = body
                            body = htmlToPlainFallback(body)
                            bodyIsHtml = false
                            scheduleDraft()
                        }
                    },
                    label = { Text(stringResource(R.string.compose_format_plain)) },
                )
                FilterChip(
                    selected = bodyIsHtml,
                    onClick = {
                        if (!bodyIsHtml) {
                            // 纯文本 → HTML：有留档源码就还原，否则把当前正文作为 HTML 起点
                            if (htmlSource.isNotBlank()) body = htmlSource
                            bodyIsHtml = true
                            scheduleDraft()
                        }
                    },
                    label = { Text(stringResource(R.string.compose_format_html)) },
                )
            }
            if (bodyIsHtml) {
                Text(
                    text = stringResource(R.string.compose_format_html_hint),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
            }
            OutlinedTextField(
                value = body,
                onValueChange = { body = it; scheduleDraft() },
                label = { Text(stringResource(R.string.compose_body_hint)) },
                minLines = 8,
                modifier = Modifier.fillMaxWidth(),
            )

            // 附件区（SAF 多选；发送走 sendMailWithAttachments）
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(onClick = { pickAttachments.launch(arrayOf("*/*")) }, enabled = !sending) {
                    Icon(
                        Icons.Filled.AttachFile,
                        contentDescription = null,
                        modifier = Modifier.size(JmailTokens.avatarSize / 2),
                    )
                    Spacer(Modifier.width(JmailTokens.spacingXs))
                    Text(
                        text = if (attachments.isEmpty()) {
                            stringResource(R.string.compose_attachment_add)
                        } else {
                            stringResource(R.string.compose_attachments_count, attachments.size)
                        },
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }
            if (attachments.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs)) {
                    attachments.forEachIndexed { index, att ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(JmailTokens.touchTargetMin),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = att.filename,
                                style = MaterialTheme.typography.bodySmall,
                                color = scheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Text(
                                text = formatSize(att.size),
                                style = MaterialTheme.typography.labelMedium,
                                color = scheme.onSurfaceVariant,
                            )
                            IconButton(onClick = {
                                attachments = attachments.filterIndexed { i, _ -> i != index }
                            }) {
                                Icon(
                                    Icons.Filled.Close,
                                    contentDescription = stringResource(R.string.compose_attachment_remove),
                                    tint = scheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
            // 大附件风险提示（R-20261211-021 ④，**不阻断**）：
            // core 不暴露服务器 SIZE 上限 → 用经验阈值 25MB + base64 膨胀口径估算投递体积，
            // 超阈值给橙字提示，发送按钮照常可用（用户自己决定）。
            if (attachments.isNotEmpty()) {
                val attachmentBytes = attachments.sumOf { it.size }
                if (AttachmentSizeAdvice.shouldWarn(attachmentBytes, body.toByteArray().size.toLong())) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            Icons.Filled.Warning,
                            contentDescription = null,
                            tint = scheme.tertiary,
                            modifier = Modifier.size(JmailTokens.avatarSize / 2),
                        )
                        Spacer(Modifier.width(JmailTokens.spacingXs))
                        Text(
                            text = stringResource(
                                R.string.compose_attachment_large_hint,
                                AttachmentSizeAdvice.humanSize(
                                    AttachmentSizeAdvice.estimateMessageBytes(
                                        attachmentBytes,
                                        body.toByteArray().size.toLong(),
                                    ),
                                ),
                            ),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.tertiary,
                        )
                    }
                }
            }
            attachmentError?.let { msg ->
                Text(
                    text = msg,
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.error,
                )
            }

            // 底部：定时发送（左）+ primary「发送」（右）（§5.5 结构）
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = JmailTokens.spacingLg)
                    .navigationBarsPadding(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // 定时发送：日期 → 时间 → core.scheduleSend（到点由 processOutbox 投递）
                TextButton(
                    onClick = {
                        val recipients = splitRecipients(to)
                        toErr = recipients.isEmpty() || recipients.any { !it.contains("@") }
                        if (toErr || accountId < 0) return@TextButton
                        val now = Calendar.getInstance()
                        DatePickerDialog(
                            context,
                            { _, year, month, day ->
                                TimePickerDialog(
                                    context,
                                    { _, hour, minute ->
                                        val target = Calendar.getInstance().apply {
                                            set(Calendar.YEAR, year)
                                            set(Calendar.MONTH, month)
                                            set(Calendar.DAY_OF_MONTH, day)
                                            set(Calendar.HOUR_OF_DAY, hour)
                                            set(Calendar.MINUTE, minute)
                                            set(Calendar.SECOND, 0)
                                            set(Calendar.MILLISECOND, 0)
                                        }
                                        if (target.timeInMillis <= System.currentTimeMillis()) {
                                            scope.launch { repo.notify(R.string.scheduled_in_past) }
                                            return@TimePickerDialog
                                        }
                                        sending = true
                                        draftJob?.cancel()
                                        scope.launch {
                                            val at = target.timeInMillis
                                            runCatching { repo.scheduleMail(buildComposeInput(), at) }
                                                .onSuccess { receipt ->
                                                    DiagLog.add(
                                                        "Compose",
                                                        "定时入队 outbox=${receipt.outboxId} at=$at",
                                                    )
                                                    repo.notify(
                                                        R.string.scheduled_done,
                                                        SimpleDateFormat("MM-dd HH:mm", Locale.getDefault())
                                                            .format(target.time),
                                                    )
                                                    onDone()
                                                }
                                                .onFailure { t ->
                                                    DiagLog.add("Compose", "定时失败 ${t.javaClass.simpleName}")
                                                    repo.notifyFailure(t)
                                                }
                                            sending = false
                                        }
                                    },
                                    now.get(Calendar.HOUR_OF_DAY),
                                    now.get(Calendar.MINUTE),
                                    true,
                                ).show()
                            },
                            now.get(Calendar.YEAR),
                            now.get(Calendar.MONTH),
                            now.get(Calendar.DAY_OF_MONTH),
                        ).show()
                    },
                    enabled = !sending && accountId >= 0,
                ) {
                    Text(stringResource(R.string.scheduled_pick))
                }
                Button(
                    onClick = {
                        val recipients = splitRecipients(to)
                        toErr = recipients.isEmpty() || recipients.any { !it.contains("@") }
                        if (toErr) return@Button
                        if (accountId < 0) {
                            attachmentError = null
                            scope.launch { repo.notify(R.string.compose_identity_none) }
                            return@Button
                        }
                        sending = true
                        draftJob?.cancel()
                        scope.launch {
                            val result = runCatching {
                                repo.sendMailWithAttachments(
                                    buildComposeInput(),
                                    attachments.map {
                                        MailAttachment(
                                            filename = it.filename,
                                            mimeType = it.mimeType,
                                            dataB64 = it.dataB64,
                                        )
                                    },
                                )
                            }
                            sending = false
                            result
                                .onSuccess { receipt ->
                                    DiagLog.add("Compose", "发送入队 outbox=${receipt.outboxId} state=${receipt.state}")
                                    repo.notify(R.string.compose_sent_toast)
                                    onDone()
                                }
                                .onFailure { t ->
                                    // 失败：事件总线浮出原文（snackbar），留在页面可重发
                                    DiagLog.add("Compose", "发送失败 ${t.javaClass.simpleName}: ${t.message}")
                                    repo.notifyFailure(t)
                                }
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

/**
 * R-034：HTML 源码 → 纯文本兜底（multipart/alternative 的 `text/plain` 部件）。
 *
 * 极简实现（不做完整 HTML 解析）：剥 `<style>`/`<script>` 整块 + 注释 → 标签
 * 换成换行/空格 → 解常用实体 → 压掉连续空行。目的是让不支持 HTML 的客户端
 * 读到人话，而不是一堆标签源码；HTML 客户端仍读到原始 HTML。
 */
internal fun htmlToPlainFallback(html: String): String {
    var s = html
    s = Regex("(?is)<(script|style|head)[^>]*>.*?</\\1>").replace(s, "")
    s = Regex("(?s)<!--.*?-->").replace(s, "")
    // 块级结束标签 → 换行，其余标签 → 删除（保留标签间的自然文本流）
    s = Regex("(?i)</(p|div|h[1-6]|li|tr|blockquote|pre)>").replace(s, "\n")
    s = Regex("(?i)<br\\s*/?>").replace(s, "\n")
    s = Regex("<[^>]+>").replace(s, "")
    s = s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
    // 每行去行尾空白；连续 3+ 换行压成 2 个（一段空行），首尾空白裁掉
    s = s.lines().joinToString("\n") { it.trimEnd() }
    s = Regex("\n{3,}").replace(s, "\n\n")
    return s.trim()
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

/** SAF Uri → 附件投影（文件名/类型/字节 → base64）；读失败返回 null 并记日志。 */
private fun readPicked(context: Context, uri: Uri): PickedAttachment? {
    return try {
        val resolver = context.contentResolver
        var name = "attachment"
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) cursor.getString(idx)?.takeIf { it.isNotBlank() }?.let { name = it }
            }
        }
        val bytes = resolver.openInputStream(uri)?.use { it.readBytes() }
            ?: throw IllegalStateException("openInputStream 返回 null")
        val mime = resolver.getType(uri) ?: "application/octet-stream"
        PickedAttachment(
            filename = name,
            mimeType = mime,
            size = bytes.size.toLong(),
            dataB64 = Base64.encodeToString(bytes, Base64.NO_WRAP),
        )
    } catch (t: Throwable) {
        Log.w("JmailCompose", "读取附件失败: ${t.javaClass.simpleName}: ${t.message}")
        DiagLog.add("Compose", "读取附件失败 ${t.javaClass.simpleName}")
        null
    }
}
