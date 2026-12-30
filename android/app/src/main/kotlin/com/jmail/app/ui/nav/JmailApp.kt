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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Inbox
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.MailOutline
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.AlertDialog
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
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.role
import androidx.compose.ui.platform.testTag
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
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrivacyGate
import com.jmail.app.data.PrivacyState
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
import com.jmail.app.ui.settings.AboutScreen
import com.jmail.app.ui.settings.AccountsSettingsScreen
import com.jmail.app.ui.settings.AppearanceSettingsScreen
import com.jmail.app.ui.settings.BackupScreen
import com.jmail.app.ui.settings.DiagnosticsScreen
import com.jmail.app.ui.settings.IdentitySettingsScreen
import com.jmail.app.ui.settings.LabelsScreen
import com.jmail.app.ui.settings.NotificationSettingsScreen
import com.jmail.app.ui.settings.OutboxScreen
import com.jmail.app.ui.settings.RulesScreen
import com.jmail.app.ui.settings.SnoozeScreen
import com.jmail.app.ui.settings.VipScreen
import com.jmail.app.ui.settings.isAtAccountLimit
import com.jmail.app.ui.theme.JmailTheme
import com.jmail.app.ui.theme.JmailThemeMode
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalListDensity
import com.jmail.app.ui.theme.UiPrefs
import com.jmail.app.ui.wizard.WizardScreen
import com.jmail.app.notify.DeepLink
import com.jmail.app.notify.NotifyHelper
import com.jmail.app.data.SyncSignals
import com.jmail.app.security.AppLock
import com.jmail.app.service.IdleForegroundService
import com.jmail.app.work.SyncScheduler
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.jmail_model.SpecialUse

