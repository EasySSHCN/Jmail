package com.jmail.app.ui.mail

import android.content.Context
import android.os.Vibrator
import android.os.VibrationEffect
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddCircle
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.filled.WifiOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.ConnectivityObserver
import com.jmail.app.data.CoreRuntime
import com.jmail.app.data.CoreError
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.JmailEmptyKind
import com.jmail.app.ui.components.JmailEmptyState
import com.jmail.app.ui.components.JmailLabelPickerDialog
import com.jmail.app.ui.components.JmailSnoozeDialog
import com.jmail.app.ui.components.JmailThreadRow
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalJmailDarkTheme
import kotlinx.coroutines.launch
import uniffi.jmail_api.ConflictRecord
import uniffi.jmail_api.KeepSide
import uniffi.jmail_api.ThreadSummaryRecord
import uniffi.jmail_model.SpecialUse

/** 手势/空态语义色：tokens success/warning（tokens.json 权威值，Compose 槽位无对应组，按主题取值）。 */
@Composable
internal fun jmailSuccessColor() =
    if (LocalJmailDarkTheme.current) JmailTokens.DarkSuccess else JmailTokens.LightSuccess

@Composable
internal fun jmailWarningColor() =
    if (LocalJmailDarkTheme.current) JmailTokens.DarkWarning else JmailTokens.LightWarning

/** 长按多选震动 10ms（docs/10 §5.1 / §8-5）。 */
internal fun vibrateTick(context: Context) {
    runCatching {
        val vibrator = context.getSystemService(Vibrator::class.java) ?: return
        vibrator.vibrate(VibrationEffect.createOneShot(10, VibrationEffect.DEFAULT_AMPLITUDE))
    }
}

/**
 * 邮箱 Tab 页（docs/10 §2.1/§4，开发阶段 开发阶段 真数据 + 开发阶段 交互波）：
 * 顶栏 56dp（expanded 时右上角撰写按钮替代 FAB，A2）→ 离线芯片（§5.7）→ 同步芯片行
 * → PullToRefreshBox 下拉刷新（syncAccount，进度走芯片行）→ 会话列表。
 *
 * 开发阶段 手势四件套（§5.1）：行左滑=归档（success 绿底白图标）/右滑=删除（danger 红底白图标）
 * ——两动作均走撤销条（§5.6，反向 moveMessage）；combinedClickable 长按 → 多选模式（震动 10ms）；
 * 「列表手势」关闭时长按 = 等价动作菜单（无障碍冗余）。多选点击切换选中（jmailSelectedRow 视觉）。
 *
 * 形态：compact 单栏 / medium 双栏（列表 320dp + 阅读窗格占位）/ expanded 仅列表窗格
 * （三栏组装在 JmailApp：左树 220dp 常驻 + 本窗格 + 阅读窗格，A2 无底部导航）。
 */
