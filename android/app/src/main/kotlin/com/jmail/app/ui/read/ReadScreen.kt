package com.jmail.app.ui.read

import android.content.Intent
import android.net.Uri
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Forward
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.Reply
import androidx.compose.material.icons.automirrored.filled.ReplyAll
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.formatThreadTime
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalJmailDarkTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.jmail_api.MessageRecord
import uniffi.jmail_api.ThreadSummaryRecord
import uniffi.jmail_model.SpecialUse

/**
 * 阅读页（docs/10 §5.3 compact 形态）：
 * 顶部线程条 56dp（返回 + 「N 封 · 发件人」+ ‹ › 上下封切换 D5）→ 邮件卡堆叠 → 底部动作栏。
 * D5 上下封导航：‹ › 在**列表序列**内切换前后会话——保持本阅读页实例只换 threadId 数据，
 * 到头置灰（enabled=false）。列表序列 = 邮箱 Tab 当前已加载 threads（repo.state）。
 * 打开延迟 1s 整会话标记已读；删除/归档统一走撤销条模式（D1：反向 moveMessage，不弹确认卡）。
 */
@Composable
fun ReadScreen(
    threadId: Long,
    repo: MailRepository,
    onBack: () -> Unit,
    onReply: (replyToMessageId: Long, threadId: Long) -> Unit,
    onForward: (replyToMessageId: Long, threadId: Long) -> Unit,
) {
    // D5：本实例持有当前 threadId；‹ › 仅换数据不重建页面
    var currentThreadId by remember(threadId) { mutableStateOf(threadId) }
    val state by repo.state.collectAsState()
    val (prevId, nextId) = remember(state.threads, currentThreadId) {
        threadNeighbors(state.threads, currentThreadId)
    }

    Column(modifier = Modifier.fillMaxSize()) {
        // 顶部线程条 56dp（mobile.topBarHeight）：返回 / 标题 / ‹ ›（D5）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.topBarHeight)
                .padding(horizontal = JmailTokens.spacingXs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.cd_back))
            }
            val head by rememberThreadHead(repo, currentThreadId)
            Text(
                text = head ?: stringResource(R.string.read_loading),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { prevId?.let { currentThreadId = it } }, enabled = prevId != null) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                    contentDescription = stringResource(R.string.cd_read_prev),
                )
            }
            IconButton(onClick = { nextId?.let { currentThreadId = it } }, enabled = nextId != null) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    contentDescription = stringResource(R.string.cd_read_next),
                )
            }
        }

        ReadThreadContent(
            threadId = currentThreadId,
            repo = repo,
            modifier = Modifier.weight(1f),
            onEmpty = onBack,
            onReply = onReply,
            onForward = onForward,
        )
    }
}

/** D5 邻居：列表序列内 ‹=上一条（idx-1，更新）/ ›=下一条（idx+1，更旧）；越界 null（置灰）。 */
internal fun threadNeighbors(
    threads: List<ThreadSummaryRecord>,
    threadId: Long,
): Pair<Long?, Long?> {
    val idx = threads.indexOfFirst { it.threadId == threadId }
    if (idx < 0) return null to null
    return threads.getOrNull(idx - 1)?.threadId to threads.getOrNull(idx + 1)?.threadId
}

/** 线程条标题（会话首封发件人）：独立小拉取避免与正文加载互锁。 */
@Composable
private fun rememberThreadHead(repo: MailRepository, threadId: Long): androidx.compose.runtime.State<String?> {
    val head = remember(threadId) { mutableStateOf<String?>(null) }
    LaunchedEffect(threadId) {
        val first = runCatching { repo.threadMessages(threadId) }.getOrNull()?.firstOrNull()
        head.value = first?.fromText
    }
    return head
}

/**
 * 阅读窗格本体（compact 推栈与 expanded 右窗格共用，docs/10 §3「三栏是同一组页面的三种摆放」）：
 * 邮件卡堆叠（最新在下）+ 底部动作栏 56dp 纯图标（B5）。
 * 单封动作 D3：邮件卡头 [⋯] —— 回复此封/转发此封/星标/标未读/删除此封/查看原始（纯文本 dialog）。
 */
