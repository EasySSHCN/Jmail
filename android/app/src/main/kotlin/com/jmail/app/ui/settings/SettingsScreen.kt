package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.theme.JmailTokens

/**
 * 设置 Tab（docs/10 §4 #13：分组列表形态——行 56dp `mobile.settingRowHeight`、
 * 分组头 600 字重；子页推栈随 W5+ 波）。本波接线：「账户管理」行 → 账户向导（内测口径），
 * 并显示当前账户数摘要；「列表手势」开关行（W5-W6：PrefsStore 持久化，默认开，§5.1）。
 */
@Composable
fun SettingsScreen(repo: MailRepository, onOpenWizard: () -> Unit) {
    val state by repo.state.collectAsState()
    val context = LocalContext.current
    var gesturesOn by remember { mutableStateOf(PrefsStore.gesturesEnabled(context)) }
    LazyColumn(modifier = Modifier.fillMaxSize()) {
        // ===== 分组：常用（分组头 600）=====
        item { GroupHeader(stringResource(R.string.settings_group_common)) }
        item { SettingRow(Icons.Filled.Notifications, stringResource(R.string.settings_row_notifications)) }
        item { SettingRow(Icons.Filled.Palette, stringResource(R.string.settings_row_appearance)) }
        item {
            // 列表手势开关（docs/10 §5.1：默认开；关时长按 = 等价动作菜单）
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(JmailTokens.settingRowHeight)
                    .padding(horizontal = JmailTokens.gutterEdge),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.Filled.TouchApp,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.width(JmailTokens.spacingLg))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = stringResource(R.string.settings_row_gestures),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                    Text(
                        text = stringResource(R.string.settings_gestures_summary),
                        style = MaterialTheme.typography.labelMedium, // xs 灰
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = gesturesOn,
                    onCheckedChange = { v ->
                        gesturesOn = v
                        PrefsStore.setGesturesEnabled(context, v)
                    },
                )
            }
        }
        item { Divider() }
        // ===== 分组：账户（真数据摘要：N 个账户；账户管理 → 向导）=====
        item { GroupHeader(stringResource(R.string.settings_group_account)) }
        item {
            SettingRow(
                Icons.Filled.Person,
                stringResource(R.string.settings_row_accounts),
                summary = state.accounts.size.toString(),
                onClick = onOpenWizard,
            )
        }
        item { SettingRow(Icons.Filled.Settings, stringResource(R.string.settings_row_outbox)) }
        item { Divider() }
        // ===== 分组：关于 =====
        item { GroupHeader(stringResource(R.string.settings_group_about)) }
        item { SettingRow(Icons.Filled.Info, stringResource(R.string.settings_row_about)) }
        item { SettingRow(Icons.Filled.Notifications, stringResource(R.string.settings_row_diagnostics)) }
    }
}

@Composable
private fun GroupHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleMedium, // base 14 + 600 字重纪律
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier
            .fillMaxWidth()
            .padding(
                horizontal = JmailTokens.gutterEdge,
                vertical = JmailTokens.spacingMd,
            ),
    )
}

/** 设置行：高 56dp（settingRowHeight），图标 + 文字 + 右侧摘要/chevron，命中区全行。 */
@Composable
private fun SettingRow(
    icon: ImageVector,
    label: String,
    summary: String? = null,
    onClick: () -> Unit = {},
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(onClick = onClick)
            .padding(horizontal = JmailTokens.gutterEdge),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(JmailTokens.spacingLg))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        if (summary != null) {
            Text(
                text = summary,
                style = MaterialTheme.typography.labelMedium, // 右侧摘要 xs 灰
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
        }
        Icon(
            Icons.AutoMirrored.Filled.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun Divider() {
    HorizontalDivider(
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
    )
}
