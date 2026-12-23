package com.jmail.app.ui.nav

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.JmailBrandRow
import com.jmail.app.ui.components.jmailSelectedRow
import com.jmail.app.ui.theme.JmailTokens
import uniffi.jmail_model.SpecialUse

/**
 * 抽屉内容（docs/10 §2.2，承接 Windows 左栏，M2 W3-W4 真数据）：
 * 品牌区（红线 8 双 Text）→ 聚合收件箱（currentFolderId=null 选中）→ 逐账户分组头
 * （displayName/email 600 字重）→ 该账户文件夹树（缩进 2×lg；specialUse 图标语义）→
 * 底部固定项：添加账户 + 设置入口。
 * 行高全部 drawerRowHeight 44dp；选中行 = surfaceAlt 底 + primary 文字 + 600（§2.2）。
 * W5-W6：内容抽取为 [JmailDrawerTree]，compact/medium 抽屉与 expanded 常驻左栏（220dp）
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

/** 抽屉树本体（无 ModalDrawerSheet 壳）：expanded 常驻左栏直接嵌入 Surface。 */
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
    Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .verticalScroll(rememberScrollState()),
        ) {
            // 品牌区：LOGO + J + mail 双 Text（红线 8，JmailBrandRow 内自检）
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
            for (account in state.accounts) {
                val name = account.displayName?.takeIf { it.isNotBlank() } ?: account.email
                Text(
                    text = name,
                    style = MaterialTheme.typography.titleMedium, // base 14 + 600
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1, // displayName/email 长于行宽时单行省略（英文邮箱地址 1.5~2.5 倍宽）
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onSelectFolder(null) } // 账户头点击回聚合收件箱（内测简化）
                        .padding(
                            horizontal = JmailTokens.spacingLg,
                            vertical = JmailTokens.spacingSm,
                        ),
                )
                for (folder in foldersByAccount[account.id].orEmpty()) {
                    DrawerRow(
                        icon = { Icon(folderIcon(folder.specialUse), contentDescription = null) },
                        label = folder.displayName,
                        count = null, // 未读数投影 W5+ 接 folderStats/IDLE
                        selected = state.currentFolderId == folder.id,
                        indent = true,
                        onClick = { onSelectFolder(folder.id) },
                    )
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
