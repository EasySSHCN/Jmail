package com.jmail.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DoneAll
import androidx.compose.material.icons.filled.DriveFileMove
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.MarkEmailRead
import androidx.compose.material.icons.filled.MarkEmailUnread
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.StarBorder
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens

/**
 * 批量操作条（docs/10 §5.2，W5-W6）：surface 底 + 1px 顶描边 + 导航条 padding；
 * 左端「已选 N」xs + 全选本页；固定动作：已读/未读切换、星标、归档、删除、移动、
 * 更多（菜单：垃圾/标星切换）；窄屏动作横滑兜底（C10：默认不横滑，溢出仅兜底）。
 */
@Composable
fun JmailBatchBar(
    count: Int,
    allPageSelected: Boolean,
    anyUnread: Boolean,
    anyUnstarred: Boolean,
    onSelectAllPage: () -> Unit,
    onToggleReadUnread: () -> Unit,
    onStar: () -> Unit,
    onArchive: () -> Unit,
    onDelete: () -> Unit,
    onMove: () -> Unit,
    onJunk: () -> Unit,
) {
    var moreOpen by remember { mutableStateOf(false) }
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.surface,
        tonalElevation = 0.dp,
    ) {
        Column {
            // 1px 顶描边（border）
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(MaterialTheme.colorScheme.outlineVariant),
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding() // 安全区 padding（§5.2）
                    .heightIn(min = 56.dp) // 命中区裕量（touchTargetMin 44 之上）
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = JmailTokens.spacingSm),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs),
            ) {
                Text(
                    text = stringResource(R.string.batch_selected_count, count),
                    style = MaterialTheme.typography.labelMedium, // xs
                    color = MaterialTheme.colorScheme.primary,
                    maxLines = 1, // 英/韩文计数文案长于中文：单行省略（行内 horizontalScroll 兜底之外的双保险）
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(start = JmailTokens.spacingSm),
                )
                IconButton(onClick = onSelectAllPage) {
                    Icon(
                        Icons.Filled.DoneAll,
                        contentDescription = stringResource(R.string.cd_batch_select_all),
                        tint = if (allPageSelected) MaterialTheme.colorScheme.primary
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onToggleReadUnread) {
                    Icon(
                        if (anyUnread) Icons.Filled.MarkEmailRead else Icons.Filled.MarkEmailUnread,
                        contentDescription = stringResource(R.string.cd_batch_toggle_read),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onStar) {
                    Icon(
                        Icons.Filled.StarBorder,
                        contentDescription = stringResource(R.string.cd_batch_star),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onArchive) {
                    Icon(
                        Icons.Filled.Archive,
                        contentDescription = stringResource(R.string.cd_batch_archive),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onDelete) {
                    Icon(
                        Icons.Filled.Delete,
                        contentDescription = stringResource(R.string.cd_batch_delete),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onMove) {
                    Icon(
                        Icons.Filled.DriveFileMove,
                        contentDescription = stringResource(R.string.cd_batch_move),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Box {
                    IconButton(onClick = { moreOpen = true }) {
                        Icon(
                            Icons.Filled.MoreVert,
                            contentDescription = stringResource(R.string.cd_batch_more),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    DropdownMenu(expanded = moreOpen, onDismissRequest = { moreOpen = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.batch_junk)) },
                            onClick = {
                                moreOpen = false
                                onJunk()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.batch_star)) },
                            onClick = {
                                moreOpen = false
                                onStar()
                            },
                        )
                    }
                }
                Spacer(Modifier.width(JmailTokens.spacingSm))
            }
        }
    }
}