/**
 * 开发阶段 开发阶段 交互波 + 开发阶段 候选顺延线（docs/10 §3/§5.1/§5.2/§5.6 + §1.1 expanded/desktop-eq）：
 *   ModalNavigationDrawer（compact/medium 抽屉；expanded 左树常驻 220dp，抽屉退役 A2）
 *   + Scaffold：bottomBar = 撤销条（§5.6，批量条/导航条上方 8dp）+ 批量操作条（§5.2，
 *     多选激活时替换底部导航）或三 Tab NavigationBar（expanded 退役）
 *   + NavHost：mail / search / settings（Tab）· read/{threadId}（设计项 上下封实例复用）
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
    const val COMPOSE = "compose?threadId={threadId}&replyTo={replyTo}&forward={forward}&draft={draft}"
    const val WIZARD = "wizard"

    // 设置中心子页（L3 全屏推栈；docs/10 §6）
    const val SETTINGS_NOTIFICATIONS = "settings/notifications"
    const val SETTINGS_APPEARANCE = "settings/appearance"
    const val SETTINGS_OUTBOX = "settings/outbox"
    const val SETTINGS_ABOUT = "settings/about"
    const val SETTINGS_DIAGNOSTICS = "settings/diagnostics"
    const val SETTINGS_BACKUP = "settings/backup"
    const val SETTINGS_LABELS = "settings/labels"
    const val SETTINGS_SNOOZE = "settings/snooze"
    const val SETTINGS_RULES = "settings/rules"
    const val SETTINGS_IDENTITIES = "settings/identities"
    /** 设置 → 账户管理（相关改进：删除/重新授权入口） */
    const val SETTINGS_ACCOUNTS = "settings/accounts"
    /** 设置 → VIP（VIP 方案 §9.4 Android 项） */
    const val SETTINGS_VIP = "settings/vip"

    fun read(threadId: Long) = "read/$threadId"
    fun compose(
        threadId: Long? = null,
        replyTo: Long? = null,
        forward: Boolean = false,
        draft: Long? = null,
    ): String {
        val params = buildList {
            if (threadId != null) add("threadId=$threadId")
            if (replyTo != null) add("replyTo=$replyTo")
            if (forward) add("forward=true")
            if (draft != null) add("draft=$draft")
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

    // VIP 有效账户上限（-1 = 不限；null = 尚未取到）。三处判据（设置页摘要 / 抽屉添加入口 /
    // 向导门禁）全部读这一个值，避免「只改一处」的历史坑；缓存由 data 层维护
    //（启动 refreshAll 一次 + VIP 页激活/解除后各一次）。
    val accountLimit by repo.accountLimit.collectAsState()
    val atAccountLimit = isAtAccountLimit(accountLimit, state.accounts.size)

    // 主题三态 / 字号 / 列表密度：UiPrefs（PrefsStore 落盘 + StateFlow 推流，切档即时生效且重启保留；
    // 原实现用 rememberSaveable 不持久，重启即丢 —— 本波修）
    val themeMode by UiPrefs.themeMode.collectAsState()
    val fontScale by UiPrefs.fontScale.collectAsState()
    val listDensity by UiPrefs.listDensity.collectAsState()

    // ===== 启动副作用：周期同步注册 / 实时收信前台服务 / 通知点击深链 =====
    // 相关改进：这三件事全部经 PrivacyGate 单一裁决 —— 隐私未同意时
    // ①不注册 SyncWorker ②不启 IdleForegroundService（原实现只靠通知权限间接挡，
    // Android 12 以下通知权限恒真 = 形同无门禁）。同意后由隐私弹窗确认回调补一次调度。
    LaunchedEffect(Unit) {
        val decision = PrivacyGate.evaluate(
            privacyAccepted = PrefsStore.privacyAccepted(context),
            notificationsGranted = NotifyHelper.notificationsGranted(context),
            realtimeEnabled = PrefsStore.realtimeEnabled(context),
        )
        if (decision.allowSyncWorker) {
            runCatching { SyncScheduler.schedule(context) }
        } else {
            DiagLog.add("Nav", "隐私未同意 → 不注册周期同步、不启实时服务")
        }
        // 0.8.20 OTA：启动后延迟 3s 自动检查（按设置频率：每次启动/每天/每周/关闭）
        if (PrefsStore.privacyAccepted(context)) {
            runCatching { com.jmail.app.ota.OtaManager.onAppLaunch(context) }
        }
        if (decision.allowIdleService) {
            // 前台服务在后台态启动会被系统拒绝（API 31+）；此处仅前台上报，失败不阻断 UI
            runCatching { IdleForegroundService.start(context) }
        }
    }
    // 通知点击深链：MainActivity 把 threadId 塞进 DeepLink，这里消费并推阅读页
    val deepLinkThreadId by DeepLink.threadId.collectAsState()
    LaunchedEffect(deepLinkThreadId) {
        val id = deepLinkThreadId ?: return@LaunchedEffect
        DeepLink.consume()
        if (id > 0) {
            navController.navigate(JmailRoutes.read(id)) { launchSingleTop = true }
        }
    }
    // ===== 首启隐私同意（05 §5.3/§7.3：同意前零推送/零权限申请；同意后才申请通知权限）=====
    var privacyGate by remember { mutableStateOf(!PrefsStore.privacyAccepted(context)) }

    // ===== 选择/键盘/形态状态（rememberSaveable：形态切换不丢状态，UC-1）=====
    var multiSelect by rememberSaveable { mutableStateOf(false) }
    var selectedIds by rememberSaveable { mutableStateOf(longArrayOf()) }
    var focusedId by rememberSaveable { mutableLongStateOf(-1L) }
    var expandedReadId by rememberSaveable { mutableLongStateOf(-1L) }
    var paletteVisible by rememberSaveable { mutableStateOf(false) }
    var moveSheetOpen by rememberSaveable { mutableStateOf(false) }

    // 阅读区清理统一入口（expanded 三栏右窗格）：切文件夹/账户、刷新、批量移动、列表清空共用。
    // 注意：单封删除/归档的 onEmpty 路径保留不动；此处只做显式清空。
    fun clearReading() {
        expandedReadId = -1L
    }
    // 列表加载完成（非 loading）后校验阅读选中：id 已不在当前列表（文件夹切换/刷新/批量移出/清空）→ 清空，
    // 防右窗格残留旧详情。loading 中不清（单封删除后 reloadThreads 的短暂空列表不应打断 onEmpty 既有路径）。
    LaunchedEffect(state.threads, state.loadingThreads) {
        if (!state.loadingThreads && expandedReadId > 0 &&
            state.threads.none { it.threadId == expandedReadId }
        ) {
            expandedReadId = -1L
        }
    }
    // 后台 IDLE 通道发现新邮件 → 前台列表立即刷新（服务无回调，壳侧用信号广播）
    LaunchedEffect(Unit) {
        SyncSignals.onRemoteChange.collect {
            clearReading()
            runCatching { repo.refreshAll() }
        }
    }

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

    /**
     * 向导入口拦截（三态门禁，顺序有意义）：
     * ① **已达账户上限**（limit >= 0 且 used >= limit）→ 不去向导，改道 VIP 页并提示，
     *    免得用户填完整张表单才被 core 硬拦（VIP 方案 §3.6 到期软降级：只在新增拦截）；
     *    `limit = -1`（VIP 不限）与 `null`（上限还没取到）一律放行，**不出任何上限提示**；
     * ② 未同意隐私 → 提示「请先同意隐私条款」并把隐私弹窗重新拉起（相关改进 ③）。
     * 定义位置在 [push] 之后 —— Kotlin 局部函数不支持前向引用。
     */
    fun openWizardGuarded() {
        if (atAccountLimit) {
            DiagLog.add("Nav", "已达账户上限 → 改道 VIP 页（不进去向导）")
            push(JmailRoutes.SETTINGS_VIP)
            scope.launch {
                snackbarHostState.showSnackbar(context.getString(R.string.vip_wall_toast))
            }
            return
        }
        if (!PrefsStore.privacyAccepted(context)) {
            DiagLog.add("Nav", "未同意隐私 → 拦截账户向导入口")
            privacyGate = true
            scope.launch {
                snackbarHostState.showSnackbar(context.getString(R.string.privacy_required_toast))
            }
            return
        }
        push(JmailRoutes.WIZARD)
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
        clearReading()
        scope.launch { repo.moveThreads(ids, SpecialUse.ARCHIVE, R.string.undo_archived) }
        exitMultiSelect()
    }
    fun batchDelete() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        clearReading()
        scope.launch { repo.moveThreads(ids, SpecialUse.TRASH, R.string.undo_deleted) }
        exitMultiSelect()
    }
    fun batchJunk() {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        clearReading()
        scope.launch { repo.moveThreads(ids, SpecialUse.JUNK, R.string.undo_junk) }
        exitMultiSelect()
    }
    fun batchMoveTo(folderId: Long) {
        val ids = batchTargets()
        if (ids.isEmpty()) return
        clearReading()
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
                clearReading()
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

    // 命令面板动作（Ctrl+K；desktop-eq 功能面，开发阶段 候选顺延线交付）
    val paletteActions = buildList {
        add(
            JmailCommandAction(context.getString(R.string.palette_compose)) {
                push(JmailRoutes.compose())
            },
        )
        add(
            JmailCommandAction(context.getString(R.string.palette_sync)) {
                clearReading()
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
                    clearReading()
                    scope.launch { repo.selectFolder(inbox?.id) }
                    goTab(JmailRoutes.MAIL)
                },
            )
        }
        add(
            JmailCommandAction(context.getString(R.string.palette_toggle_theme)) {
                UiPrefs.setThemeMode(
                    context,
                    if (themeMode == JmailThemeMode.DARK) JmailThemeMode.LIGHT else JmailThemeMode.DARK,
                )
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

        CompositionLocalProvider(
            LocalDesktopEq provides desktopEq,
            LocalListDensity provides listDensity.rowFactor,
        ) {
            JmailTheme(themeMode = themeMode, fontScale = fontScale.factor) {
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
                                openWizardGuarded()
                            },
                            onSelectFolder = { folderId ->
                                clearReading()
                                scope.launch { drawerState.close() }
                                scope.launch { repo.selectFolder(folderId) }
                                goTab(JmailRoutes.MAIL)
                            },
                            accountLimitReached = atAccountLimit,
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
                                                onOpenWizard = { openWizardGuarded() },
                                                onSelectFolder = { folderId ->
                                                    clearReading()
                                                    scope.launch { repo.selectFolder(folderId) }
                                                },
                                                accountLimitReached = atAccountLimit,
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
                                                onOpenWizard = { openWizardGuarded() },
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
                                                onUserRefresh = { clearReading() },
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
                                                // 2026-12-12 修：漏传 replyTo 导致 quoteMessageId 为 null，ComposeScreen 预填逻辑直接 return，转发页全空
                                                push(JmailRoutes.compose(threadId = tid, replyTo = replyTo, forward = true))
                                            },
                                            onEmpty = { expandedReadId = -1L },
                                        )
                                    }
                                } else {
                                    MailboxScreen(
                                        isMedium = isMedium,
                                        openDrawer = { scope.launch { drawerState.open() } },
                                        repo = repo,
                                        onOpenWizard = { openWizardGuarded() },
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
                                SettingsScreen(
                                    repo = repo,
                                    onOpenWizard = { openWizardGuarded() },
                                    onOpenNotifications = { push(JmailRoutes.SETTINGS_NOTIFICATIONS) },
                                    onOpenAppearance = { push(JmailRoutes.SETTINGS_APPEARANCE) },
                                    onOpenOutbox = { push(JmailRoutes.SETTINGS_OUTBOX) },
                                    onOpenAbout = { push(JmailRoutes.SETTINGS_ABOUT) },
                                    onOpenDiagnostics = { push(JmailRoutes.SETTINGS_DIAGNOSTICS) },
                                    onOpenBackup = { push(JmailRoutes.SETTINGS_BACKUP) },
                                    onOpenLabels = { push(JmailRoutes.SETTINGS_LABELS) },
                                    onOpenSnooze = { push(JmailRoutes.SETTINGS_SNOOZE) },
                                    onOpenRules = { push(JmailRoutes.SETTINGS_RULES) },
                                    onOpenIdentities = { push(JmailRoutes.SETTINGS_IDENTITIES) },
                                    onOpenAccounts = { push(JmailRoutes.SETTINGS_ACCOUNTS) },
                                    onOpenVip = { push(JmailRoutes.SETTINGS_VIP) },
                                )
                            }
                            composable(JmailRoutes.SETTINGS_ACCOUNTS) {
                                AccountsSettingsScreen(
                                    repo = repo,
                                    onBack = { navController.popBackStack() },
                                )
                            }
                            composable(JmailRoutes.SETTINGS_NOTIFICATIONS) {
                                NotificationSettingsScreen(
                                    repo = repo,
                                    onBack = { navController.popBackStack() },
                                )
                            }
                            composable(JmailRoutes.SETTINGS_APPEARANCE) {
                                AppearanceSettingsScreen(onBack = { navController.popBackStack() })
                            }
                            composable(JmailRoutes.SETTINGS_OUTBOX) {
                                OutboxScreen(
                                    repo = repo,
                                    onBack = { navController.popBackStack() },
                                    // 相关改进：现在传的是 **core 草稿 rowid**（草稿表），
                                    // 撰写页据此走 updateDraft 续写同一行（不再每次新建草稿）
                                    onOpenDraft = { draftId ->
                                        push(JmailRoutes.compose(draft = draftId))
                                    },
                                )
                            }
                            composable(JmailRoutes.SETTINGS_ABOUT) {
                                AboutScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            composable(JmailRoutes.SETTINGS_DIAGNOSTICS) {
                                DiagnosticsScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            composable(JmailRoutes.SETTINGS_BACKUP) {
                                BackupScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            composable(JmailRoutes.SETTINGS_LABELS) {
                                LabelsScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            composable(JmailRoutes.SETTINGS_SNOOZE) {
                                SnoozeScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            // 规则管理（相关改进 ①）
                            composable(JmailRoutes.SETTINGS_RULES) {
                                RulesScreen(repo = repo, onBack = { navController.popBackStack() })
                            }
                            // 发件身份 CRUD（相关改进 ①）
                            composable(JmailRoutes.SETTINGS_IDENTITIES) {
                                IdentitySettingsScreen(
                                    repo = repo,
                                    onBack = { navController.popBackStack() },
                                )
                            }
                            // 设置 → VIP（VIP 方案 §9.4：Android 从「有 FFI 无 UI」到能激活/解除）
                            composable(JmailRoutes.SETTINGS_VIP) {
                                VipScreen(repo = repo, onBack = { navController.popBackStack() })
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
                                        // 2026-12-12 修：漏传 replyTo 导致 quoteMessageId 为 null，ComposeScreen 预填逻辑直接 return，转发页全空
                                        push(JmailRoutes.compose(threadId = tid, replyTo = replyTo, forward = true))
                                    },
                                )
                            }
                            composable(
                                JmailRoutes.COMPOSE,
                                arguments = listOf(
                                    navArgument("threadId") { type = NavType.LongType; defaultValue = -1L },
                                    navArgument("replyTo") { type = NavType.LongType; defaultValue = -1L },
                                    navArgument("forward") { type = NavType.BoolType; defaultValue = false },
                                    navArgument("draft") { type = NavType.LongType; defaultValue = -1L },
                                ),
                            ) { entry ->
                                val threadId = entry.arguments?.getLong("threadId")?.takeIf { it > 0 }
                                val replyTo = entry.arguments?.getLong("replyTo")?.takeIf { it > 0 }
                                val forward = entry.arguments?.getBoolean("forward") ?: false
                                val draft = entry.arguments?.getLong("draft")?.takeIf { it > 0 }
                                ComposeScreen(
                                    repo = repo,
                                    quoteThreadId = threadId,
                                    quoteMessageId = replyTo,
                                    forwardMode = forward,
                                    draftMessageId = draft,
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

    // ===== 首启隐私同意（05 §5.3/§7.3：同意前零推送/零权限申请；同意后才申请通知权限）=====
    if (privacyGate) {
        AlertDialog(
            onDismissRequest = { /* 必须明确选择：外部点击不关闭 */ },
            title = { Text(stringResource(R.string.privacy_title)) },
            text = { Text(stringResource(R.string.privacy_body)) },
            confirmButton = {
                TextButton(onClick = {
                    // 相关改进：同意 → 落盘 + 刷新 data 层缓存 → **立即补一次调度**
                    // （首帧那次因门禁被跳过，不能等下次冷启动才联网）
                    PrivacyState.accept(context)
                    privacyGate = false
                    val granted = NotifyHelper.notificationsGranted(context)
                    runCatching { SyncScheduler.schedule(context) }
                    // 0.8.20 OTA：同意隐私后立即注册自动检查调度并延迟 3s 首检
                    runCatching { com.jmail.app.ota.OtaManager.onAppLaunch(context) }
                    if (granted && PrefsStore.realtimeEnabled(context)) {
                        runCatching { IdleForegroundService.start(context) }
                    }
                    context.findHostFragmentActivity()?.let { NotifyHelper.requestPermission(it) }
                    scope.launch {
                        snackbarHostState.showSnackbar(context.getString(R.string.privacy_accepted_toast))
                    }
                }) {
                    Text(stringResource(R.string.privacy_agree))
                }
            },
            dismissButton = {
                TextButton(onClick = { privacyGate = false }) {
                    Text(stringResource(R.string.privacy_later))
                }
            },
        )
    }

    // ===== 应用锁闸门（05 §6）：锁定时整屏遮罩，解锁走 BiometricPrompt（生物识别或设备凭据）=====
    val locked by AppLock.locked.collectAsState()
    var lockError by remember { mutableStateOf<String?>(null) }
    // 相关改进：无凭据时给「去系统设置录入」可行动出口（返回后 ON_RESUME 重测生效）
    var canAuth by remember { mutableStateOf(AppLock.canAuthenticate(context)) }
    val lifecycleOwner = androidx.compose.ui.platform.LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val obs = androidx.lifecycle.LifecycleEventObserver { _, e ->
            if (e == androidx.lifecycle.Lifecycle.Event.ON_RESUME) {
                canAuth = AppLock.canAuthenticate(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(obs)
        onDispose { lifecycleOwner.lifecycle.removeObserver(obs) }
    }
    if (locked) {
        LockGate(
            onUnlock = {
                val activity = context.findHostFragmentActivity()
                if (activity == null) {
                    lockError = context.getString(R.string.lock_unavailable)
                } else {
                    AppLock.prompt(
                        activity = activity,
                        onSuccess = { lockError = null },
                        onError = { msg -> lockError = msg },
                    )
                }
            },
            errorText = lockError,
            hasCredential = canAuth,
            onOpenSettings = {
                runCatching {
                    context.startActivity(android.content.Intent(com.jmail.app.security.AppLockGuide.ACTION_SECURITY_SETTINGS))
                }.onFailure {
                    runCatching {
                        context.startActivity(android.content.Intent(com.jmail.app.security.AppLockGuide.ACTION_SETTINGS))
                    }
                }
            },
        )
    }
}

/** 沿 ContextWrapper 链取宿主 FragmentActivity（BiometricPrompt 必须 FragmentActivity）。 */
private fun android.content.Context.findHostFragmentActivity(): FragmentActivity? {
    var cur: android.content.Context = this
    while (cur is android.content.ContextWrapper) {
        if (cur is FragmentActivity) return cur
        cur = cur.baseContext
    }
    return null
}

/**
 * 应用锁遮罩：用全屏 Dialog 承载（比同级 Surface 更稳）——锁定态不可返回键/外部点击关闭，
 * 且盖住整个 NavHost，任何邮件内容都不渲染在锁屏之下。
 */
@Composable
private fun LockGate(
    onUnlock: () -> Unit,
    errorText: String?,
    hasCredential: Boolean = true,
    onOpenSettings: () -> Unit = {},
) {
    val scheme = MaterialTheme.colorScheme
    androidx.compose.ui.window.Dialog(
        onDismissRequest = { /* 锁定态不可关闭 */ },
        properties = androidx.compose.ui.window.DialogProperties(
            dismissOnBackPress = false,
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false,
        ),
    ) {
        Surface(modifier = Modifier.fillMaxSize(), color = scheme.background) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(JmailTokens.gutterEdge),
                verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Icon(
                    Icons.Filled.Lock,
                    contentDescription = null,
                    tint = scheme.primary,
                    modifier = Modifier.size(48.dp),
                )
                Spacer(Modifier.height(JmailTokens.spacingLg))
                Text(
                    text = stringResource(R.string.lock_title),
                    style = MaterialTheme.typography.titleMedium,
                    color = scheme.onSurface,
                )
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Text(
                    text = stringResource(R.string.lock_body),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(JmailTokens.spacingLg))
                Button(onClick = onUnlock) {
                    Text(stringResource(R.string.lock_unlock))
                }
                // 相关改进：无凭据时给可行动出口——跳系统设置录入后返回自动重测
                if (!hasCredential) {
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Button(onClick = onOpenSettings) {
                        Text(stringResource(R.string.lock_go_settings))
                    }
                    Text(
                        text = stringResource(R.string.lock_settings_fallback),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = JmailTokens.spacingSm),
                    )
                }
                errorText?.let { msg ->
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.error,
                    )
                }
                // 仅 debug 构建留自测逃生口（release 无此入口，避免锁死用户）
                if (com.jmail.app.BuildConfig.DEBUG) {
                    TextButton(onClick = { AppLock.unlock() }) {
                        Text(stringResource(R.string.lock_debug_skip))
                    }
                }
            }
        }
    }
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
    // 渲染兜底：当前阅读 id 不在列表（文件夹切换/刷新/批量移出/清空后）→ 不显示旧详情。
    // 列表 reload 的 loading 间隙保留原读窗（单封删除/归档的 onEmpty 既有路径不被误清）。
    if (!state.loadingThreads && state.threads.none { it.threadId == threadId }) {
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
    // F-39 无障碍：字符串在 @Composable 作用域先取值，semantics{} 内不能调 stringResource
    val labelMailbox = stringResource(R.string.tab_mailbox)
    val labelSearch = stringResource(R.string.tab_search)
    val labelSettings = stringResource(R.string.tab_settings)
    // F-20261211-39（无障碍缺陷，真机实测发现）：三个 Tab 的 icon 原本
    // `contentDescription = null` 且 NavigationBarItem 无语义标签 → 无障碍树里
    // 三个节点 bounds 全是 [0,0][0,0]：读屏器定位不到、UI 自动化也点不到
    // （真机上是靠猜物理坐标才偶尔点中）。修法：给 icon 补 contentDescription，
    // 并给每个 item 挂 testTag + Role.Tab 语义。
    NavigationBar { // 默认 80dp == mobile.bottomNavHeight（token 对齐，B6 不自定义高度）
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.MAIL,
            onClick = { onSelect(JmailRoutes.MAIL) },
            icon = { Icon(Icons.Filled.MailOutline, contentDescription = stringResource(R.string.tab_mailbox)) },
            label = { Text(stringResource(R.string.tab_mailbox)) },
            modifier = Modifier
                .testTag("tab_mailbox")
                .semantics { contentDescription = labelMailbox }
        )
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.SEARCH,
            onClick = { onSelect(JmailRoutes.SEARCH) },
            icon = { Icon(Icons.Filled.Search, contentDescription = stringResource(R.string.tab_search)) },
            label = { Text(stringResource(R.string.tab_search)) },
            modifier = Modifier
                .testTag("tab_search")
                .semantics { contentDescription = labelSearch }
        )
        NavigationBarItem(
            selected = currentRoute == JmailRoutes.SETTINGS,
            onClick = { onSelect(JmailRoutes.SETTINGS) },
            icon = { Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.tab_settings)) },
            label = { Text(stringResource(R.string.tab_settings)) },
            modifier = Modifier
                .testTag("tab_settings")
                .semantics { contentDescription = labelSettings }
        )
    }
}