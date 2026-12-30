package com.jmail.app.ui.nav

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddCircle
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Inbox
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.jmail.app.R
import com.jmail.app.data.AccountOrder
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.JmailBrandRow
import com.jmail.app.ui.components.jmailSelectedRow
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.delay
import uniffi.jmail_model.SpecialUse
import kotlin.math.roundToInt

/**
 * 抽屉内容（docs/10 §2.2，承接 Windows 左栏，开发阶段 开发阶段 真数据）：
 * 品牌区（规范 8 双 Text）→ 聚合收件箱（currentFolderId=null 选中）→ 逐账户分组头
 * （displayName/email 600 字重）→ 该账户文件夹树（缩进 2×lg；specialUse 图标语义）→
 * 底部固定项：添加账户 + 设置入口。
 * 行高全部 drawerRowHeight 44dp；选中行 = surfaceAlt 底 + primary 文字 + 600（§2.2）。
 * 开发阶段：内容抽取为 [JmailDrawerTree]，compact/medium 抽屉与 expanded 常驻左栏（220dp）
 * 复用同一组件（docs/10 §3：「抽屉中的树提升为常驻左栏」）。
 */
@Composable
fun JmailDrawerContent(
    repo: MailRepository,
    onOpenSettings: () -> Unit,
    onOpenWizard: () -> Unit,
    onSelectFolder: (Long?) -> Unit,
    /** 已达账户上限（limit >= 0 且 used >= limit）：添加入口改文案并导向 VIP 页。 */
    accountLimitReached: Boolean = false,
) {
    ModalDrawerSheet {
        JmailDrawerTree(
            repo = repo,
            onOpenSettings = onOpenSettings,
            onOpenWizard = onOpenWizard,
            onSelectFolder = onSelectFolder,
            accountLimitReached = accountLimitReached,
        )
    }
}

/**
 * 抽屉树本体（无 ModalDrawerSheet 壳）：expanded 常驻左栏直接嵌入 Surface。
 *
 * 0.8.25 账号拖拽排序交互口径（四语 + 无障碍）：
 *  - 每个「账号头 + 展开的 folders」为一组；**只有账号头**响应长按拖拽，文件夹条目不可拖拽、
 *    不可跨账号落位（组整体移动，folders 由 `folders.groupBy { accountId }` 按组内顺序跟随）；
 *  - 短按账号头 = 回聚合收件箱（既有行为）；
 *  - 长按账号头进入拖拽 → 触感反馈 + 整组浮起（translationY/scale/shadow）+ 目标位置插入线；
 *    松手提交新顺序（`repo.reorderAccounts` → `account_order_v1` 落盘）；
 *  - 长按后未移动即松手 = 取消（不改顺序）；拖拽结束会消费 up，clickable 不触发，避免松手误触；
 *  - 语义：账号头 contentDescription + stateDescription（第 X 位/共 N 位），
 *    上移/下移自定义无障碍动作；拖动中与落定后的状态文字走 liveRegion 播报。
 *  - 顺序状态在 [MailRepository.UiState.accounts] 一份投影里；重排只换 accounts 顺序，
 *    不改 currentFolderId/currentFolderAccountId/folders（选中与展开不丢）。
 */