@Composable
fun MailboxScreen(
    isMedium: Boolean,
    openDrawer: () -> Unit,
    repo: MailRepository,
    onOpenWizard: () -> Unit,
    onOpenThread: (Long) -> Unit,
    onOpenSearch: () -> Unit,
    isExpanded: Boolean = false,
    onCompose: () -> Unit = {},
    gesturesEnabled: Boolean = true,
    multiSelect: Boolean = false,
    selectedIds: Set<Long> = emptySet(),
    onToggleSelect: (Long) -> Unit = {},
    onEnterMultiSelect: () -> Unit = {},
    focusedId: Long? = null,
    onFocus: (Long) -> Unit = {},
    /** 用户显式刷新/重试同步前的回调（expanded 三栏用它清右阅读窗格，防旧详情残留）。 */
    onUserRefresh: () -> Unit = {},
) {
    val state by repo.state.collectAsState()
    val coreReady by CoreRuntime.core.collectAsState()
    val initErr by CoreRuntime.initError.collectAsState()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    // 启动初始化 core → 拉账户/文件夹/线程首页（幂等；失败由错误卡重试触发）
    LaunchedEffect(Unit) {
        if (CoreRuntime.initialize(context)) {
            runCatching { repo.refreshAll() }
        }
    }

    // 离线态观察（§5.7：ConnectivityManager 回调；DisposableEffect 配对注销）
    val connectivity = remember { ConnectivityObserver(context) }
    DisposableEffect(Unit) {
        onDispose { connectivity.dispose() }
    }
    val online by connectivity.online.collectAsState()

    val content: @Composable () -> Unit = {
        when {
            // ① 初始化失败：错误卡 + 重试（降级态，不白屏）
            coreReady == null -> {
                CoreErrorCard(
                    title = initErr?.let { stringResource(it.titleRes) } ?: stringResource(R.string.err_generic),
                    detail = initErr?.detail ?: "",
                    onRetry = {
                        scope.launch {
                            if (CoreRuntime.initialize(context)) runCatching { repo.refreshAll() }
                        }
                    },
                )
            }
            // ② 无账户：空态体系 设计项（品牌灰阶 + primary 引导按钮）
            state.accounts.isEmpty() -> {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    JmailEmptyState(kind = JmailEmptyKind.NO_ACCOUNT, onPrimary = onOpenWizard)
                }
            }
            // ③/④ 正常列表（离线芯片 + 冲突提示 + 同步芯片 + 下拉刷新）
            else -> Column(modifier = Modifier.fillMaxSize()) {
                if (!online) OfflineChipRow()
                ConflictsBanner(repo = repo)
                SyncChipRow(repo = repo, onRetry = onUserRefresh)
                PullToRefreshBox(
                    isRefreshing = state.sync is MailRepository.SyncUiState.Syncing,
                    onRefresh = {
                        onUserRefresh()
                        repo.syncNow()
                    }, // 下拉刷新当前文件夹 = syncAccount（进度走芯片行）
                    modifier = Modifier.fillMaxSize(),
                ) {
                    ThreadList(
                        repo = repo,
                        threads = state.threads,
                        loading = state.loadingThreads,
                        hasMore = state.hasMore,
                        focusedId = focusedId,
                        multiSelect = multiSelect,
                        selectedIds = selectedIds,
                        gesturesEnabled = gesturesEnabled,
                        online = online,
                        onSelectThread = { id ->
                            if (multiSelect) onToggleSelect(id) else { onFocus(id); onOpenThread(id) }
                        },
                        onToggleSelect = onToggleSelect,
                        onEnterMultiSelect = onEnterMultiSelect,
                        onRetrySync = onUserRefresh,
                    )
                }
            }
        }
    }

    val listPane: @Composable () -> Unit = {
        Column(modifier = Modifier.fillMaxSize()) {
            MailboxTopBar(
                onOpenDrawer = openDrawer,
                onOpenSearch = onOpenSearch,
                repo = repo,
                canMarkAllRead = state.currentFolderId != null,
                showComposeButton = isExpanded, // expanded：FAB 退役 → 顶部撰写按钮（A2）
                onCompose = onCompose,
                onSyncNow = onUserRefresh,
            )
            content()
        }
    }

    when {
        // expanded：仅列表窗格（三栏组装在 JmailApp）
        isExpanded -> listPane()
        // medium 双栏：320dp 列表 + 阅读窗格占位（§3，UC-13）
        isMedium -> Row(modifier = Modifier.fillMaxSize()) {
            Box(modifier = Modifier.width(JmailTokens.threadListWidth).fillMaxHeight()) {
                listPane()
            }
            ReadPanePlaceholder(modifier = Modifier.weight(1f))
        }
        // compact 单栏
        else -> listPane()
    }
}

/** ① core 初始化失败错误卡（品牌灰阶 + danger 语义图标 + 重试 primary 按钮）。 */
@Composable
private fun CoreErrorCard(title: String, detail: String, onRetry: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Box(modifier = Modifier.fillMaxSize().padding(JmailTokens.gutterEdge), contentAlignment = Alignment.Center) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
        ) {
            Icon(
                Icons.Filled.ErrorOutline,
                contentDescription = null,
                tint = scheme.error,
                modifier = Modifier.size(48.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                color = scheme.onSurface,
            )
            Text(
                text = detail,
                style = MaterialTheme.typography.labelMedium, // xs 灰：原文摘要
                color = scheme.onSurfaceVariant,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(JmailTokens.spacingSm))
            Button(onClick = onRetry) {
                Text(stringResource(R.string.core_error_card_retry))
            }
        }
    }
}

