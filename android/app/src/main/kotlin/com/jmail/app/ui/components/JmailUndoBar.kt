package com.jmail.app.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.delay

/**
 * 撤销提示条（docs/10 §5.6，W5-W6 交互波）：
 * surfaceAlt 底 + pill 形（radius.pill）+「撤销」primary 文字按钮；5s 自动消失。
 * 摆放：底部导航条/批量条上方 8dp（宿主 bottomBar Column 顺序保证）；存在期间 FAB
 * 经 Scaffold bottomBar 自动避让。core 无专用 undo → 撤销 = 反向 moveMessage（repo 注释）。
 */
@Composable
fun JmailUndoBar(
    entry: MailRepository.UndoEntry,
    modifier: Modifier = Modifier,
    onUndo: () -> Unit,
    onDismiss: () -> Unit,
) {
    // 5s 自动消失（§5.6 窗口；换条目即重置计时）
    LaunchedEffect(entry) {
        delay(5000)
        onDismiss()
    }
    Surface(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = JmailTokens.spacingLg),
        shape = RoundedCornerShape(JmailTokens.radiusPill),
        color = MaterialTheme.colorScheme.surfaceVariant, // surfaceAlt（tokens 槽位）
        tonalElevation = 0.dp,
        shadowElevation = 2.dp, // toast 类允许阴影（DESIGN.md §6：modal 与 toast）
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = JmailTokens.touchTargetMin)
                .padding(horizontal = JmailTokens.spacingLg, vertical = JmailTokens.spacingXs),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = stringResource(entry.labelRes, entry.count),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            TextButton(onClick = onUndo) {
                Text(
                    text = stringResource(R.string.undo_action),
                    color = MaterialTheme.colorScheme.primary, // 撤销 primary 文字按钮
                )
            }
        }
    }
}
