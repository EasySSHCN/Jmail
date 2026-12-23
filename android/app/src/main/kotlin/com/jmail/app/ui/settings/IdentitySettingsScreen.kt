package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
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
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.IdentityInput
import uniffi.jmail_api.IdentityRecord

/**
 * 发件身份管理（R-20261211-021 ①：core 已导出 list/upsert/delete identity，Android 无 CRUD）。
 *
 * 为什么需要：身份 = 「这个账户用哪个显示名/邮箱/签名发信」。撰写页早就能切换身份，
 * 但用户无法新建第二个身份、改不了签名、也删不掉错建的身份 —— 只能永久用 core 的默认身份。
 *
 * 字段语义（core `IdentityInput`）：
 * - `email`：该身份的 From 地址。首版**从账户地址选择**（下拉），不开放任意输入 ——
 *   随意填别人的地址会被 SPF/DKIM 判伪，属于"能填但一定发不出去"的坑；
 * - `displayName`：显示名（From 的友好名）；
 * - `signatureText` / `signatureHtml`：纯文本签名 / HTML 签名（core 发送时优先 text，
 *   仅 html 时转纯文本，见 `do_send_mail`；Android 撰写页只展示 text 提示）；
 * - `isDefault`：设为该账户默认身份（core 会把同账户其它身份自动降级）。
 *
 * 数据面全部走 core 门面（红线 2）：`listIdentities` / `upsertIdentity` / `deleteIdentity`。
 */
@Composable
fun IdentitySettingsScreen(repo: MailRepository, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    val state by repo.state.collectAsState()

    var accountId by remember { mutableStateOf<Long?>(state.accounts.firstOrNull()?.id) }
    var identities by remember { mutableStateOf<List<IdentityRecord>?>(null) }
    var editing by remember { mutableStateOf<IdentityRecord?>(null) }
    var createOpen by remember { mutableStateOf(false) }

    suspend fun reload() {
        val id = accountId ?: return
        identities = repo.identities(id)
    }

    LaunchedEffect(accountId, state.accounts) { reload() }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.identity_title), onBack = onBack)

        if (state.accounts.isEmpty()) {
            HintText(stringResource(R.string.identity_no_account))
            return@Column
        }

        // 账户选择（身份是账户内实体）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
        ) {
            state.accounts.forEach { acc ->
                OutlinedButton(onClick = { accountId = acc.id }) {
                    Text(
                        text = acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email,
                        color = if (accountId == acc.id) scheme.primary else scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.identity_section),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.primary,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = { createOpen = true }) {
                Icon(Icons.Filled.Add, contentDescription = null, modifier = Modifier.width(18.dp))
                Spacer(Modifier.width(JmailTokens.spacingXs))
                Text(stringResource(R.string.identity_add))
            }
        }

        val list = identities
        when {
            list == null -> HintText(stringResource(R.string.list_loading))
            list.isEmpty() -> HintText(stringResource(R.string.identity_empty))
            else -> list.forEach { identity ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .clickable { editing = identity }
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = (identity.displayName?.takeIf { it.isNotBlank() }
                                ?.let { "$it <${identity.email}>" } ?: identity.email) +
                                if (identity.isDefault) {
                                    " · " + stringResource(R.string.compose_identity_default_badge)
                                } else {
                                    ""
                                },
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = identity.signatureText?.takeIf { it.isNotBlank() }?.lines()?.first()
                                ?: stringResource(R.string.identity_no_signature),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    IconButton(onClick = {
                        scope.launch {
                            repo.deleteIdentity(identity.id)
                            reload()
                        }
                    }) {
                        Icon(
                            Icons.Filled.Delete,
                            contentDescription = stringResource(R.string.identity_delete),
                            tint = scheme.error,
                        )
                    }
                }
                JmailSettingDivider()
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }

    val accId = accountId
    if ((createOpen || editing != null) && accId != null) {
        IdentityEditDialog(
            accountId = accId,
            // 邮箱候选 = 账户自身地址（首版不开放任意地址：会被 SPF/DKIM 判伪）
            emails = state.accounts.map { it.email }.distinct(),
            existing = editing,
            onDismiss = { createOpen = false; editing = null },
            onSave = { input ->
                scope.launch {
                    repo.upsertIdentity(input)
                    createOpen = false
                    editing = null
                    reload()
                }
            },
        )
    }
}

/** 身份新建/编辑对话框（同一套字段；existing != null → 更新）。 */
@Composable
private fun IdentityEditDialog(
    accountId: Long,
    emails: List<String>,
    existing: IdentityRecord?,
    onDismiss: () -> Unit,
    onSave: (IdentityInput) -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    var email by remember { mutableStateOf(existing?.email ?: emails.firstOrNull().orEmpty()) }
    var displayName by remember { mutableStateOf(existing?.displayName.orEmpty()) }
    var signatureText by remember { mutableStateOf(existing?.signatureText.orEmpty()) }
    var signatureHtml by remember { mutableStateOf(existing?.signatureHtml.orEmpty()) }
    var isDefault by remember { mutableStateOf(existing?.isDefault ?: false) }
    var emailMenu by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                if (existing == null) stringResource(R.string.identity_add)
                else stringResource(R.string.identity_edit),
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                // 邮箱：下拉选择（只读 + 选择，避免误填他人地址）
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .clickable { emailMenu = true },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = stringResource(R.string.identity_field_email),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.width(JmailTokens.spacingSm))
                    androidx.compose.foundation.layout.Box(modifier = Modifier.weight(1f)) {
                        Text(
                            text = email,
                            style = MaterialTheme.typography.bodySmall,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.clickable { emailMenu = true },
                        )
                        DropdownMenu(expanded = emailMenu, onDismissRequest = { emailMenu = false }) {
                            emails.forEach { option ->
                                DropdownMenuItem(
                                    text = { Text(option, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    onClick = { email = option; emailMenu = false },
                                )
                            }
                        }
                    }
                }
                OutlinedTextField(
                    value = displayName,
                    onValueChange = { displayName = it },
                    label = { Text(stringResource(R.string.identity_field_display_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = signatureText,
                    onValueChange = { signatureText = it },
                    label = { Text(stringResource(R.string.identity_field_signature_text)) },
                    minLines = 2,
                    maxLines = 5,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = signatureHtml,
                    onValueChange = { signatureHtml = it },
                    label = { Text(stringResource(R.string.identity_field_signature_html)) },
                    minLines = 2,
                    maxLines = 5,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = stringResource(R.string.identity_field_default),
                        style = MaterialTheme.typography.bodySmall,
                        color = scheme.onSurface,
                        modifier = Modifier.weight(1f),
                    )
                    Switch(checked = isDefault, onCheckedChange = { isDefault = it })
                }
                Text(
                    text = stringResource(R.string.identity_signature_note),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            TextButton(
                enabled = email.isNotBlank(),
                onClick = {
                    onSave(
                        IdentityInput(
                            id = existing?.id,
                            accountId = accountId,
                            email = email.trim(),
                            displayName = displayName.trim().takeIf { it.isNotEmpty() },
                            replyTo = existing?.replyTo,
                            signatureHtml = signatureHtml.trim().takeIf { it.isNotEmpty() },
                            signatureText = signatureText.trim().takeIf { it.isNotEmpty() },
                            isDefault = isDefault,
                        ),
                    )
                },
            ) {
                Text(stringResource(R.string.dialog_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.dialog_cancel)) }
        },
    )
}
