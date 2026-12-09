package com.jmail.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens

/** 命令面板动作项（label 参与过滤；run 执行后由宿主关面板）。 */
data class JmailCommandAction(val label: String, val run: () -> Unit)

/**
 * 命令面板 Ctrl+K（desktop-eq，M4 候选顺延线 R-20261209-001/002）：
 * 全屏 dialog/推栈形态：顶部搜索框（自动聚焦）+ 动作列表，输入 contains 过滤，
 * Enter 执行选中项、Esc 关闭、↑↓ 换选中。
 */
@Composable
fun JmailCommandPalette(
    visible: Boolean,
    actions: List<JmailCommandAction>,
    onDismiss: () -> Unit,
) {
    if (!visible) return
    var query by remember { mutableStateOf("") }
    var selected by remember { mutableIntStateOf(0) }
    val filtered = remember(query, actions) {
        val q = query.trim()
        if (q.isEmpty()) actions
        else actions.filter { it.label.contains(q, ignoreCase = true) }
    }
    LaunchedEffect(visible) {
        query = ""
        selected = 0
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            modifier = Modifier.fillMaxSize(),
            color = MaterialTheme.colorScheme.background,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .padding(JmailTokens.spacingLg),
                verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
            ) {
                val focusRequester = remember { FocusRequester() }
                LaunchedEffect(Unit) { focusRequester.requestFocus() }
                OutlinedTextField(
                    value = query,
                    onValueChange = {
                        query = it
                        selected = 0
                    },
                    placeholder = { Text(stringResource(R.string.palette_search_hint)) },
                    singleLine = true,
                    shape = RoundedCornerShape(JmailTokens.radiusMd),
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(focusRequester)
                        .onKeyEvent { ev ->
                            if (ev.type != KeyEventType.KeyDown) return@onKeyEvent false
                            when (ev.key) {
                                Key.Escape -> {
                                    onDismiss(); true
                                }
                                Key.Enter, Key.NumPadEnter -> {
                                    filtered.getOrNull(selected)?.let { a ->
                                        onDismiss(); a.run()
                                    }
                                    true
                                }
                                Key.DirectionDown -> {
                                    selected = (selected + 1).coerceAtMost(filtered.size - 1); true
                                }
                                Key.DirectionUp -> {
                                    selected = (selected - 1).coerceAtLeast(0); true
                                }
                                else -> false
                            }
                        },
                )
                if (filtered.isEmpty()) {
                    Spacer(Modifier.height(JmailTokens.spacingXl))
                    Text(
                        text = stringResource(R.string.palette_empty),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs),
                    ) {
                        itemsIndexed(filtered, key = { i, a -> "$i-${a.label}" }) { index, action ->
                            val isSel = index == selected
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(
                                        if (isSel) MaterialTheme.colorScheme.surfaceVariant
                                        else MaterialTheme.colorScheme.background,
                                        RoundedCornerShape(JmailTokens.radiusMd),
                                    )
                                    .clickable {
                                        onDismiss()
                                        action.run()
                                    }
                                    .padding(
                                        horizontal = JmailTokens.spacingLg,
                                        vertical = JmailTokens.spacingMd,
                                    ),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = action.label,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = if (isSel) MaterialTheme.colorScheme.primary
                                    else MaterialTheme.colorScheme.onSurface,
                                    modifier = Modifier.weight(1f),
                                )
                                Icon(
                                    Icons.Filled.ChevronRight,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
