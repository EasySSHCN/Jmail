package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens

/**
 * 设置中心共用行组件（docs/10 §4 #13：行高 56dp `mobile.settingRowHeight`、分组头 600 字重）。
 *
 * 提取自 SettingsScreen 原私有实现——本波新增五个子页（通知/外观/发件箱/关于/诊断）后
 * 若各页各写一份会漂移，故统一为 internal 组件；长度适配策略一并复用：
 * 右侧 summary 一律 `maxLines = 1` + Ellipsis（英/韩文长于中文，防挤爆 56dp 定高行）。
 */
@Composable
internal fun JmailGroupHeader(title: String) {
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

/** 可点击设置行：图标 + 主文本 + 右侧摘要 + chevron，命中区整行。 */
@Composable
internal fun JmailSettingRow(
    icon: ImageVector,
    label: String,
    summary: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = JmailTokens.gutterEdge),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            icon,
            contentDescription = null,
            tint = if (enabled) {
                MaterialTheme.colorScheme.onSurfaceVariant
            } else {
                MaterialTheme.colorScheme.outlineVariant
            },
        )
        Spacer(Modifier.width(JmailTokens.spacingLg))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = if (enabled) {
                MaterialTheme.colorScheme.onSurface
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant
            },
            modifier = Modifier.weight(1f),
        )
        if (summary != null) {
            Text(
                text = summary,
                style = MaterialTheme.typography.labelMedium, // 右侧摘要 xs 灰
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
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

/** 开关行：两行文案（主文本 + 摘要）+ 右侧 Switch。 */
@Composable
internal fun JmailSwitchRow(
    icon: ImageVector?,
    label: String,
    summary: String? = null,
    checked: Boolean,
    enabled: Boolean = true,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .padding(horizontal = JmailTokens.gutterEdge),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(
                icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(JmailTokens.spacingLg))
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (summary != null) {
                Text(
                    text = summary,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled)
    }
}

/** 单选行（外观/通知子页的枚举选项）。 */
@Composable
internal fun JmailRadioRow(label: String, selected: Boolean, onSelect: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(onClick = onSelect)
            .padding(horizontal = JmailTokens.gutterEdge),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        androidx.compose.material3.RadioButton(selected = selected, onClick = onSelect)
        Spacer(Modifier.width(JmailTokens.spacingSm))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = if (selected) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.onSurface
            },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun JmailSettingDivider() {
    HorizontalDivider(
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
    )
}

/** 子页顶栏 56dp：返回 + 标题（L3 推栈页统一结构）。 */
@Composable
internal fun JmailSubPageBar(title: String, onBack: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.topBarHeight)
            .padding(horizontal = JmailTokens.spacingXs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack) {
            Icon(
                Icons.AutoMirrored.Filled.ArrowBack,
                contentDescription = stringResource(R.string.cd_back),
            )
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