@Composable
fun JmailDrawerTree(
    repo: MailRepository,
    onOpenSettings: () -> Unit,
    onOpenWizard: () -> Unit,
    onSelectFolder: (Long?) -> Unit,
    accountLimitReached: Boolean = false,
) {
    // 「添加账户」入口的显示跟有效账户上限走（VIP 方案 §9.4 / §3.6）：
    // 已达上限时不再假装能「添加」，改成「已达上限 · 开通 VIP」（点击由 JmailApp 的
    // openWizardGuarded 改道 VIP 页）；limit = -1（不限）时永远走正常文案。
    val addAccountLabel = stringResource(
        if (accountLimitReached) R.string.vip_wall_add_locked else R.string.empty_no_account_add,
    )
    val state by repo.state.collectAsState()

    // ===== 0.8.25 账号拖拽排序：仅 UI 临时状态，松手才提交给 repo/持久化 =====
    val accountIds = remember(state.accounts) { state.accounts.map { it.id } }
    var dragId by remember { mutableStateOf<Long?>(null) }
    var dragOffsetY by remember { mutableFloatStateOf(0f) }
    var dropIndex by remember { mutableIntStateOf(-1) }
    val groupBounds = remember { mutableStateMapOf<Long, Rect>() }
    val haptics = LocalHapticFeedback.current
    val density = LocalDensity.current
    // 落定后的短暂状态提示（id 与 1 基位置）；拖动中为 null，2.5s 后自动清
    var movedNotice by remember { mutableStateOf<Pair<Long, Int>?>(null) }
    LaunchedEffect(movedNotice) {
        val notice = movedNotice ?: return@LaunchedEffect
        delay(2500)
        if (movedNotice == notice) movedNotice = null
    }
    // 账号列表被外部刷新（删除/改名/同步）时，清理失效的拖动状态
    LaunchedEffect(accountIds) {
        val d = dragId
        if (d != null && d !in accountIds) {
            dragId = null
            dragOffsetY = 0f
            dropIndex = -1
        }
        val moved = movedNotice
        if (moved != null && moved.first !in accountIds) movedNotice = null
    }

    fun displayNameOf(id: Long): String {
        val acc = state.accounts.firstOrNull { it.id == id } ?: return ""
        return acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState()),
        ) {
            // 品牌区：LOGO + J + mail 双 Text（规范 8，JmailBrandRow 内自检）
            JmailBrandRow()
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

            // 聚合收件箱（currentFolderId=null 时选中：surfaceAlt 底 + primary 文字）
            DrawerRow(
                icon = { Icon(Icons.Filled.Inbox, contentDescription = null) },
                label = stringResource(R.string.drawer_inbox),
                count = null,
                selected = state.currentFolderId == null,
                indent = false,
                onClick = { onSelectFolder(null) },
            )

            // 账户分组 + 文件夹树（真数据：listAccounts × listFolders）
            val foldersByAccount = state.folders.groupBy { it.accountId }
            Box(modifier = Modifier.fillMaxWidth()) {
                Column(modifier = Modifier.fillMaxWidth()) {
                    for (account in state.accounts) {
                        val name = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
                        val position = accountIds.indexOf(account.id) + 1
                        val total = accountIds.size
                        val dragging = dragId == account.id
                        val positionDesc = stringResource(R.string.drawer_account_position, position, total)
                        val headerCd = stringResource(R.string.drawer_account_header_cd, name, position, total)
                        val moveUpLabel = stringResource(R.string.drawer_account_move_up)
                        val moveDownLabel = stringResource(R.string.drawer_account_move_down)

                        // 账号组（账号头 + 其 folders）作为整体移动
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .zIndex(if (dragging) 1f else 0f)
                                .graphicsLayer {
                                    if (dragging) {
                                        translationY = dragOffsetY
                                        scaleX = 1.02f
                                        scaleY = 1.02f
                                        shadowElevation = 12.dp.toPx()
                                        shape = RoundedCornerShape(JmailTokens.radiusLg)
                                        clip = true
                                        alpha = 0.96f
                                    }
                                }
                                .background(
                                    if (dragging) MaterialTheme.colorScheme.surface else Color.Transparent,
                                    RoundedCornerShape(JmailTokens.radiusLg),
                                )
                                .onGloballyPositioned { coords ->
                                    // 拖动中的组带 translationY：不覆盖它的基准 bounds（它用拖动开始前的值）
                                    if (dragId != account.id) {
                                        val b = coords.boundsInParent()
                                        if (groupBounds[account.id] != b) groupBounds[account.id] = b
                                    }
                                },
                        ) {
                            // 账号头：短按 = 回聚合收件箱（既有行为）；长按 = 进入拖拽
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onSelectFolder(null) }
                                    .pointerInput(account.id, accountIds) {
                                        detectDragGesturesAfterLongPress(
                                            onDragStart = {
                                                dragId = account.id
                                                dragOffsetY = 0f
                                                dropIndex = accountIds.indexOf(account.id)
                                                movedNotice = null
                                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                            },
                                            onDrag = { change, dragAmount ->
                                                change.consume()
                                                dragOffsetY += dragAmount.y
                                                val dragged = dragId
                                                val own = dragged?.let { groupBounds[it] }
                                                if (dragged != null && own != null) {
                                                    val center = own.top + own.height / 2f + dragOffsetY
                                                    val others = accountIds
                                                        .filter { it != dragged }
                                                        .mapNotNull { id ->
                                                            groupBounds[id]?.let { b -> b.top + b.height / 2f }
                                                        }
                                                    if (others.size == accountIds.size - 1) {
                                                        dropIndex = AccountOrder.dropIndex(others, center)
                                                    }
                                                }
                                            },
                                            onDragEnd = {
                                                val dragged = dragId
                                                val target = dropIndex
                                                dragId = null
                                                dragOffsetY = 0f
                                                dropIndex = -1
                                                if (dragged != null && target in accountIds.indices) {
                                                    val from = accountIds.indexOf(dragged)
                                                    val next = AccountOrder.move(accountIds, from, target)
                                                    if (next != accountIds) {
                                                        repo.reorderAccounts(next)
                                                        movedNotice = dragged to (target + 1)
                                                    }
                                                }
                                            },
                                            onDragCancel = {
                                                dragId = null
                                                dragOffsetY = 0f
                                                dropIndex = -1
                                            },
                                        )
                                    }
                                    .semantics(mergeDescendants = true) {
                                        contentDescription = headerCd
                                        stateDescription = positionDesc
                                        val idx = accountIds.indexOf(account.id)
                                        val actions = ArrayList<CustomAccessibilityAction>(2)
                                        if (total > 1 && idx > 0) {
                                            actions += CustomAccessibilityAction(moveUpLabel) {
                                                val next = AccountOrder.moveId(accountIds, account.id, idx - 1)
                                                if (next != accountIds) {
                                                    repo.reorderAccounts(next)
                                                    movedNotice = account.id to idx
                                                }
                                                true
                                            }
                                        }
                                        if (total > 1 && idx in 0 until total - 1 && idx >= 0) {
                                            actions += CustomAccessibilityAction(moveDownLabel) {
                                                val next = AccountOrder.moveId(accountIds, account.id, idx + 1)
                                                if (next != accountIds) {
                                                    repo.reorderAccounts(next)
                                                    movedNotice = account.id to (idx + 2)
                                                }
                                                true
                                            }
                                        }
                                        if (actions.isNotEmpty()) customActions = actions
                                    }
                                    .padding(
                                        horizontal = JmailTokens.spacingLg,
                                        vertical = JmailTokens.spacingSm,
                                    ),
                            ) {
                                Text(
                                    text = name,
                                    style = MaterialTheme.typography.titleMedium, // base 14 + 600
                                    color = MaterialTheme.colorScheme.onSurface,
                                    maxLines = 1, // displayName/email 长于行宽时单行省略（英文邮箱地址 1.5~2.5 倍宽）
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            for (folder in foldersByAccount[account.id].orEmpty()) {
                                DrawerRow(
                                    icon = { Icon(folderIcon(folder.specialUse), contentDescription = null) },
                                    label = folder.displayName,
                                    count = null, // 未读数投影 开发阶段+ 接 folderStats/IDLE
                                    selected = state.currentFolderId == folder.id,
                                    indent = true,
                                    onClick = { onSelectFolder(folder.id) },
                                )
                            }
                        }
                    }
                }

                // 插入位置反馈线（拖动中显示在目标落点处；不改布局，仅叠加绘制）
                val draggingNow = dragId
                if (draggingNow != null && dropIndex >= 0) {
                    val others = accountIds.filter { it != draggingNow }
                    val lineY = insertionLineY(others, dropIndex, groupBounds)
                    if (lineY != null) {
                        val lineHeightPx = with(density) { 2.dp.roundToPx() }
                        Box(
                            modifier = Modifier
                                .offset { IntOffset(0, lineY.roundToInt() - lineHeightPx / 2) }
                                .padding(horizontal = JmailTokens.spacingLg)
                                .fillMaxWidth()
                                .height(2.dp)
                                .background(
                                    MaterialTheme.colorScheme.primary,
                                    RoundedCornerShape(JmailTokens.radiusSm),
                                ),
                        )
                    }
                }
            }
            if (state.accounts.isEmpty()) {
                DrawerRow(
                    icon = { Icon(Icons.Filled.AddCircle, contentDescription = null) },
                    label = addAccountLabel,
                    count = null,
                    selected = false,
                    indent = false,
                    onClick = onOpenWizard,
                )
            }

            Spacer(Modifier.weight(1f))

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            // 底部固定项：添加账户 + 设置入口
            DrawerRow(
                icon = { Icon(Icons.Filled.AddCircle, contentDescription = null) },
                label = addAccountLabel,
                count = null,
                selected = false,
                indent = false,
                onClick = onOpenWizard,
            )
            DrawerRow(
                icon = { Icon(Icons.Filled.Settings, contentDescription = null) },
                label = stringResource(R.string.drawer_settings),
                count = null,
                selected = false,
                indent = false,
                onClick = onOpenSettings,
            )
            Spacer(Modifier.height(JmailTokens.spacingSm))
            Box(Modifier.navigationBarsPadding())
        }

        // 拖拽状态/落定提示（liveRegion 播报给 TalkBack；视觉上为底部 primary 胶囊）
        val moving = dragId
        val notice = movedNotice
        val statusText: String? = if (moving != null) {
            stringResource(
                R.string.drawer_account_moving,
                displayNameOf(moving),
                (dropIndex + 1).coerceAtLeast(1),
            )
        } else if (notice != null) {
            stringResource(
                R.string.drawer_account_moved,
                displayNameOf(notice.first),
                notice.second,
            )
        } else {
            null
        }
        if (statusText != null) {
            Text(
                text = statusText,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onPrimary,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = JmailTokens.spacingXl)
                    .background(
                        MaterialTheme.colorScheme.primary.copy(alpha = 0.92f),
                        RoundedCornerShape(JmailTokens.radiusPill),
                    )
                    .padding(horizontal = JmailTokens.spacingMd, vertical = JmailTokens.spacingXs)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
    }
}

