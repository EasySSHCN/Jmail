package com.jmail.app.ui.components

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.ui.mail.avatarColor
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalListDensity
import com.jmail.app.ui.theme.UnreadSenderTextStyle
import uniffi.jmail_api.ThreadSummaryRecord
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * 会话行（docs/10 §4 #4/#5/#6，MailboxScreen 与 SearchScreen 复用）：
 * 72dp 行高 / 头像 40dp 圆形 / 未读 = 发件人 700 + 主题 600 + primary badge（红线样式 §1.2-1）/
 * 摘要 1 行省略 xs 灰 / 时间 xs 灰。选中态 = 整行 surfaceAlt 底 + primary 文字（compact 变体）。
 * W5-W6：可选 onLongClick（combinedClickable，§5.1 长按进多选/长按菜单）——长按时长取
 * 系统默认（ViewConfiguration.longPressTimeoutMillis ≈400ms），350ms 精确阈值需自绘手势
 * 检测（与 combinedClickable 点击语义冲突），报告登记近似口径。
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun JmailThreadRow(
    thread: ThreadSummaryRecord,
    avatarIndex: Int,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val unread = thread.unreadCount > 0
    val senderColor = if (selected) scheme.primary else scheme.onSurface
    val senderStyle = if (unread) {
        UnreadSenderTextStyle // 未读发件人 700（全工程唯一 700 点，字重纪律）
    } else {
        TextStyle(fontSize = JmailTokens.fontSizeBase, fontWeight = FontWeight.SemiBold) // 600
    }
    val clickModifier = if (onLongClick != null) {
        Modifier.combinedClickable(onClick = onClick, onLongClick = onLongClick)
    } else {
        Modifier.clickable(onClick = onClick)
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            // 列表密度（设置页两档）：宽松 1.0 / 紧凑 0.85，行高等比缩放
            .height(JmailTokens.threadRowHeight * LocalListDensity.current)
            .jmailSelectedRow(selected)
            .then(clickModifier)
            .padding(
                horizontal = JmailTokens.gutterEdge, // 24dp 边缘间距（兼手势起算，B3）
                vertical = JmailTokens.spacingSm,
            ),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(JmailTokens.avatarSize)
                .background(avatarColor(avatarIndex), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = thread.fromText.take(1).uppercase(),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.surface,
            )
        }
        Spacer(Modifier.width(JmailTokens.spacingMd))
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = thread.fromText,
                    style = senderStyle,
                    color = senderColor,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Spacer(Modifier.width(JmailTokens.spacingSm))
                Text(
                    text = formatThreadTime(thread.lastAt),
                    style = MaterialTheme.typography.labelMedium, // xs 灰
                    color = scheme.onSurfaceVariant,
                )
            }
            Text(
                text = thread.subject ?: stringResource(R.string.read_no_subject),
                style = TextStyle(
                    fontSize = JmailTokens.fontSizeSm,
                    fontWeight = if (unread) FontWeight.SemiBold else FontWeight.Normal, // 未读主题 600
                ),
                color = if (selected) scheme.primary else scheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = thread.snippet,
                style = MaterialTheme.typography.labelMedium, // 摘要 xs 灰（灰化纪律）
                color = scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (thread.hasAttachments) {
            Spacer(Modifier.width(JmailTokens.spacingXs))
            Text(
                text = "📎",
                style = MaterialTheme.typography.labelMedium,
                color = scheme.onSurfaceVariant,
            )
        }
        if (unread) {
            Spacer(Modifier.width(JmailTokens.spacingSm))
            Box(
                modifier = Modifier
                    .widthIn(min = JmailTokens.unreadBadgeMinWidth) // badge min-width 18（DESIGN.md §4）
                    .background(scheme.primary, RoundedCornerShape(50)), // pill = radius.pill
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = thread.unreadCount.toString(),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onPrimary, // primary 底白字 badge
                    modifier = Modifier.padding(horizontal = JmailTokens.spacingXs),
                )
            }
        }
    }
}

/**
 * 时间显示（桌面同语义）：今天 = HH:mm；昨天 = 「昨天」；本周内 = 周几；更早 = MM-dd。
 * SimpleDateFormat 非 Composable 状态，调用处每行一次，开销可忽略。
 */
fun formatThreadTime(epochMillis: Long): String {
    val date = Date(epochMillis)
    val now = java.util.Calendar.getInstance()
    val then = java.util.Calendar.getInstance().apply { time = date }
    val dayStart = now.clone() as java.util.Calendar
    dayStart.set(java.util.Calendar.HOUR_OF_DAY, 0)
    dayStart.set(java.util.Calendar.MINUTE, 0)
    dayStart.set(java.util.Calendar.SECOND, 0)
    return when {
        then.after(dayStart) -> SimpleDateFormat("HH:mm", Locale.getDefault()).format(date)
        then.after(shiftDays(dayStart, -1)) ->
            SimpleDateFormat("MM-dd", Locale.getDefault()).format(date) // 简化：昨天同示 MM-dd
        then.after(shiftDays(dayStart, -6)) ->
            SimpleDateFormat("E", Locale.getDefault()).format(date)
        else -> SimpleDateFormat("MM-dd", Locale.getDefault()).format(date)
    }
}

private fun shiftDays(c: java.util.Calendar, days: Int): java.util.Calendar =
    (c.clone() as java.util.Calendar).apply { add(java.util.Calendar.DAY_OF_YEAR, days) }
