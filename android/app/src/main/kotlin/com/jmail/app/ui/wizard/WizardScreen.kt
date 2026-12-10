package com.jmail.app.ui.wizard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountConfig
import uniffi.jmail_api.ConnectionTestRecord
import uniffi.jmail_model.AuthType
import uniffi.jmail_model.Provider
import uniffi.jmail_model.Security

/**
 * 账户向导（docs/10 §5.8 内测口径：手动 IMAP/SMTP + 授权码；L3 全屏推栈）：
 * 字段校验浮出（required/email/port）→「测试连接」testConnection（IMAP/SMTP 分探，
 * 结果两行展示）→「添加并同步」addAccount → syncNow → popBack。
 * SSL on = 993/465 + TLS，off = 143/25 + STARTTLS（端口可改）。
 * W5-W6 冒烟接缝（仅 debug 构建）：「明文测试（本地 fixture）」开关 → Security.NONE
 * （core「仅测试场景」明文口；release 构建该行不出现、逻辑回落 STARTTLS，零影响）。
 * OAuth（Gmail/Outlook）内测波后置——brief 内测可用口径仅授权码通道。
 */
@Composable
fun WizardScreen(
    repo: MailRepository,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme

    var displayName by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var imapHost by rememberSaveable { mutableStateOf("") }
    var imapPort by rememberSaveable { mutableStateOf("993") }
    var ssl by rememberSaveable { mutableStateOf(true) }
    var plainFixture by rememberSaveable { mutableStateOf(false) } // debug-only 明文 fixture 接缝
    var smtpHost by rememberSaveable { mutableStateOf("") }
    var smtpPort by rememberSaveable { mutableStateOf("465") }
    var secret by rememberSaveable { mutableStateOf("") }

    // 校验错误浮出（提交/测试时刷新）
    var emailErr by rememberSaveable { mutableStateOf(false) }
    var imapHostErr by rememberSaveable { mutableStateOf(false) }
    var smtpHostErr by rememberSaveable { mutableStateOf(false) }
    var imapPortErr by rememberSaveable { mutableStateOf(false) }
    var smtpPortErr by rememberSaveable { mutableStateOf(false) }
    var secretErr by rememberSaveable { mutableStateOf(false) }

    var testing by rememberSaveable { mutableStateOf(false) }
    // ConnectionTestRecord 非 Bundle 类型：瞬态 UI 态用 remember（rememberSaveable 会崩，真机实证）
    var testResult by remember { mutableStateOf<ConnectionTestRecord?>(null) }
    var adding by rememberSaveable { mutableStateOf(false) }

    // SSL 开关切默认端口（993/465 ↔ 143/25；端口字段随时可改）
    val onSslChange: (Boolean) -> Unit = { checked ->
        ssl = checked
        if (imapPort == "993" || imapPort == "143") imapPort = if (checked) "993" else "143"
        if (smtpPort == "465" || smtpPort == "25") smtpPort = if (checked) "465" else "25"
        testResult = null
    }

    fun buildConfig(): AccountConfig? {
        emailErr = !email.contains("@") || email.length < 5
        imapHostErr = imapHost.isBlank()
        smtpHostErr = smtpHost.isBlank()
        val ip = imapPort.toIntOrNull()
        val sp = smtpPort.toIntOrNull()
        imapPortErr = ip == null || ip !in 1..65535
        smtpPortErr = sp == null || sp !in 1..65535
        secretErr = secret.isBlank()
        if (emailErr || imapHostErr || smtpHostErr || imapPortErr || smtpPortErr || secretErr) return null
        val imapSecurity = when {
            ssl -> Security.TLS
            plainFixture -> Security.NONE
            else -> Security.STARTTLS
        }
        return AccountConfig(
            provider = Provider.IMAP,
            authType = AuthType.APP_PASSWORD,
            email = email.trim(),
            displayName = displayName.trim().takeIf { it.isNotEmpty() },
            color = null,
            imapHost = imapHost.trim(),
            imapPort = ip!!.toLong(),
            imapSecurity = imapSecurity,
            smtpHost = smtpHost.trim(),
            smtpPort = sp!!.toLong(),
            smtpSecurity = imapSecurity,
            syncWindowDays = 30,
        )
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        // 顶栏 56dp：返回 + 标题
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(JmailTokens.topBarHeight)
                .padding(horizontal = JmailTokens.spacingXs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onDone) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.cd_back))
            }
            Text(
                text = stringResource(R.string.wizard_title),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.onSurface,
            )
        }

        Column(
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
        ) {
            OutlinedTextField(
                value = displayName,
                onValueChange = { displayName = it },
                label = { Text(stringResource(R.string.wizard_display_name)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = email,
                onValueChange = { email = it; testResult = null },
                label = { Text(stringResource(R.string.wizard_email)) },
                isError = emailErr,
                supportingText = if (emailErr) {
                    { Text(stringResource(R.string.wizard_field_email), color = scheme.error) }
                } else null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = imapHost,
                onValueChange = { imapHost = it; testResult = null },
                label = { Text(stringResource(R.string.wizard_imap)) },
                isError = imapHostErr,
                supportingText = if (imapHostErr) {
                    { Text(stringResource(R.string.wizard_field_required), color = scheme.error) }
                } else null,
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = imapPort,
                onValueChange = { imapPort = it.filter { c -> c.isDigit() }; testResult = null },
                label = { Text(stringResource(R.string.wizard_imap) + " · Port") },
                isError = imapPortErr,
                supportingText = if (imapPortErr) {
                    { Text(stringResource(R.string.wizard_field_port), color = scheme.error) }
                } else null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            // SSL 开关行（56dp 语义）
            Row(
                modifier = Modifier.fillMaxWidth().height(JmailTokens.settingRowHeight),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.wizard_ssl),
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurface,
                    maxLines = 1, // 英/韩文标签长于中文：单行省略，防 56dp 定高行内两行裁切
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Switch(checked = ssl, onCheckedChange = onSslChange)
            }
            // debug-only 冒烟接缝：本地明文 fixture（Security.NONE 仅测试场景口；release 不出现）
            if (com.jmail.app.BuildConfig.DEBUG) {
                Row(
                    modifier = Modifier.fillMaxWidth().height(JmailTokens.settingRowHeight),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "明文测试（本地 fixture）",
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Switch(
                        checked = plainFixture,
                        onCheckedChange = { plainFixture = it; testResult = null },
                    )
                }
            }
            OutlinedTextField(
                value = smtpHost,
                onValueChange = { smtpHost = it; testResult = null },
                label = { Text(stringResource(R.string.wizard_smtp)) },
                isError = smtpHostErr,
                supportingText = if (smtpHostErr) {
                    { Text(stringResource(R.string.wizard_field_required), color = scheme.error) }
                } else null,
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = smtpPort,
                onValueChange = { smtpPort = it.filter { c -> c.isDigit() }; testResult = null },
                label = { Text(stringResource(R.string.wizard_smtp) + " · Port") },
                isError = smtpPortErr,
                supportingText = if (smtpPortErr) {
                    { Text(stringResource(R.string.wizard_field_port), color = scheme.error) }
                } else null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = secret,
                onValueChange = { secret = it; secretErr = false; testResult = null },
                label = { Text(stringResource(R.string.wizard_secret)) },
                isError = secretErr,
                supportingText = if (secretErr) {
                    { Text(stringResource(R.string.wizard_field_required), color = scheme.error) }
                } else null,
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.fillMaxWidth(),
            )

            // 测试结果两行（IMAP/SMTP 分探；detail 原文直出）
            testResult?.let { r ->
                Text(
                    text = stringResource(
                        if (r.imapOk) R.string.wizard_test_imap_ok else R.string.wizard_test_imap_fail,
                    ) + "\n" + r.imapDetail,
                    style = MaterialTheme.typography.labelMedium,
                    color = if (r.imapOk) scheme.primary else scheme.error,
                )
                Text(
                    text = stringResource(
                        if (r.smtpOk) R.string.wizard_test_smtp_ok else R.string.wizard_test_smtp_fail,
                    ) + "\n" + r.smtpDetail,
                    style = MaterialTheme.typography.labelMedium,
                    color = if (r.smtpOk) scheme.primary else scheme.error,
                )
            }

            // 动作区：测试连接 + 添加并同步（添加中状态切换）
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
            ) {
                Button(
                    onClick = {
                        val cfg = buildConfig() ?: return@Button
                        if (cfg == null) return@Button
                        testing = true
                        scope.launch {
                            testResult = runCatching { repo.testConnection(cfg, secret) }
                                .getOrElse { r ->
                                    ConnectionTestRecord(false, false, "${r.message}", "${r.message}")
                                }
                            testing = false
                        }
                    },
                    enabled = !testing && !adding,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = if (testing) stringResource(R.string.list_loading) else stringResource(R.string.wizard_test),
                        maxLines = 1, // 与「添加并同步」按钮同策略：单行省略（韩文按钮文案更宽）
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Button(
                    onClick = {
                        val cfg = buildConfig() ?: return@Button
                        if (cfg == null) return@Button
                        adding = true
                        scope.launch {
                            runCatching { repo.addAccount(cfg, secret) }
                                .onSuccess { onDone() }
                                .onFailure { r -> repo.notifyFailure(r) }
                            adding = false
                        }
                    },
                    enabled = !testing && !adding,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = if (adding) stringResource(R.string.wizard_adding) else stringResource(R.string.wizard_add_sync),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