/** 离线横幅芯片（§5.7：顶栏下 warning 常驻「离线 · 邮件缓存可读」，三语）。 */
@Composable
private fun OfflineChipRow() {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.syncChipHeight)
            .padding(horizontal = JmailTokens.spacingLg),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
    ) {
        Icon(
            Icons.Filled.WifiOff,
            contentDescription = null,
            tint = jmailWarningColor(),
            modifier = Modifier.size(14.dp),
        )
        Text(
            text = stringResource(R.string.offline_banner),
            style = MaterialTheme.typography.labelMedium, // xs
            color = jmailWarningColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** 顶栏 56dp：☰ 开抽屉 + 标题（当前位置）+ 搜索 + ⋯ 菜单（立即同步/全部已读）。 */
@Composable
private fun MailboxTopBar(
    onOpenDrawer: () -> Unit,
    onOpenSearch: () -> Unit,
    repo: MailRepository,
    canMarkAllRead: Boolean,
    showComposeButton: Boolean = false,
    onCompose: () -> Unit = {},
    onSyncNow: () -> Unit = {},
) {
    val state by repo.state.collectAsState()
    val scope = rememberCoroutineScope()
    var menuOpen by remember { mutableStateOf(false) }
    val title = state.currentFolderId
        ?.let { fid -> state.folders.firstOrNull { it.id == fid }?.displayName }
        ?: stringResource(R.string.mailbox_title)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.topBarHeight)
            .background(MaterialTheme.colorScheme.surface)
            .padding(horizontal = JmailTokens.spacingXs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onOpenDrawer) {
            Icon(Icons.Filled.Menu, contentDescription = stringResource(R.string.cd_open_drawer))
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (showComposeButton) {
            // expanded 顶部撰写按钮（FAB 退役，A2）
            IconButton(onClick = onCompose) {
                Icon(Icons.Filled.AddCircle, contentDescription = stringResource(R.string.cd_compose))
            }
        }
        IconButton(onClick = onOpenSearch) {
            Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.cd_search))
        }
        IconButton(onClick = { menuOpen = true }) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.cd_more))
        }
        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.menu_sync_now)) },
                leadingIcon = { Icon(Icons.Filled.Refresh, contentDescription = null) },
                onClick = {
                    menuOpen = false
                    onSyncNow()
                    repo.syncNow()
                },
            )
            if (canMarkAllRead) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.menu_mark_all_read)) },
                    onClick = {
                        menuOpen = false
                        val fid = state.currentFolderId
                        if (fid != null) scope.launch { repo.markFolderRead(fid) }
                    },
                )
            }
        }
    }
}

/**
 * 同步芯片行 20dp（mobile.syncChipHeight，docs/10 §4 #12）：
 * Syncing = 旋转圆环 + 账户/文件夹 detail；Failed = warning 芯片点击重试；Idle/Success 短暂态。
 */
