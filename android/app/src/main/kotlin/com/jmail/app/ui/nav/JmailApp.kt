package com.jmail.app.ui.nav

import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Inbox
import androidx.compose.material.icons.filled.MailOutline
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.utf16CodePoint
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.components.JmailBatchBar
import com.jmail.app.ui.components.JmailCommandAction
import com.jmail.app.ui.components.JmailCommandPalette
import com.jmail.app.ui.components.JmailUndoBar
import com.jmail.app.ui.desktop.LocalDesktopEq
import com.jmail.app.ui.desktop.rememberDesktopEq
import com.jmail.app.ui.compose.ComposeScreen
import com.jmail.app.ui.mail.MailboxScreen
import com.jmail.app.ui.mail.ReadPanePlaceholder
import com.jmail.app.ui.read.ReadScreen
import com.jmail.app.ui.read.ReadThreadContent
import com.jmail.app.ui.read.threadNeighbors
import com.jmail.app.ui.search.SearchScreen
import com.jmail.app.ui.settings.SettingsScreen
import com.jmail.app.ui.theme.JmailTheme
import com.jmail.app.ui.theme.JmailThemeMode
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.wizard.WizardScreen
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.jmail_model.SpecialUse

/**
 * M2 W5-W6 交互波 + M4 候选顺延线（docs/10 §3/§5.1/§5.2/§5.6 + §1.1 expanded/desktop-eq）：
 *   ModalNavigationDrawer（compact/medium 抽屉；expanded 左树常驻 220dp，抽屉退役 A2）
 *   + Scaffold：bottomBar = 撤销条（§5.6，批量条/导航条上方 8dp）+ 批量操作条（§5.2，
 *     多选激活时替换底部导航）或三 Tab NavigationBar（expanded 退役）
 *   + NavHost：mail / search / settings（Tab）· read/{threadId}（D5 上下封实例复用）
 *     · compose（L3）· wizard（L3）。
 *   desktop-eq（expanded + 物理键盘）：键盘快捷键（C/E/#/Del/S/R/U/方向键 J/K/Enter/Esc/F5）
 *   + Ctrl+K 命令面板（JmailCommandPalette）。快捷键仅在邮箱路由生效（防文本页按键冲突）。
 * MailRepository 进程单例由 MainActivity 构建注入（data 层唯一出口，UI 零协议零 SQL）。
 */
object JmailRoutes {
    const val MAIL = "mail"
    const val SEARCH = "search"
    const val SETTINGS = "settings"
    const val READ = "read/{threadId}"
    const val COMPOSE = "compose?threadId={threadId}&replyTo={replyTo}&forward={forward}"
    const val WIZARD = "wizard"

    fun read(threadId: Long) = "read/$threadId"
    fun compose(threadId: Long? = null, replyTo: Long? = null, forward: Boolean = false): String {
        val params = buildList {
            if (threadId != null) add("threadId=$threadId")
            if (replyTo != null) add("replyTo=$replyTo")
            if (forward) add("forward=true")
        }
        return if (params.isEmpty()) "compose" else "compose?" + params.joinToString("&")
    }
}

