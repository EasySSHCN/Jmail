package com.jmail.app.ui.search

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.components.JmailThreadRow
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch

/**
 * 搜索 Tab（docs/10 §5.4 compact，开发阶段 开发阶段 真数据）：
 * 常驻搜索框（自动聚焦）→ 语法 chips 横滑（from:/to:/subject:/has:attachment，点击插入，
 * 语法与 docs/07 核心语法对齐）→ 300ms 防抖 searchThreads（全账户 accountId=null）→
 * 结果列表复用会话行组件 72px（§4 #4）→ 空态/无结果态（设计项）。
 * 历史记录/在结果中筛选 chip 行：内测后置（报告登记）。
 */
@Composable
fun SearchScreen(
    repo: MailRepository,
    onOpenThread: (Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<uniffi.jmail_api.ThreadSummaryRecord>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }
    var searched by remember { mutableStateOf(false) }

    // 300ms 防抖（docs/10 §5.4；核心 FTS5 移动端 P95 ≤200ms 对齐 01 §2.2）
    LaunchedEffect(query) {
        val q = query.trim()
        if (q.isEmpty()) {
            results = emptyList()
            searched = false
            return@LaunchedEffect
        }
        searching = true
        kotlinx.coroutines.delay(300)
        val hit = repo.searchThreads(q)
        results = hit
        searched = true
        searching = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = JmailTokens.gutterEdge),
    ) {
        Spacer(Modifier.height(JmailTokens.spacingLg))
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text(stringResource(R.string.search_query_hint)) },
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
            singleLine = true,
            shape = RoundedCornerShape(JmailTokens.radiusMd),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(JmailTokens.spacingSm))

        // 语法提示 chips 横滑（点击插入搜索框尾部；与 core 支持的字段语法逐一对应：
        // from: / to: / subject: / has:attachment / is:unread — core 对未知键返回明确错误）
        val chips = listOf(
            stringResource(R.string.search_chip_from),
            stringResource(R.string.search_chip_to),
            stringResource(R.string.search_chip_subject),
            stringResource(R.string.search_chip_attach),
            stringResource(R.string.search_chip_unread),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
        ) {
            chips.forEach { chip ->
                Text(
                    text = chip,
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.primary,
                    modifier = Modifier
                        .background(scheme.surfaceVariant, RoundedCornerShape(JmailTokens.radiusPill))
                        .clickable {
                            query = if (query.isBlank()) "$chip" else "$query $chip"
                        }
                        .padding(horizontal = JmailTokens.spacingMd, vertical = JmailTokens.spacingXs),
                )
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingMd))

        when {
            // 空态（未搜索）
            query.isBlank() -> {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(
                        text = stringResource(R.string.search_empty),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            // 搜索中
            searching && results.isEmpty() -> {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(
                        text = stringResource(R.string.list_loading),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            // 无结果态（设计项）
            searched && results.isEmpty() -> {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(
                        text = stringResource(R.string.search_no_results),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            // 结果列表（会话行复用，点结果推入阅读页；返回保持搜索状态由 Tab restoreState 承载）
            else -> {
                LazyColumn(modifier = Modifier.fillMaxSize()) {
                    itemsIndexed(results, key = { _, it -> it.threadId }) { index, thread ->
                        JmailThreadRow(
                            thread = thread,
                            avatarIndex = index,
                            selected = false,
                            onClick = { onOpenThread(thread.threadId) },
                        )
                    }
                    item { Spacer(Modifier.height(JmailTokens.spacingXl)) }
                }
            }
        }
    }
}