@Composable
internal fun SyncChipRow(repo: MailRepository, onRetry: () -> Unit = {}) {
    val state by repo.state.collectAsState()
    val scope = rememberCoroutineScope()
    when (val sync = state.sync) {
        is MailRepository.SyncUiState.Idle -> return
        is MailRepository.SyncUiState.Success -> return
        is MailRepository.SyncUiState.Syncing -> {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(JmailTokens.syncChipHeight)
                    .padding(horizontal = JmailTokens.spacingLg),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
            ) {
                CircularProgressIndicator(
                    modifier = Modifier.size(JmailTokens.syncChipHeight), // 圆环与芯片行同高
                    strokeWidth = 2.dp,
                    color = MaterialTheme.colorScheme.primary,
                )
                Text(
                    text = sync.detail.ifEmpty { stringResource(R.string.sync_in_progress) },
                    style = MaterialTheme.typography.labelMedium, // xs 12
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        is MailRepository.SyncUiState.Failed -> {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(JmailTokens.syncChipHeight)
                    .padding(horizontal = JmailTokens.spacingLg)
                    .clickable {
                        onRetry()
                        repo.syncNow()
                    },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
            ) {
                Text(
                    text = stringResource(R.string.sync_failed_chip),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.error, // warning 芯片（失败常驻点击重试，§4 #12）
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * 同步冲突提示卡（core `listConflicts` / `resolveConflict`）：离线操作的 sync_op 回放失败时
 * 进入冲突队列，列表顶部给一行可见提示 + 明细对话框（逐条「保本地 / 保远端」）。
 * 无冲突时不占位（零噪声）。
 */
@Composable
private fun ConflictsBanner(repo: MailRepository) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    var conflicts by remember { mutableStateOf<List<ConflictRecord>>(emptyList()) }
    var dialogOpen by remember { mutableStateOf(false) }
    var busyOp by remember { mutableStateOf(-1L) }

    suspend fun reload() {
        conflicts = repo.conflicts()
        if (conflicts.isEmpty()) dialogOpen = false
    }

    LaunchedEffect(Unit) { reload() }

    if (conflicts.isEmpty()) return

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.syncChipHeight)
            .padding(horizontal = JmailTokens.spacingLg)
            .clickable { dialogOpen = true },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
    ) {
        Icon(
            Icons.Filled.Warning,
            contentDescription = null,
            tint = scheme.error,
            modifier = Modifier.size(14.dp),
        )
        Text(
            text = stringResource(R.string.conflicts_banner, conflicts.size),
            style = MaterialTheme.typography.labelMedium,
            color = scheme.error,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }

    if (dialogOpen) {
        AlertDialog(
            onDismissRequest = { dialogOpen = false },
            title = { Text(stringResource(R.string.conflicts_title)) },
            text = {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    conflicts.forEach { conflict ->
                        Column(modifier = Modifier.padding(vertical = JmailTokens.spacingXs)) {
                            Text(
                                text = stringResource(R.string.conflicts_op, conflict.opType) +
                                    " · #${conflict.opId} · ${conflict.attempts}×",
                                style = MaterialTheme.typography.labelLarge,
                                color = scheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = conflict.payloadJson,
                                style = MaterialTheme.typography.labelMedium,
                                color = scheme.onSurfaceVariant,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                                TextButton(
                                    enabled = busyOp != conflict.opId,
                                    onClick = {
                                        busyOp = conflict.opId
                                        scope.launch {
                                            repo.resolveConflict(conflict.opId, KeepSide.LOCAL)
                                            reload()
                                            busyOp = -1L
                                        }
                                    },
                                ) {
                                    Text(stringResource(R.string.conflicts_keep_local))
                                }
                                TextButton(
                                    enabled = busyOp != conflict.opId,
                                    onClick = {
                                        busyOp = conflict.opId
                                        scope.launch {
                                            repo.resolveConflict(conflict.opId, KeepSide.REMOTE)
                                            reload()
                                            busyOp = -1L
                                        }
                                    },
                                ) {
                                    Text(stringResource(R.string.conflicts_keep_remote))
                                }
                            }
                        }
                        HorizontalDivider(color = scheme.outlineVariant)
                    }
                }
            },
            confirmButton = {},
            dismissButton = {
                TextButton(onClick = { dialogOpen = false }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }
}

/**
 * 会话列表：无限滚动（hasMore 且尾部 item 组合即加载下一页）+ 文件夹空态/无网络空态（设计项）。
 * 行渲染复用 JmailThreadRow（Mailbox/Search 共用）；手势四件套挂载。
 */
@Composable
private fun ThreadList(
    repo: MailRepository,
    threads: List<ThreadSummaryRecord>,
    loading: Boolean,
    hasMore: Boolean,
    focusedId: Long?,
    multiSelect: Boolean,
    selectedIds: Set<Long>,
    gesturesEnabled: Boolean,
    online: Boolean,
    onSelectThread: (Long) -> Unit,
    onToggleSelect: (Long) -> Unit,
    onEnterMultiSelect: () -> Unit,
    onRetrySync: () -> Unit = {},
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    LazyColumn(modifier = Modifier.fillMaxSize()) {
        itemsIndexed(threads, key = { _, it -> it.threadId }) { index, thread ->
            val id = thread.threadId
            // 相关改进 ②：手势开/关**同一个行组件**——长按一律先出菜单，菜单里含「多选」，
            // 于是「标签」「稍后」在手势开启（默认配置）下也可达；手势滑动仍是快捷路径，不丢。
            ThreadMailRow(
                thread = thread,
                avatarIndex = index,
                selected = multiSelect && id in selectedIds,
                focused = !multiSelect && id == focusedId,
                repo = repo,
                gesturesEnabled = gesturesEnabled,
                onClick = { onSelectThread(id) },
                onMultiSelect = {
                    vibrateTick(context)
                    onEnterMultiSelect()
                    if (id !in selectedIds) onToggleSelect(id)
                },
            )
        }
        if (threads.isEmpty() && !loading) {
            item(key = "empty_state") {
                Box(
                    modifier = Modifier.fillMaxWidth().padding(JmailTokens.spacingXl),
                    contentAlignment = Alignment.Center,
                ) {
                    if (!online) {
                        // 无网络空态（设计项）：重试按钮 = 重新同步
                        JmailEmptyState(
                            kind = JmailEmptyKind.NO_NETWORK,
                            onPrimary = {
                                onRetrySync()
                                repo.syncNow()
                            },
                        )
                    } else {
                        // 文件夹空态（设计项）
                        JmailEmptyState(kind = JmailEmptyKind.FOLDER)
                    }
                }
            }
        }
        if (loading) {
            item(key = "loading") {
                Box(
                    modifier = Modifier.fillMaxWidth().height(JmailTokens.touchTargetMin),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(20.dp),
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        } else if (hasMore) {
            item(key = "load_more") {
                // 尾 item 组合即触发加载下一页（无限滚动，brief B 分页 cursor 口径）
                LaunchedEffect(threads.size) {
                    scope.launch { repo.loadMoreThreads() }
                }
                Spacer(Modifier.height(JmailTokens.spacingLg))
            }
        }
    }
}

/**
 * 手势行（docs/10 §5.1）：SwipeToDismissBox 左滑（EndToStart）= 归档 success 绿底白图标；
 * 右滑（StartToEnd）= 删除 danger 红底白图标。confirmValueChange 恒回弹（false）——
 * 动作即执行 + 撤销条弹出 + 列表刷新移除该行；失败（如离线）行自动回弹不悬挂。
 * 边缘起算：行内容自带 gutterEdge 24dp（B3 回退口径「仅 24px 内侧起算」）。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SwipeMailRow(
    thread: ThreadSummaryRecord,
    avatarIndex: Int,
    selected: Boolean,
    focused: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    onArchive: () -> Unit,
    onDelete: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val dismissState = rememberSwipeToDismissBoxState(
        confirmValueChange = { value ->
            when (value) {
                // 左滑（EndToStart）= 归档（success 绿底白图标）
                SwipeToDismissBoxValue.EndToStart -> {
                    scope.launch { onArchive() }
                    false // 回弹视觉：成功后列表刷新移除行；失败（如离线）自动回弹不悬挂
                }
                // 右滑（StartToEnd）= 删除（danger 红底白图标）
                SwipeToDismissBoxValue.StartToEnd -> {
                    scope.launch { onDelete() }
                    false
                }
                SwipeToDismissBoxValue.Settled -> false
            }
        },
    )
    SwipeToDismissBox(
        state = dismissState,
        backgroundContent = {
            val scheme = MaterialTheme.colorScheme
            val (bg, icon, alignment) = when (dismissState.targetValue) {
                SwipeToDismissBoxValue.EndToStart ->
                    Triple(jmailSuccessColor(), Icons.Filled.Archive, Alignment.CenterEnd)
                SwipeToDismissBoxValue.StartToEnd ->
                    Triple(scheme.error, Icons.Filled.Delete, Alignment.CenterStart)
                SwipeToDismissBoxValue.Settled ->
                    Triple(Color.Transparent, null, Alignment.Center)
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(bg)
                    .padding(horizontal = JmailTokens.gutterEdge),
                contentAlignment = alignment,
            ) {
                if (icon != null) {
                    Icon(icon, contentDescription = null, tint = scheme.surface) // 白图标（surface 槽）
                }
            }
        },
        enableDismissFromStartToEnd = true,
        enableDismissFromEndToStart = true,
    ) {
        JmailThreadRow(
            thread = thread,
            avatarIndex = avatarIndex,
            selected = selected || focused,
            onClick = onClick,
            onLongClick = onLongClick,
        )
    }
}

/**
 * 列表行统一组件（相关改进 ②）：手势开 → 滑动快捷 + 长按菜单；手势关 → 仅长按菜单。
 *
 * **为什么改**：原实现二选一 —— 手势开时长按直接进多选（吞掉菜单），于是「标签」「稍后处理」
 * 在**默认配置（手势开）下完全不可达**，只有手动去设置里关掉手势才能碰到，等于把两个功能藏起来。
 * 现在长按一律先出菜单（菜单里含「多选」项作为进入批量选择的入口），滑动快捷路径保持不变；
 * 无障碍冗余（§5.1「每个滑动手势都有等价菜单项」）也因此真正成立。
 */
@Composable
private fun ThreadMailRow(
    thread: ThreadSummaryRecord,
    avatarIndex: Int,
    selected: Boolean,
    focused: Boolean,
    repo: MailRepository,
    gesturesEnabled: Boolean,
    onClick: () -> Unit,
    onMultiSelect: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var menuOpen by remember { mutableStateOf(false) }
    var labelPickerOpen by remember { mutableStateOf(false) }
    var snoozeOpen by remember { mutableStateOf(false) }
    fun openMenu() {
        menuOpen = true
    }
    Box {
        if (gesturesEnabled) {
            // 手势开：左滑=归档 / 右滑=删除（撤销条路径）；**长按 = 出菜单**（不直接进多选）
            SwipeMailRow(
                thread = thread,
                avatarIndex = avatarIndex,
                selected = selected,
                focused = focused,
                onClick = onClick,
                onLongClick = {
                    vibrateTick(context) // 震动 10ms（§5.1 长按反馈）
                    openMenu()
                },
                onArchive = {
                    scope.launch {
                        repo.moveThreads(listOf(thread.threadId), SpecialUse.ARCHIVE, R.string.undo_archived)
                    }
                },
                onDelete = {
                    scope.launch {
                        repo.moveThreads(listOf(thread.threadId), SpecialUse.TRASH, R.string.undo_deleted)
                    }
                },
            )
        } else {
            // 手势关：同一菜单（无障碍等价路径）
            JmailThreadRow(
                thread = thread,
                avatarIndex = avatarIndex,
                selected = selected || focused,
                onClick = onClick,
                onLongClick = { openMenu() },
            )
        }
        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.action_archive)) },
                onClick = {
                    menuOpen = false
                    scope.launch {
                        repo.moveThreads(listOf(thread.threadId), SpecialUse.ARCHIVE, R.string.undo_archived)
                    }
                },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.read_menu_delete)) },
                onClick = {
                    menuOpen = false
                    scope.launch {
                        repo.moveThreads(listOf(thread.threadId), SpecialUse.TRASH, R.string.undo_deleted)
                    }
                },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.read_menu_star)) },
                onClick = {
                    menuOpen = false
                    scope.launch {
                        // 会话级星标：按会话当前状态翻转（有未星标 → 全星标；否则全取消）
                        val msgs = repo.threadMessages(thread.threadId)
                        val anyUnstarred = msgs.any { it.flags and MailRepository.FLAG_FLAGGED == 0L }
                        repo.setThreadsFlag(listOf(thread.threadId), MailRepository.FLAG_FLAGGED, anyUnstarred)
                    }
                },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.read_menu_unread)) },
                onClick = {
                    menuOpen = false
                    scope.launch {
                        repo.setThreadsFlag(listOf(thread.threadId), MailRepository.FLAG_SEEN, false)
                    }
                },
            )
            // 多选入口（手势开时它也在这里，取代原来的「长按即多选」）
            DropdownMenuItem(
                text = { Text(stringResource(R.string.row_menu_multiselect)) },
                onClick = {
                    menuOpen = false
                    onMultiSelect()
                },
            )
            // 标签（core 标签语义在 message 级；本项对会话内每封应用同一标签集）
            DropdownMenuItem(
                text = { Text(stringResource(R.string.labels_menu)) },
                onClick = {
                    menuOpen = false
                    labelPickerOpen = true
                },
            )
            // 稍后处理（snoozeThread：1 小时 / 明天 / 下周）
            DropdownMenuItem(
                text = { Text(stringResource(R.string.snooze_menu)) },
                onClick = {
                    menuOpen = false
                    snoozeOpen = true
                },
            )
        }
    }
    if (labelPickerOpen) {
        JmailLabelPickerDialog(
            repo = repo,
            accountId = thread.accountId,
            threadId = thread.threadId,
            onDismiss = { labelPickerOpen = false },
        )
    }
    if (snoozeOpen) {
        JmailSnoozeDialog(
            repo = repo,
            threadId = thread.threadId,
            onDismiss = { snoozeOpen = false },
        )
    }
}

/** medium 右侧阅读窗格空态占位（docs/10 §3：品牌 logo 灰阶 + 「选择一封邮件阅读」）。 */
@Composable
internal fun ReadPanePlaceholder(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                text = "Jmail",
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant, // 灰阶空态
            )
            Spacer(Modifier.height(JmailTokens.spacingMd))
            Text(
                text = stringResource(R.string.read_pane_empty),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** 头像底色轮换：仅 colorScheme 语义槽（primary/accent/secondary），随主题切换，零新色值。 */
@Composable
internal fun avatarColor(index: Int) = when (index % 3) {
    0 -> MaterialTheme.colorScheme.primary
    1 -> MaterialTheme.colorScheme.tertiary        // accent
    else -> MaterialTheme.colorScheme.secondary    // textSecondary 语义槽（中性灰蓝）
}