@Composable
fun JmailApp(repo: MailRepository) {
    val navController = rememberNavController()
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = backStackEntry?.destination?.route ?: JmailRoutes.MAIL

    val state by repo.state.collectAsState()
    val undoEntry by repo.undo.collectAsState()

    // 主题三选（跟随系统/浅/深；命令面板「切换主题」驱动；ordinal 持久化经 rememberSaveable）
    var themeOrdinal by rememberSaveable { mutableIntStateOf(JmailThemeMode.SYSTEM.ordinal) }
    val themeMode = JmailThemeMode.entries.getOrElse(themeOrdinal) { JmailThemeMode.SYSTEM }

    // ===== 选择/键盘/形态状态（rememberSaveable：形态切换不丢状态，UC-1）=====
    var multiSelect by rememberSaveable { mutableStateOf(false) }
    var selectedIds by rememberSaveable { mutableStateOf(longArrayOf()) }
    var focusedId by rememberSaveable { mutableLongStateOf(-1L) }
    var expandedReadId by rememberSaveable { mutableLongStateOf(-1L) }
    var paletteVisible by rememberSaveable { mutableStateOf(false) }
    var moveSheetOpen by rememberSaveable { mutableStateOf(false) }

    val gesturesEnabled = remember { PrefsStore.gesturesEnabled(context) }
    val desktopEq = rememberDesktopEq()

    fun goTab(route: String) {
        navController.navigate(route) {
            popUpTo(navController.graph.findStartDestination().id) { saveState = true }
            launchSingleTop = true
            restoreState = true
        }
    }
    fun push(route: String) {
        navController.navigate(route) { launchSingleTop = true }
    }

    fun exitMultiSelect() {
        multiSelect = false
        selectedIds = longArrayOf()
    }
    fun toggleSelect(id: Long) {
        val s = selectedIds.toMutableSet()
        if (id in s) s.remove(id) else s.add(id)
        selectedIds = s.toLongArray()
    }
    /** 批量目标：多选集合；空时回退键盘焦点会话（desktop-eq 单选操作路径）。 */
    fun batchTargets(): List<Long> =
        selectedIds.toList().ifEmpty { listOfNotNull(focusedId.takeIf { it > 0 }) }

    fun batchArchive() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        scope.launch { repo.moveThreads(ids, SpecialUse.ARCHIVE, R.string.undo_archived) }
        exitMultiSelect()
    }
    fun batchDelete() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        scope.launch { repo.moveThreads(ids, SpecialUse.TRASH, R.string.undo_deleted) }
        exitMultiSelect()
    }
    fun batchJunk() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        scope.launch { repo.moveThreads(ids, SpecialUse.JUNK, R.string.undo_junk) }
        exitMultiSelect()
    }
    fun batchMoveTo(folderId: Long) {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        scope.launch { repo.moveThreadsToFolder(ids, folderId, R.string.undo_moved) }
        moveSheetOpen = false
        exitMultiSelect()
    }
    fun batchToggleReadUnread() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        val idSet = ids.toSet()
        val anyUnread = state.threads.any { it.threadId in idSet && it.unreadCount > 0 }
        scope.launch { repo.setThreadsFlag(ids, MailRepository.FLAG_SEEN, anyUnread) }
    }
    fun batchStar() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        val idSet = ids.toSet()
        val anyUnstarred = state.threads.any { it.threadId in idSet && !it.starred }
        scope.launch { repo.setThreadsFlag(ids, MailRepository.FLAG_FLAGGED, anyUnstarred) }
    }
    fun batchMarkUnread() {
        val ids = batchTargets()
        if (ids.isNotEmpty()) scope.launch { repo.setThreadsFlag(ids, MailRepository.FLAG_SEEN, false) }
    }

    /** 方向键/J/K：焦点在列表序列内上下移动（desktop-eq）。 */
    fun moveFocus(delta: Int) {
        val threads = state.threads
        if (threads.isEmpty()) return
        val idx = threads.indexOfFirst { it.threadId == focusedId }
        val next = if (idx < 0) 0 else (idx + delta).coerceIn(0, threads.size - 1)
        focusedId = threads[next].threadId
    }
    fun openFocused() {
        val id = focusedId.takeIf { it > 0 } ?: return
        push(JmailRoutes.read(id))
    }

    // ===== 键盘快捷键（desktop-eq，仅邮箱路由生效防文本页按键冲突；Ctrl+K 全局）=====
    val keyHandler: (androidx.compose.ui.input.key.KeyEvent) -> Boolean = handler@{ event ->
        if (!desktopEq) return@handler false
        if (event.type != KeyEventType.KeyDown) return@handler false
        if (event.isCtrlPressed && event.key == Key.K) {
            paletteVisible = true
            return@handler true
        }
        if (event.isCtrlPressed) return@handler false
        if (currentRoute != JmailRoutes.MAIL) return@handler false
        when (event.key) {
            Key.C -> {
                push(JmailRoutes.compose()); true
            }
            Key.F5 -> {
                repo.syncNow(); true
            }
            Key.Escape -> {
                when {
                    multiSelect -> exitMultiSelect()
                    focusedId > 0 -> focusedId = -1L
                    else -> navController.popBackStack()
                }
                true
            }
            Key.Delete, Key.Backspace, Key.NumPadDelete -> {
                batchDelete(); true
            }
            Key.E -> {
                batchArchive(); true
            }
            Key.S -> {
                batchStar(); true
            }
            Key.U -> {
                batchMarkUnread(); true
            }
            Key.R -> {
                val tid = batchTargets().firstOrNull() ?: -1L
                if (tid > 0) {
                    scope.launch {
                        val lastMsg = runCatching { repo.threadMessages(tid) }.getOrNull()?.lastOrNull()
                        if (lastMsg != null) push(JmailRoutes.compose(threadId = tid, replyTo = lastMsg.id))
                    }
                }
                true
            }
            Key.Enter, Key.NumPadEnter -> {
                openFocused(); true
            }
            Key.J, Key.DirectionDown -> {
                moveFocus(1); true
            }
            Key.K, Key.DirectionUp -> {
                moveFocus(-1); true
            }
            else -> {
                // `#`（Shift+3）= 删除（桌面同语义；unicodeChar 取自 native KeyEvent）
                if (event.utf16CodePoint == '#'.code) {
                    batchDelete(); true
                } else {
                    false
                }
            }
        }
    }
    val rootFocus = remember { FocusRequester() }
    LaunchedEffect(desktopEq) {
        if (desktopEq) runCatching { rootFocus.requestFocus() }
    }

    // 错误/通知事件总线 → Snackbar（底部居中 pill；撤销条存在期间延迟展示，§5.6 共存策略）
    LaunchedEffect(Unit) {
        repo.events.collect { ev ->
            val text = when (ev) {
                is MailRepository.UiEvent.Notice ->
                    context.getString(ev.resId) + (ev.detail?.let { " · $it" } ?: "")
                is MailRepository.UiEvent.Failure ->
                    context.getString(ev.error.titleRes) + " · " + ev.error.detail
            }
            while (repo.undo.value != null) delay(200) // 撤销条优先（最长 5s 自动消失）
            snackbarHostState.showSnackbar(text, duration = SnackbarDuration.Short)
        }
    }

    // L3 全屏页（撰写/向导/阅读）不显示底部导航（弹层三级降级 §6：页面栈推入）
    val tabRoutes = setOf(JmailRoutes.MAIL, JmailRoutes.SEARCH, JmailRoutes.SETTINGS)
    val showTabs = currentRoute in tabRoutes

    // 批量模式：多选激活且在邮箱路由（批量条替换底部导航，§5.2）
    val batchActive = multiSelect && selectedIds.isNotEmpty() && currentRoute == JmailRoutes.MAIL

    val targetIdSet = batchTargets().toSet()
    val anyUnread = state.threads.any { it.threadId in targetIdSet && it.unreadCount > 0 }
    val anyUnstarred = state.threads.any { it.threadId in targetIdSet && !it.starred }
    val allPageSelected = state.threads.isNotEmpty() &&
        state.threads.all { it.threadId in selectedIds }

    // 命令面板动作（Ctrl+K；desktop-eq 功能面，M4 候选顺延线交付）
    val paletteActions = buildList {
        add(
            JmailCommandAction(context.getString(R.string.palette_compose)) {
                push(JmailRoutes.compose())
            },
        )
        add(
            JmailCommandAction(context.getString(R.string.palette_sync)) {
                repo.syncNow()
            },
        )
        for (account in state.accounts) {
            val name = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
            add(
                JmailCommandAction(context.getString(R.string.palette_switch_account, name)) {
                    val inbox = state.folders.firstOrNull {
                        it.accountId == account.id && it.specialUse == SpecialUse.INBOX
                    }
                    scope.launch { repo.selectFolder(inbox?.id) }
                    goTab(JmailRoutes.MAIL)
                },
            )
        }
        add(
            JmailCommandAction(context.getString(R.string.palette_toggle_theme)) {
                themeOrdinal =
                    if (themeMode == JmailThemeMode.DARK) JmailThemeMode.LIGHT.ordinal
                    else JmailThemeMode.DARK.ordinal
            },
        )
        add(
            JmailCommandAction(context.getString(R.string.palette_open_settings)) {
                goTab(JmailRoutes.SETTINGS)
            },
        )
        add(
            JmailCommandAction(context.getString(R.string.palette_search_mail)) {
                goTab(JmailRoutes.SEARCH)
            },
        )
    }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .focusRequester(rootFocus)
            .focusable()
            .onPreviewKeyEvent(keyHandler),
    ) {
        val isMedium = maxWidth >= JmailTokens.breakpointMedium
        val isExpanded = maxWidth >= JmailTokens.breakpointExpanded

        // 触屏退出多选路径：批量模式激活时系统返回先清多选（desktop-eq 走 Esc 同语义）
        if (multiSelect) {
            androidx.activity.compose.BackHandler(enabled = true) {
                exitMultiSelect()
            }
        }

        CompositionLocalProvider(LocalDesktopEq provides desktopEq) {
            JmailTheme(themeMode = themeMode) {
                ModalNavigationDrawer(
                    drawerState = drawerState,
                    drawerContent = {
                        JmailDrawerContent(
                            repo = repo,
                            onOpenSettings = {
                                scope.launch { drawerState.close() }
                                goTab(JmailRoutes.SETTINGS)
                            },
                            onOpenWizard = {
                                scope.launch { drawerState.close() }
                                push(JmailRoutes.WIZARD)
                            },
                            onSelectFolder = { folderId ->
                                scope.launch { drawerState.close() }
                                scope.launch { repo.selectFolder(folderId) }
                                goTab(JmailRoutes.MAIL)
                            },
                        )
                    },
                ) {
                    Scaffold(
                        snackbarHost = { SnackbarHost(snackbarHostState) },
                        bottomBar = {
                            if (showTabs || batchActive) {
                                Column {
                                    // 撤销条（§5.6）：批量条/导航条上方 8dp；存在期间 FAB 经 bottomBar 避让
                                    if (undoEntry != null) {
                                        JmailUndoBar(
                                            entry = undoEntry!!,
                                            onUndo = { scope.launch { repo.undoLast() } },
                                            onDismiss = { repo.dismissUndo() },
                                            modifier = Modifier.padding(bottom = 8.dp),
                                        )
                                        Spacer(Modifier.height(8.dp))
                                    }
                                    if (batchActive) {
                                        JmailBatchBar(
                                            count = selectedIds.size,
                                            allPageSelected = allPageSelected,
                                            anyUnread = anyUnread,
                                            anyUnstarred = anyUnstarred,
                                            onSelectAllPage = {
                                                selectedIds = state.threads.map { it.threadId }.toLongArray()
                                            },
                                            onToggleReadUnread = ::batchToggleReadUnread,
                                            onStar = ::batchStar,
                                            onArchive = ::batchArchive,
                                            onDelete = ::batchDelete,
                                            onMove = { moveSheetOpen = true },
                                            onJunk = ::batchJunk,
                                        )
                                    } else if (showTabs && !isExpanded) {
                                        // expanded 退役底部导航（A2）
                                        JmailBottomBar(currentRoute = currentRoute, onSelect = ::goTab)
                                    }
                                }
                            }
                        },
                        floatingActionButton = {
                            // 撰写 FAB（56dp）：compact/medium 邮箱 Tab 与搜索页；expanded 改顶部撰写按钮（A2）
                            if (!isExpanded &&
                                (currentRoute == JmailRoutes.MAIL || currentRoute == JmailRoutes.SEARCH)
                            ) {
                                FloatingActionButton(
                                    onClick = { push(JmailRoutes.compose()) },
                                    content = {
                                        Icon(
                                            Icons.Filled.Edit,
                                            contentDescription = stringResource(R.string.cd_compose),
                                        )
                                    },
                                )
                            }
                        },
                    ) { innerPadding ->
                        NavHost(
                            navController = navController,
                            startDestination = JmailRoutes.MAIL,
                            modifier = Modifier.padding(innerPadding),
                        ) {
                            composable(JmailRoutes.MAIL) {
                                if (isExpanded) {
                                    // expanded 三栏（§1.1/§3）：左树 220dp 常驻 + 列表 320dp + 阅读窗格
                                    Row(modifier = Modifier.fillMaxSize()) {
                                        Surface(
                                            modifier = Modifier.width(JmailTokens.sidebarWidth).fillMaxHeight(),
                                            color = MaterialTheme.colorScheme.surface,
                                        ) {
                                            JmailDrawerTree(
                                                repo = repo,
                                                onOpenSettings = { goTab(JmailRoutes.SETTINGS) },
                                                onOpenWizard = { push(JmailRoutes.WIZARD) },
                                                onSelectFolder = { folderId ->
                                                    scope.launch { repo.selectFolder(folderId) }
                                                },
                                            )
                                        }
                                        Box(
                                            modifier = Modifier
                                                .width(JmailTokens.threadListWidth)
                                                .fillMaxHeight(),
                                        ) {
                                            MailboxScreen(
                                                isMedium = false,
                                                isExpanded = true,
                                                openDrawer = { scope.launch { drawerState.open() } },
                                                repo = repo,
                                                onOpenWizard = { push(JmailRoutes.WIZARD) },
                                                onOpenThread = { threadId -> expandedReadId = threadId },
                                                onOpenSearch = { goTab(JmailRoutes.SEARCH) },
                                                onCompose = { push(JmailRoutes.compose()) },
                                                gesturesEnabled = gesturesEnabled,
                                                multiSelect = multiSelect,
                                                selectedIds = selectedIds.toSet(),
                                                onToggleSelect = ::toggleSelect,
                                                onEnterMultiSelect = { multiSelect = true },
                                                focusedId = focusedId.takeIf { it > 0 },
                                                onFocus = { focusedId = it },
                                            )
                                        }
                                        ExpandedReadPane(
                                            repo = repo,
                                            threadId = expandedReadId.takeIf { it > 0 },
                                            modifier = Modifier.weight(1f),
                                            onPrev = { id -> expandedReadId = id },
                                            onNext = { id -> expandedReadId = id },
                                            onReply = { replyTo, tid ->
                                                push(JmailRoutes.compose(threadId = tid, replyTo = replyTo))
                                            },
                                            onForward = { replyTo, tid ->
                                                push(JmailRoutes.compose(threadId = tid, forward = true))
                                            },
                                            onEmpty = { expandedReadId = -1L },
                                        )
                                    }
                                } else {
                                    MailboxScreen(
                                        isMedium = isMedium,
                                        openDrawer = { scope.launch { drawerState.open() } },
                                        repo = repo,
                                        onOpenWizard = { push(JmailRoutes.WIZARD) },
                                        onOpenThread = { threadId -> push(JmailRoutes.read(threadId)) },
                                        onOpenSearch = { goTab(JmailRoutes.SEARCH) },
                                        gesturesEnabled = gesturesEnabled,
                                        multiSelect = multiSelect,
                                        selectedIds = selectedIds.toSet(),
                                        onToggleSelect = ::toggleSelect,
                                        onEnterMultiSelect = { multiSelect = true },
                                        focusedId = focusedId.takeIf { it > 0 },
                                        onFocus = { focusedId = it },
                                    )
                                }
                            }
                            composable(JmailRoutes.SEARCH) {
                                SearchScreen(
                                    repo = repo,
                                    onOpenThread = { threadId -> push(JmailRoutes.read(threadId)) },
                                )
                            }
                            composable(JmailRoutes.SETTINGS) {
                                SettingsScreen(repo = repo, onOpenWizard = { push(JmailRoutes.WIZARD) })
                            }
                            composable(
                                JmailRoutes.READ,
                                arguments = listOf(navArgument("threadId") { type = NavType.LongType }),
                            ) { entry ->
                                val threadId = entry.arguments?.getLong("threadId") ?: 0L
                                ReadScreen(
                                    threadId = threadId,
                                    repo = repo,
                                    onBack = { navController.popBackStack() },
                                    onReply = { replyTo, tid ->
                                        push(JmailRoutes.compose(threadId = tid, replyTo = replyTo))
                                    },
                                    onForward = { replyTo, tid ->
                                        push(JmailRoutes.compose(threadId = tid, forward = true))
                                    },
                                )
                            }
                            composable(
                                JmailRoutes.COMPOSE,
                                arguments = listOf(
                                    navArgument("threadId") { type = NavType.LongType; defaultValue = -1L },
                                    navArgument("replyTo") { type = NavType.LongType; defaultValue = -1L },
                                    navArgument("forward") { type = NavType.BoolType; defaultValue = false },
                                ),
                            ) { entry ->
                                val threadId = entry.arguments?.getLong("threadId")?.takeIf { it > 0 }
                                val replyTo = entry.arguments?.getLong("replyTo")?.takeIf { it > 0 }
                                val forward = entry.arguments?.getBoolean("forward") ?: false
                                ComposeScreen(
                                    repo = repo,
                                    quoteThreadId = threadId,
                                    quoteMessageId = replyTo,
                                    forwardMode = forward,
                                    onDone = { navController.popBackStack() },
                                )
                            }
                            composable(JmailRoutes.WIZARD) {
                                WizardScreen(
                                    repo = repo,
                                    onDone = { navController.popBackStack() },
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    // ===== 覆盖层 =====
    // L2 文件夹移动 bottom sheet（§6：批量「移动」选择，列当前账户 folders）
    if (moveSheetOpen) {
        MoveFolderSheet(
            repo = repo,
            onPick = ::batchMoveTo,
            onDismiss = { moveSheetOpen = false },
        )
    }
    // 命令面板（Ctrl+K，desktop-eq）
    JmailCommandPalette(
        visible = paletteVisible,
        actions = paletteActions,
        onDismiss = { paletteVisible = false },
    )
}

/** expanded 右阅读窗格：未选中 = 空态 logo 灰阶；选中 = 就地渲染 ReadThreadContent（复用）。 */
@Composable
private fun ExpandedReadPane(
    repo: MailRepository,
    threadId: Long?,
    modifier: Modifier = Modifier,
    onPrev: (Long) -> Unit,
    onNext: (Long) -> Unit,
    onReply: (Long, Long) -> Unit,
    onForward: (Long, Long) -> Unit,
    onEmpty: () -> Unit,
) {
    val state by repo.state.collectAsState()
    if (threadId == null) {
        ReadPanePlaceholder(modifier = modifier)
        return
    }
    val (prevId, nextId) = threadNeighbors(state.threads, threadId)
    Column(modifier = modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.topBarHeight)
                .padding(horizontal = JmailTokens.spacingXs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val title = state.threads.firstOrNull { it.threadId == threadId }?.fromText ?: ""
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { prevId?.let(onPrev) }, enabled = prevId != null) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                    contentDescription = stringResource(R.string.cd_read_prev),
                )
            }
            IconButton(onClick = { nextId?.let(onNext) }, enabled = nextId != null) {
                Icon(
                    Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    contentDescription = stringResource(R.string.cd_read_next),
                )
            }
        }
        ReadThreadContent(
            threadId = threadId,
            repo = repo,
            modifier = Modifier.weight(1f),
            onEmpty = onEmpty,
            onReply = onReply,
            onForward = onForward,
        )
    }
}

/** L2 移动文件夹 bottom sheet（列当前账户 folders；§5.2 批量移动）。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MoveFolderSheet(
    repo: MailRepository,
    onPick: (Long) -> Unit,
    onDismiss: () -> Unit,
) {
    val state by repo.state.collectAsState()
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(modifier = Modifier.padding(horizontal = JmailTokens.spacingLg)) {
            Text(
                text = stringResource(R.string.move_sheet_title),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
            Spacer(Modifier.height(JmailTokens.spacingMd))
            val folders = state.currentFolderAccountId
                ?.let { accId -> state.folders.filter { it.accountId == accId } }
                ?: state.folders
            folders.forEach { folder ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.drawerRowHeight)
                        .clickable { onPick(folder.id) },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        if (folder.specialUse == SpecialUse.INBOX) Icons.Filled.Inbox else Icons.Filled.Folder,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.width(JmailTokens.spacingMd))
                    Text(
                        text = folder.displayName,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                    )
                }
            }
            Spacer(Modifier.height(JmailTokens.spacingXl))
        }
    }
}

/** 底部导航三 Tab：邮箱/搜索/设置，选中态 primary（NavigationBar 内建），高度用默认 80dp。 */
@Composable
private fun JmailBottomBar(currentRoute: String, onSelect: (String) -> Unit) {
    NavigationBar { // 默认 80dp == mobile.bottomNavHeight（token 对齐，B6 不自定义高度）
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.MAIL,
            onClick = { onSelect(JmailRoutes.MAIL) },
            icon = { Icon(Icons.Filled.MailOutline, contentDescription = null) },
            label = { Text(stringResource(R.string.tab_mailbox)) },
        )
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.SEARCH,
            onClick = { onSelect(JmailRoutes.SEARCH) },
            icon = { Icon(Icons.Filled.Search, contentDescription = null) },
            label = { Text(stringResource(R.string.tab_search)) },
        )
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.SETTINGS,
            onClick = { onSelect(JmailRoutes.SETTINGS) },
            icon = { Icon(Icons.Filled.Settings, contentDescription = null) },
            label = { Text(stringResource(R.string.tab_settings)) },
        )
    }
}