/**
 * 目标落点对应的插入线 y（像素，相对账号区容器顶部）：
 * 0 → 第一组上沿；末尾 → 最后一组下沿；中间 → 前后两组间隙中线。
 */
private fun insertionLineY(others: List<Long>, dropIndex: Int, bounds: Map<Long, Rect>): Float? {
    if (others.isEmpty()) return null
    if (dropIndex <= 0) return bounds[others.first()]?.top
    if (dropIndex >= others.size) return bounds[others.last()]?.bottom
    val prev = bounds[others[dropIndex - 1]] ?: return null
    val next = bounds[others[dropIndex]] ?: return null
    return (prev.bottom + next.top) / 2f
}

/** specialUse → 语义图标（Inbox 用 Inbox，其余统一 Folder；零新增资源）。 */
private fun folderIcon(use: SpecialUse?): ImageVector =
    if (use == SpecialUse.INBOX) Icons.Filled.Inbox else Icons.Filled.Folder

/** 抽屉行：高 44dp（drawerRowHeight），选中 surfaceAlt + primary 文字 + 600，count 右侧 xs 灰。 */
@Composable
private fun DrawerRow(
    icon: @Composable () -> Unit,
    label: String,
    count: String?,
    selected: Boolean,
    indent: Boolean,
    onClick: () -> Unit,
) {
    val contentColor =
        if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.drawerRowHeight)
            .jmailSelectedRow(selected)
            .clickable(onClick = onClick)
            .padding(horizontal = if (indent) JmailTokens.spacingXl + JmailTokens.spacingLg else JmailTokens.spacingLg),
        contentAlignment = Alignment.CenterStart,
    ) {
        androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically) {
            icon()
            Spacer(Modifier.width(JmailTokens.spacingMd))
            Text(
                text = label,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal, // 选中行 600（§2.2）
                color = contentColor,
                maxLines = 1,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            Spacer(Modifier.weight(1f))
            if (count != null) {
                Text(
                    text = count,
                    style = MaterialTheme.typography.labelMedium, // xs 12
                    color = MaterialTheme.colorScheme.onSurfaceVariant, // 右侧 count 灰
                )
            }
        }
    }
}
