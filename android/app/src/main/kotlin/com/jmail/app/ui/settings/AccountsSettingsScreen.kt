package com.jmail.app.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_model.AuthType

/**
 * 账户管理子页（R-20261214-001：Android「删除账户 / 重新授权」入口接线）。
 *
 * 三端一致性专项（与 Windows SettingsView W14 R-093① 同口径、鸿蒙 R-20261214-002 同批）：
 * - 删除账户：全账户类型可用（core delete_account purge=false，软删 + 本机缓存清除，
 *   服务器邮件不受影响）；二次确认对话框 + 后果文案；
 * - 重新授权：新凭据覆盖（core update_account_secret，core 内连通性分探 → 落盘）。
 *   仅 PASSWORD / APP_PASSWORD 账户显示——O_AUTH2 需浏览器授权流程，Android 端 core
 *   尚未接入（wizard_preset_oauth2_hint 同口径），按需求「无该能力的账户类型只显示适用项」隐藏。
 *
 * 数据面全部走 core 门面（红线 2）：repo.deleteAccount / repo.updateAccountSecret。
 * 结果反馈走 repo.notify（UiEvent.Notice → 全局 Snackbar）；失败经 emitFailure 上报。
 * 无障碍：每个动作挂 testTag + contentDescription 在可点击节点上（案例库判据）。
 */
@Composable
fun AccountsSettingsScreen(repo: MailRepository, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    val state by repo.state.collectAsState()

    var deleteTarget by remember { mutableStateOf<AccountSummaryRecord?>(null) }
    var reauthTarget by remember { mutableStateOf<AccountSummaryRecord?>(null) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.settings_row_accounts), onBack = onBack)

        if (state.accounts.isEmpty()) {
            HintText(stringResource(R.string.identity_no_account))
            return@Column
        }

        state.accounts.forEach { acc ->
            AccountRow(
                account = acc,
                onDelete = { deleteTarget = acc },
                onReauth = { reauthTarget = acc },
            )
            JmailSettingDivider()
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }

    val pendingDelete = deleteTarget
    if (pendingDelete != null) {
        AlertDialog(
            onDismissRequest = { deleteTarget = null },
            title = { Text(stringResource(R.string.accounts_delete_title)) },
            text = {
                Text(
                    stringResource(R.string.accounts_delete_body, pendingDelete.email),
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                TextButton(
                    modifier = Modifier.testTag("accounts_delete_confirm"),
                    onClick = {
                        val target = pendingDelete
                        deleteTarget = null
                        scope.launch {
                            val report = repo.deleteAccount(target.id)
                            if (report != null) {
                                repo.notify(R.string.accounts_delete_ok, target.email)
                            } else {
                                repo.notify(R.string.accounts_delete_fail, target.email)
                            }
                        }
                    },
                ) {
                    Text(stringResource(R.string.accounts_delete), color = scheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { deleteTarget = null }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }

    val pendingReauth = reauthTarget
    if (pendingReauth != null) {
        ReauthDialog(
            account = pendingReauth,
            onDismiss = { reauthTarget = null },
            onSubmit = { secret ->
                val target = pendingReauth
                reauthTarget = null
                scope.launch {
                    val ok = repo.updateAccountSecret(target.id, secret)
                    if (ok) {
                        repo.notify(R.string.accounts_reauth_ok, target.email)
                    } else {
                        repo.notify(R.string.accounts_reauth_fail, target.email)
                    }
                }
            },
        )
    }
}

/** 单账户行：身份信息 + 重新授权 / 删除 两个动作（动作在可点击容器上，命中区稳定）。 */
@Composable
private fun AccountRow(
    account: AccountSummaryRecord,
    onDelete: () -> Unit,
    onReauth: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm)
            .testTag("accounts_row_${account.id}"),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.Person, contentDescription = null, tint = scheme.onSurfaceVariant)
            Spacer(Modifier.width(JmailTokens.spacingLg))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = account.displayName?.takeIf { it.isNotBlank() } ?: account.email,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = scheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = account.email + " · " + authTypeLabel(account.authType),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        // 动作行：整行可点（案例库「移动端 Tab 与卡片命中区」判据），OAuth 账户隐藏重新授权
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = JmailTokens.spacingXs),
            horizontalArrangement = Arrangement.End,
        ) {
            if (com.jmail.app.data.AccountAdminPolicy.reauthSupported(account.authType)) {
                TextButton(
                    modifier = Modifier.testTag("accounts_reauth_${account.id}"),
                    onClick = onReauth,
                ) {
                    Icon(Icons.Filled.Key, contentDescription = null, modifier = Modifier.width(18.dp))
                    Spacer(Modifier.width(JmailTokens.spacingXs))
                    Text(stringResource(R.string.accounts_reauth))
                }
            }
            TextButton(
                modifier = Modifier.testTag("accounts_delete_${account.id}"),
                onClick = onDelete,
            ) {
                Icon(
                    Icons.Filled.Delete,
                    contentDescription = stringResource(R.string.accounts_delete),
                    modifier = Modifier.width(18.dp),
                    tint = scheme.error,
                )
                Spacer(Modifier.width(JmailTokens.spacingXs))
                Text(stringResource(R.string.accounts_delete), color = scheme.error)
            }
        }
    }
}

/** 重新授权对话框：新凭据输入（Password 形态）+ 确认/取消。 */
@Composable
private fun ReauthDialog(
    account: AccountSummaryRecord,
    onDismiss: () -> Unit,
    onSubmit: (String) -> Unit,
) {
    var secret by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.accounts_reauth_title, account.email)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                OutlinedTextField(
                    value = secret,
                    onValueChange = { secret = it },
                    label = { Text(stringResource(R.string.accounts_reauth_secret_label)) },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("accounts_reauth_secret_input"),
                )
                Text(
                    text = stringResource(R.string.accounts_reauth_hint),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            TextButton(
                enabled = secret.isNotBlank(),
                modifier = Modifier.testTag("accounts_reauth_confirm"),
                onClick = { onSubmit(secret) },
            ) {
                Text(stringResource(R.string.dialog_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.dialog_cancel)) }
        },
    )
}

@Composable
private fun authTypeLabel(authType: AuthType): String = when (authType) {
    AuthType.PASSWORD -> stringResource(R.string.accounts_auth_password)
    AuthType.APP_PASSWORD -> stringResource(R.string.accounts_auth_app_password)
    AuthType.O_AUTH2 -> stringResource(R.string.accounts_auth_oauth2)
}
