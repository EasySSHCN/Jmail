package com.jmail.app.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens

/**
 * 空态体系四类（docs/10 §4 #21 / 用例4，W5-W6）：
 * 文件夹空 / 搜索无结果 / 无账户（primary 添加按钮→向导）/ 无网络（重试按钮）。
 * 插画位 = 品牌 logo 灰阶（"Jmail" 字符 onSurfaceVariant 色即灰阶语义）+ 引导按钮。
 */
enum class JmailEmptyKind { FOLDER, SEARCH, NO_ACCOUNT, NO_NETWORK }

@Composable
fun JmailEmptyState(
    kind: JmailEmptyKind,
    modifier: Modifier = Modifier,
    onPrimary: (() -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    Column(
        modifier = modifier.padding(JmailTokens.gutterEdge),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
    ) {
        Text(
            text = "Jmail",
            style = MaterialTheme.typography.headlineMedium,
            color = scheme.onSurfaceVariant, // 品牌 logo 灰阶（空态插画位语义）
        )
        when (kind) {
            JmailEmptyKind.FOLDER -> {
                EmptyTitle(stringResource(R.string.empty_folder))
            }
            JmailEmptyKind.SEARCH -> {
                EmptyTitle(stringResource(R.string.search_no_results))
            }
            JmailEmptyKind.NO_ACCOUNT -> {
                EmptyTitle(stringResource(R.string.empty_no_account_title))
                EmptyBody(stringResource(R.string.empty_no_account_body))
                if (onPrimary != null) {
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Button(onClick = onPrimary) {
                        Text(stringResource(R.string.empty_no_account_add))
                    }
                }
            }
            JmailEmptyKind.NO_NETWORK -> {
                EmptyTitle(stringResource(R.string.empty_no_network_title))
                EmptyBody(stringResource(R.string.empty_no_network_body))
                if (onPrimary != null) {
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Button(onClick = onPrimary) {
                        Text(stringResource(R.string.empty_no_network_retry))
                    }
                }
            }
        }
    }
}

@Composable
private fun EmptyTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSurface,
    )
}

@Composable
private fun EmptyBody(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
}