@Composable
fun ReadThreadContent(
    threadId: Long,
    repo: MailRepository,
    modifier: Modifier = Modifier,
    onEmpty: () -> Unit = {},
    onReply: (replyToMessageId: Long, threadId: Long) -> Unit = { _, _ -> },
    onForward: (replyToMessageId: Long, threadId: Long) -> Unit = { _, _ -> },
) {
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var messages by remember(threadId) { mutableStateOf<List<MessageRecord>?>(null) }
    var rawFor by remember { mutableStateOf<MessageRecord?>(null) }
    var menuOpen by remember { mutableStateOf(false) }
    // 动作栏作用对象 = 会话最新一封（桌面同语义）
    val last = messages?.lastOrNull()

    // 拉会话内邮件（时间正序，排除 orphaned 由 core 保证）
    LaunchedEffect(threadId) {
        messages = runCatching { repo.threadMessages(threadId) }.getOrNull()
    }
    // 打开延迟 1s 滚动稳定后整会话标记已读（§5.3 口径）
    LaunchedEffect(threadId, messages) {
        val list = messages ?: return@LaunchedEffect
        delay(1000)
        list.forEach { m ->
            if (m.flags and MailRepository.FLAG_SEEN == 0L) {
                repo.markSeen(m.id, m.flags)
            }
        }
    }

    Column(modifier = modifier.fillMaxSize()) {
        val list = messages
        when {
            list == null -> {
                Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(modifier = Modifier.size(24.dp), strokeWidth = 2.dp, color = scheme.primary)
                }
            }
            list.isEmpty() -> {
                // 会话已被删空（单封删除后）：回退列表（保持阅读页实例口径下会话不存在）
                LaunchedEffect(Unit) { onEmpty() }
                Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                    Text(
                        text = stringResource(R.string.read_no_messages),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            else -> {
                LazyColumn(
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
                ) {
                    items(list, key = { it.id }) { m ->
                        MessageCard(
                            record = m,
                            dark = LocalJmailDarkTheme.current,
                            onReply = { onReply(m.id, threadId) },
                            onForward = { onForward(m.id, threadId) },
                            onStar = {
                                scope.launch {
                                    val next = if (m.flags and MailRepository.FLAG_FLAGGED != 0L) {
                                        m.flags and MailRepository.FLAG_FLAGGED.inv()
                                    } else {
                                        m.flags or MailRepository.FLAG_FLAGGED
                                    }
                                    repo.setMessageFlags(m.id, next)
                                }
                            },
                            onUnread = {
                                scope.launch {
                                    repo.setMessageFlags(m.id, m.flags and MailRepository.FLAG_SEEN.inv())
                                }
                            },
                            onDelete = {
                                scope.launch {
                                    // 删除此封 → 垃圾夹 + 撤销条（D1 统一撤销模式，反向 moveMessage）
                                    val ok = repo.moveSingleMessage(
                                        m.id, m.folderId, SpecialUse.TRASH, R.string.undo_deleted,
                                    )
                                    if (ok) {
                                        val remain = runCatching { repo.threadMessages(threadId) }.getOrNull()
                                        messages = remain
                                        if (remain == null || remain.isEmpty()) onEmpty()
                                    }
                                }
                            },
                            onRaw = { rawFor = m },
                        )
                    }
                    item(key = "tail_pad") { Spacer(Modifier.height(JmailTokens.spacingLg)) }
                }
            }
        }

        // 底部动作栏 56dp（mobile.actionBarHeight）：纯图标五槽（B5）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding() // 避让系统手势条（docs/10 §13 风险 7）
                .height(JmailTokens.actionBarHeight)
                .padding(horizontal = JmailTokens.gutterEdge),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            if (last != null) {
                IconButton(onClick = { onReply(last.id, threadId) }) {
                    Icon(Icons.AutoMirrored.Filled.Reply, contentDescription = stringResource(R.string.action_reply))
                }
                IconButton(onClick = { onReply(last.id, threadId) }) {
                    Icon(Icons.AutoMirrored.Filled.ReplyAll, contentDescription = stringResource(R.string.action_reply_all))
                }
                IconButton(onClick = { onForward(last.id, threadId) }) {
                    Icon(Icons.AutoMirrored.Filled.Forward, contentDescription = stringResource(R.string.action_forward))
                }
                IconButton(onClick = {
                    scope.launch {
                        // 整会话归档 → 撤销条 + 回列表（D1 撤销模式）
                        if (repo.moveThreads(listOf(threadId), SpecialUse.ARCHIVE, R.string.undo_archived)) {
                            onEmpty()
                        }
                    }
                }) {
                    Icon(Icons.Filled.Archive, contentDescription = stringResource(R.string.action_archive))
                }
                Box {
                    IconButton(onClick = { menuOpen = true }) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.action_more))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.read_menu_star)) },
                            onClick = {
                                menuOpen = false
                                val target = last
                                if (target != null) {
                                    scope.launch {
                                        val next = if (target.flags and MailRepository.FLAG_FLAGGED != 0L) {
                                            target.flags and MailRepository.FLAG_FLAGGED.inv()
                                        } else {
                                            target.flags or MailRepository.FLAG_FLAGGED
                                        }
                                        repo.setMessageFlags(target.id, next)
                                    }
                                }
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.read_menu_unread)) },
                            onClick = {
                                menuOpen = false
                                val target = last
                                if (target != null) {
                                    scope.launch {
                                        repo.setMessageFlags(target.id, target.flags and MailRepository.FLAG_SEEN.inv())
                                    }
                                }
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.read_menu_delete)) },
                            onClick = {
                                menuOpen = false
                                // 整会话删除 → 撤销条（D1：不再弹确认卡）
                                scope.launch {
                                    if (repo.moveThreads(listOf(threadId), SpecialUse.TRASH, R.string.undo_deleted)) {
                                        onEmpty()
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }
    }

    // 查看原始（D3）：正文原文 dialog，纯文本
    rawFor?.let { m ->
        AlertDialog(
            onDismissRequest = { rawFor = null },
            title = { Text(stringResource(R.string.raw_dialog_title)) },
            text = {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    Text(
                        text = stringResource(R.string.raw_dialog_from, m.fromText),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                    Text(
                        text = stringResource(R.string.raw_dialog_to, m.recipients),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                    m.subject?.takeIf { it.isNotBlank() }?.let {
                        Text(
                            text = it,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            color = scheme.onSurface,
                        )
                    }
                    Text(
                        text = formatThreadTime(m.sentAt ?: m.receivedAt),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    HorizontalDivider(color = scheme.outlineVariant)
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Text(
                        text = buildString {
                            if (m.pgpLocked) append("[加密邮件 · 需口令解锁]\n")
                            append(m.pgpBodyText?.takeIf { it.isNotBlank() } ?: m.bodyText)
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = scheme.onSurface,
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = { rawFor = null }) {
                    Text(stringResource(R.string.dialog_confirm))
                }
            },
        )
    }
}

/**
 * 邮件卡：发件人 600 + 时间 xs 灰 + 头部 [⋯] 单封菜单（D3）+ 正文
 * （safeHtml WebView 五禁 / 纯文本 Text）。
 */
@Composable
private fun MessageCard(
    record: MessageRecord,
    dark: Boolean,
    onReply: () -> Unit,
    onForward: () -> Unit,
    onStar: () -> Unit,
    onUnread: () -> Unit,
    onDelete: () -> Unit,
    onRaw: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val context = LocalContext.current
    var menuOpen by remember { mutableStateOf(false) }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(JmailTokens.radiusLg),
        colors = CardDefaults.cardColors(containerColor = scheme.surface),
    ) {
        Column(modifier = Modifier.padding(JmailTokens.spacingLg)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = record.fromText,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.SemiBold, // 发件人 600
                    color = scheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(JmailTokens.spacingSm))
                Text(
                    text = formatThreadTime(record.sentAt ?: record.receivedAt),
                    style = MaterialTheme.typography.labelMedium, // xs 灰
                    color = scheme.onSurfaceVariant,
                )
                // D3 单封菜单 [⋯]
                Box {
                    IconButton(onClick = { menuOpen = true }) {
                        Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.action_more))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_reply)) },
                            onClick = {
                                menuOpen = false
                                onReply()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_forward)) },
                            onClick = {
                                menuOpen = false
                                onForward()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_star)) },
                            onClick = {
                                menuOpen = false
                                onStar()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_unread)) },
                            onClick = {
                                menuOpen = false
                                onUnread()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_delete)) },
                            onClick = {
                                menuOpen = false
                                onDelete()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.msg_menu_raw)) },
                            onClick = {
                                menuOpen = false
                                onRaw()
                            },
                        )
                    }
                }
            }
            val subj = record.subject
            if (!subj.isNullOrBlank()) {
                Text(
                    text = subj,
                    style = MaterialTheme.typography.labelLarge,
                    color = scheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.height(JmailTokens.spacingSm))
            val html = record.safeHtml
            if (!html.isNullOrBlank()) {
                // 净化 HTML：WebView 五禁 + loadDataWithBaseURL（https 本地源，不落临时文件）
                // 主题色变量随 tokens colorScheme 注入（docs/10 §7-4）；外链拦截系统浏览器（C5）。
                AndroidView(
                    modifier = Modifier.fillMaxWidth().height(360.dp),
                    factory = { ctx ->
                        WebView(ctx).apply {
                            settings.javaScriptEnabled = false // 五禁 1
                            settings.allowFileAccess = false // 五禁 2
                            settings.allowContentAccess = false // 五禁 3
                            settings.domStorageEnabled = false // 五禁 4
                            settings.mediaPlaybackRequiresUserGesture = true // 五禁 5
                            settings.blockNetworkImage = false
                            webViewClient = object : WebViewClient() {
                                override fun shouldOverrideUrlLoading(
                                    view: WebView?,
                                    request: WebResourceRequest?,
                                ): Boolean {
                                    val url = request?.url ?: return true
                                    if (url.scheme == "http" || url.scheme == "https") {
                                        // 外链接管：系统浏览器打开（确认卡 W6 波补齐，内测直开登记）
                                        context.startActivity(Intent(Intent.ACTION_VIEW, url))
                                    }
                                    return true // 应用内 WebView 一律不加载外链
                                }
                            }
                        }
                    },
                    update = { web ->
                        web.loadDataWithBaseURL(
                            "https://appassets.androidplatform.net/",
                            wrapSanitizedHtml(html, dark, scheme.background, scheme.onSurface, scheme.primary),
                            "text/html",
                            "utf-8",
                            null,
                        )
                    },
                )
            } else {
                // 纯文本正文（pgp 解锁态内测提示于正文前缀）
                Text(
                    text = buildString {
                        if (record.pgpLocked) append("[加密邮件 · 需口令解锁]\n")
                        append(record.pgpBodyText?.takeIf { it.isNotBlank() } ?: record.bodyText)
                    },
                    style = MaterialTheme.typography.bodyLarge.copy(
                        fontSize = JmailTokens.readerBodySize, // 16sp 阅读正文基准
                        lineHeight = JmailTokens.readerBodySize.times(1.6f), // 行距 1.6
                    ),
                    color = scheme.onSurface,
                )
            }
        }
    }
}

/**
 * 净化 HTML 主题注入包装（docs/10 §7-4：正文注入主题色变量，浅/暗两套与 tokens 同源；
 * 色值一律取 colorScheme（tokens.json 派生），零新色值）。
 */
private fun wrapSanitizedHtml(
    html: String,
    dark: Boolean,
    bg: androidx.compose.ui.graphics.Color,
    text: androidx.compose.ui.graphics.Color,
    link: androidx.compose.ui.graphics.Color,
): String {
    fun hex(c: androidx.compose.ui.graphics.Color): String =
        "#" + Integer.toHexString(c.toArgb()).padStart(8, '0').substring(2).uppercase()
    // 暗色外链色 dark.primary 由 colorScheme 承载（red line：暗色链接随主题槽位）
    @Suppress("UNUSED_VARIABLE") val themeNote: String = if (dark) "dark" else "light"
    return buildString {
        append("<html><head><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">")
        append("<style>body{background:").append(hex(bg))
        append(";color:").append(hex(text))
        append(";font-size:16px;line-height:1.6;margin:0;padding:12px}")
        append("a{color:").append(hex(link)).append("}")
        append("img{max-width:100%}</style></head><body>")
        append(html)
        append("</body></html>")
    }
}
