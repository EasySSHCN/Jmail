package com.jmail.app.ui.wizard

import androidx.compose.foundation.background
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.CoreError
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.mail.SyncChipRow
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountConfig
import uniffi.jmail_api.ConnectionTestRecord
import uniffi.jmail_model.AuthType
import uniffi.jmail_model.Provider
import uniffi.jmail_model.Security

/** 首同步窗口三档（docs/05 §5.1 口径扩展：30 / 90 / 全量）。 */
private enum class SyncWindow(val days: Long) {
    DAYS30(30L),
    DAYS90(90L),
    ALL(PrefsStore.SYNC_WINDOW_ALL),
}

/**
 * 向导「提供方 + 认证方式」三档预设（R-20261211-021 ③）。
 *
 * 为什么用**组合预设**而不是两个独立下拉：`Provider` 与 `AuthType` 的部分组合 core 不支持
 * （如 POP3+OAuth2、JMAP+密码），让用户随便拼是给自己造 reject。三档正是 docs/07 §6 里
 * 真实存在的三条路径，标签直接写"谁能用"。
 */
private enum class WizardPreset(
    val provider: Provider,
    val authType: AuthType,
    @StringRes val labelRes: Int,
    @StringRes val hintRes: Int,
    /**
     * 是否在向导里露出。
     *
     * 历史沿革：v0.8.0 曾因缺 pop3_* 列而收窄隐藏该档（R-025），v0.8.1 起已放开（R-20261211-026）。原始记录：
     * 但 `jmail-model::Account` **没有 pop3_host/pop3_port/pop3_security 列**（需 schema v8 迁移，
     * 本版不做）。若此刻露出该档，端口会被写进 imap_*，core 必报「账户缺 imap_host」——
     * 与其给用户一个必然失败的入口，不如先藏起来，等 v8 迁移落地后再 `exposed = true` 放开。
     */
    val exposed: Boolean = true,
) {
    /** ① IMAP + 应用专用密码：QQ / 163 / 126 等（07 §6.3 主力路径）。 */
    IMAP_APP_PASSWORD(
        Provider.IMAP,
        AuthType.APP_PASSWORD,
        R.string.wizard_preset_imap,
        R.string.wizard_preset_imap_hint,
    ),

    /** ② POP3 + 密码：只收（发信仍走 SMTP），兼容老旧服务器（07 §4）。R-20261211-026 起开放。 */
    POP3_PASSWORD(
        Provider.POP3,
        AuthType.PASSWORD,
        R.string.wizard_preset_pop3,
        R.string.wizard_preset_pop3_hint,
    ),

    /**
     * ③ OAuth2：Gmail / Outlook（07 §6.1/§6.2）。**本版不露出**：
     * 门面尚未接线 `login_with_oauth`（auth_type=oauth2 的登录流）与 `sync_plan(provider)` 分流，
     * R-20261211-026：门面已接 `sync_plan(provider)` 分流；**`login_with_oauth` 仍未接**（仍在 `jmail-sync/engine.rs`，审计 2026-12-12 核实）；仍需用户自备
     * CLIENT_ID 完成授权（否则 core 会明确报错），但入口本身不再隐藏。
     * （与 POP3 档同口径：不给用户必然失败的入口）。见池 R-20261211-025。
     */
    OAUTH2(
        Provider.IMAP,
        // 注意：uniffi 生成的 Kotlin 枚举名是 O_AUTH2（Rust `OAuth2` → UPPER_SNAKE）
        AuthType.O_AUTH2,
        R.string.wizard_preset_oauth2,
        R.string.wizard_preset_oauth2_hint,
    ),
}

/**
 * 账户向导（docs/10 §5.8 内测口径：手动 IMAP/SMTP + 授权码；L3 全屏推栈）：
 * 字段校验浮出（required/email/port）→「测试连接」testConnection（IMAP/SMTP 分探，结果两行展示）
 * →「添加并同步」addAccount → **立即 syncAccount 并展示进度（复用 SyncChipRow）** → 成功返回；
 * 失败给明确原文 + 「重试同步」（账户已落库，只重试同步，不重复添加）。
 *
 * 首同步窗口（本波新增）：30 / 90 / 全量 三档分段控件，写入 PrefsStore（向导默认值 + 账户级值），
 * 与「账户设置」区块可随时改；core 的 `AccountConfig.syncWindowDays` 只在 addAccount 时落库，
 * 存量账户无 update 门面 → UI 明示「新账户生效」语义（见交付报告 core 缺口）。
 *
 * SSL on = 993/465 + TLS，off = 143/25 + STARTTLS（端口可改）。
 * W5-W6 冒烟接缝（仅 debug 构建）：「明文测试（本地 fixture）」开关 → Security.NONE。
 */
@Composable
fun WizardScreen(
    repo: MailRepository,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    val context = LocalContext.current
    val state by repo.state.collectAsState()

    var displayName by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var imapHost by rememberSaveable { mutableStateOf("") }
    var imapPort by rememberSaveable { mutableStateOf("993") }
    var ssl by rememberSaveable { mutableStateOf(true) }
    var plainFixture by rememberSaveable { mutableStateOf(false) } // debug-only 明文 fixture 接缝
    var smtpHost by rememberSaveable { mutableStateOf("") }
    var smtpPort by rememberSaveable { mutableStateOf("465") }
    var secret by rememberSaveable { mutableStateOf("") }

    // ===== 提供方 / 认证方式（R-20261211-021 ③）=====
    // 原实现把 `provider = Provider.IMAP` / `authType = AuthType.APP_PASSWORD` 写死，
    // POP3 账户与 OAuth2 通道在移动端**根本无法配置**（core 枚举早就支持）。
    // 现在三档预设（组合语义固定，避免用户拼出 core 不支持的组合）：
    //   ① IMAP + 应用专用密码（QQ/163/126，07 §6.3 主力路径）
    //   ② POP3 + 密码（只收不发信走 SMTP，历史服务器兼容）
    //   ③ OAuth2（Gmail/Outlook，07 §6.1/§6.2）：需要 CLIENT_ID 与浏览器授权流程，
    //      客户端侧未接入前由 core 明确拒绝 —— 这里把 **reject 原文上浮**，不假装成功。
    var preset by rememberSaveable { mutableStateOf(WizardPreset.IMAP_APP_PASSWORD) }

    // 首同步窗口（默认值来自偏好；添加账户时落 AccountConfig + 账户级偏好）
    var windowIndex by rememberSaveable {
        mutableStateOf(
            SyncWindow.entries.indexOfFirst {
                it.days == PrefsStore.defaultSyncWindowDays(context)
            }.coerceAtLeast(0),
        )
    }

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
    var syncing by rememberSaveable { mutableStateOf(false) }
    // R-20261221-001：首同步取消已请求（cancel_sync 已调用，按钮置灰防重复触发）
    var cancelRequested by rememberSaveable { mutableStateOf(false) }
    // 已添加账户（同步失败重试锚点；-1 = 尚未添加成功）
    var addedAccountId by rememberSaveable { mutableStateOf(-1L) }
    var syncError by remember { mutableStateOf<CoreError?>(null) }
    // 账户设置区块刷新令牌（PrefsStore 非可观察源，改偏好后自增触发重组）
    var windowVersion by remember { mutableStateOf(0) }

    // SSL 开关切默认端口（接收端口随 preset：IMAP 993/143 ↔ POP3 995/110；SMTP 恒 465/25）
    val onSslChange: (Boolean) -> Unit = { checked ->
        ssl = checked
        val recvPorts = setOf("993", "143", "995", "110")
        val recvDefault = when {
            preset == WizardPreset.POP3_PASSWORD && checked -> "995"
            preset == WizardPreset.POP3_PASSWORD -> "110"
            checked -> "993"
            else -> "143"
        }
        if (imapPort in recvPorts) imapPort = recvDefault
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
        // OAuth2 没有口令概念（走授权码换 token），secret 非必填；其余两种模式必须填
        secretErr = secret.isBlank() && preset != WizardPreset.OAUTH2
        if (emailErr || imapHostErr || smtpHostErr || imapPortErr || smtpPortErr || secretErr) return null
        // R-20261212-007（真机取证发现）：plainFixture 必须优先于 ssl。
        // 原顺序 `ssl -> TLS` 在前，而 ssl 默认 true（见 L150），导致 debug 专属的
        // 「明文测试（本地 fixture）」开关永远无法生效——UI 上 checked 已翻转，
        // 实际连接仍走 TLS，服务端收到的是 ClientHello，客户端报
        // `tls: received corrupt message of type InvalidContentType`。
        val imapSecurity = when {
            plainFixture -> Security.NONE
            ssl -> Security.TLS
            else -> Security.STARTTLS
        }
        return AccountConfig(
            // 提供方/认证方式按预设组合（core 枚举：Provider.IMAP/POP3/GMAIL + AuthType）
            provider = preset.provider,
            authType = preset.authType,
            email = email.trim(),
            displayName = displayName.trim().takeIf { it.isNotEmpty() },
            color = null,
            // R-20261211-031（真机取证发现）：POP3 账户不应把接收服务器写进 imap_host。
            // 真机日志曾出现 `provider=POP3 ... imapHost=pop3.example.invalid`——两边都有值，
            // 会让「imap_host IS NULL」这条语义判据不成立，也让 imap_params 有机会被误用。
            imapHost = if (preset.provider == Provider.POP3) null else imapHost.trim(),
            imapPort = if (preset.provider == Provider.POP3) null else ip?.toLong(),
            imapSecurity = if (preset.provider == Provider.POP3) null else imapSecurity,
            smtpHost = smtpHost.trim(),
            smtpPort = sp!!.toLong(),
            smtpSecurity = imapSecurity,
            // R-20261211-026 / schema v9：POP3 档把「接收服务器」写进 pop3_*（不再混用 imap_*）。
            // 非 POP3 档留 null —— core 侧 pop3_params 仅在 provider=POP3 时读取这三列。
            pop3Host = if (preset.provider == Provider.POP3) imapHost.trim() else null,
            pop3Port = if (preset.provider == Provider.POP3) ip!!.toLong() else null,
            pop3Security = if (preset.provider == Provider.POP3) imapSecurity else null,
            syncWindowDays = SyncWindow.entries[windowIndex].days,
        )
    }

    /** 添加 + 立即同步（P0：原实现只 addAccount，用户看不到首封）。 */
    fun addAndSync() {
        val cfg = buildConfig() ?: return
        adding = true
        syncError = null
        cancelRequested = false
        scope.launch {
            val id = runCatching { repo.addAccount(cfg, secret) }.getOrElse { t ->
                adding = false
                DiagLog.add("Wizard", "添加账户失败 ${t.javaClass.simpleName}: ${t.message}")
                repo.notifyFailure(t)
                return@launch
            }
            addedAccountId = id
            PrefsStore.setSyncWindowDays(context, id, cfg.syncWindowDays)
            adding = false
            syncing = true
            val ok = repo.syncAccountNow(id)
            syncing = false
            if (ok) {
                DiagLog.add("Wizard", "账户 $id 添加并首同步成功")
                repo.notify(R.string.wizard_added_ok)
                onDone()
            } else {
                syncError = (repo.state.value.sync as? MailRepository.SyncUiState.Failed)?.error
                    ?: CoreError(R.string.err_generic, "")
                DiagLog.add("Wizard", "账户 $id 首同步失败，等待用户重试")
            }
        }
    }

    fun retrySync() {
        val id = addedAccountId
        if (id <= 0) return
        syncing = true
        syncError = null
        cancelRequested = false
        scope.launch {
            val ok = repo.syncAccountNow(id)
            syncing = false
            if (ok) {
                repo.notify(R.string.wizard_added_ok)
                onDone()
            } else {
                syncError = (repo.state.value.sync as? MailRepository.SyncUiState.Failed)?.error
                    ?: CoreError(R.string.err_generic, "")
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            // F-20261211-28（真机实测）：填完表单后输入法弹出，底部「添加并同步」被 IME
            // 顶到不可见区，用户（与 adb）都点不到保存入口。加 imePadding 让可滚动内容
            // 让出 IME 高度；同时保留 verticalScroll（原本已有）。
            .imePadding()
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
            // 提供方 + 认证方式（三档预设；改档即清测试结果，避免旧结果误导）
            Text(
                text = stringResource(R.string.wizard_provider_title),
                style = MaterialTheme.typography.labelLarge,
                color = scheme.onSurfaceVariant,
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
            ) {
                // 只渲染 exposed 档（R-20261211-026 起三档全部放开；exposed 保留为未来灰度开关）。
                WizardPreset.entries.filter { it.exposed }.forEach { option ->
                    OutlinedButton(
                        onClick = {
                            preset = option
                            testResult = null
                            if (option == WizardPreset.POP3_PASSWORD &&
                                (imapPort == "993" || imapPort == "143")
                            ) {
                                // POP3 端口惯例 995（TLS）/110（STARTTLS）：切档时顺手纠正常见误填
                                imapPort = if (ssl) "995" else "110"
                            }
                        },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(
                            text = stringResource(option.labelRes),
                            color = if (preset == option) scheme.primary else scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            Text(
                text = stringResource(preset.hintRes),
                style = MaterialTheme.typography.labelMedium,
                color = scheme.onSurfaceVariant,
            )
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
                // R-20261211-029：POP3 档显示「POP3 服务器」——此前硬编码 IMAP 文案，
                // 数据面已写 pop3_*（core 侧 pop3_params 读三列），只有标签错。
                label = {
                    Text(
                        stringResource(
                            if (preset.provider == Provider.POP3) R.string.wizard_pop3
                            else R.string.wizard_imap
                        )
                    )
                },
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
                label = {
                    Text(
                        stringResource(
                            if (preset.provider == Provider.POP3) R.string.wizard_pop3
                            else R.string.wizard_imap
                        ) + " · Port"
                    )
                },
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
            // OAuth2 走浏览器授权换 token，没有"口令/授权码"输入（core 未接客户端前必被拒绝，
            // 这里不摆一个填了也没用的输入框，改为说明 + 让 reject 原文在测试连接里浮出）
            if (preset != WizardPreset.OAUTH2) {
                OutlinedTextField(
                    value = secret,
                    onValueChange = { secret = it; secretErr = false; testResult = null },
                    label = {
                        Text(
                            stringResource(
                                if (preset == WizardPreset.IMAP_APP_PASSWORD) R.string.wizard_secret_app
                                else R.string.wizard_secret,
                            ),
                        )
                    },
                    isError = secretErr,
                    supportingText = if (secretErr) {
                        { Text(stringResource(R.string.wizard_field_required), color = scheme.error) }
                    } else null,
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            // 首同步窗口（30 / 90 / 全量）
            Text(
                text = stringResource(R.string.wizard_window_title),
                style = MaterialTheme.typography.labelLarge,
                color = scheme.onSurfaceVariant,
            )
            SyncWindowSegmented(
                selectedIndex = windowIndex,
                onSelect = { idx ->
                    windowIndex = idx
                    PrefsStore.setDefaultSyncWindowDays(context, SyncWindow.entries[idx].days)
                },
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

            // 首同步进度（复用邮箱页同步芯片行）
            SyncChipRow(repo = repo)

            // R-20261221-001：分阶段文案（连接中→同步中已收 N 封）+ 取消。
            // 阶段事件复用既有 SyncEvent 流（repo.progressCallback 计数），取消复用 cancel_sync 语义。
            val syncState = state.sync as? MailRepository.SyncUiState.Syncing
            if (syncing && syncState != null) {
                // 项目协调 16:37 补充指令：首同步真进度条——夹级确定条（FolderSynced/总夹数），
                // total 取不到（<=0）退不确定条 + 「已收 N 封」文案兜底。视觉走主题色（零新色值）。
                val pct = WizardProgress.percent(syncState.foldersDone, syncState.foldersTotal)
                if (pct == null) {
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                } else {
                    LinearProgressIndicator(
                        progress = { pct / 100f },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(
                    text = if (syncState.fetched > 0) {
                        stringResource(R.string.wizard_sync_progress_fmt, syncState.fetched)
                    } else {
                        stringResource(R.string.wizard_stage_connecting)
                    },
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
                if (addedAccountId > 0) {
                    TextButton(
                        onClick = {
                            cancelRequested = true
                            scope.launch { repo.cancelSyncNow(addedAccountId) }
                        },
                        enabled = !cancelRequested,
                    ) {
                        Text(
                            stringResource(
                                if (cancelRequested) R.string.wizard_cancelling
                                else R.string.wizard_cancel_sync
                            )
                        )
                    }
                }
            }

            // 同步失败：原文 + 重试（账户已落库，不重复添加）
            syncError?.let { err ->
                Text(
                    text = stringResource(err.titleRes) + " · " + err.detail,
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.error,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                    TextButton(onClick = { retrySync() }, enabled = !syncing && !adding) {
                        Text(stringResource(R.string.wizard_retry_sync))
                    }
                    TextButton(onClick = onDone) {
                        Text(stringResource(R.string.wizard_finish_later))
                    }
                }
            }

            // 动作区：测试连接 + 添加并同步（添加中/同步中状态切换）
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingMd),
            ) {
                Button(
                    onClick = {
                        val cfg = buildConfig() ?: return@Button
                        testing = true
                        scope.launch {
                            testResult = runCatching { repo.testConnection(cfg, secret) }
                                .getOrElse { r ->
                                    ConnectionTestRecord(false, false, "${r.message}", "${r.message}")
                                }
                            testing = false
                        }
                    },
                    enabled = !testing && !adding && !syncing,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = if (testing) stringResource(R.string.list_loading) else stringResource(R.string.wizard_test),
                        maxLines = 1, // 与「添加并同步」按钮同策略：单行省略（韩文按钮文案更宽）
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Button(
                    onClick = { addAndSync() },
                    enabled = !testing && !adding && !syncing,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = when {
                            adding -> stringResource(R.string.wizard_adding)
                            syncing -> stringResource(R.string.wizard_syncing)
                            else -> stringResource(R.string.wizard_add_sync)
                        },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            // ===== 账户设置：已有账户的首同步窗口（core 无 update 门面 → 新账户生效，UI 明示）=====
            if (state.accounts.isNotEmpty()) {
                Spacer(Modifier.height(JmailTokens.spacingLg))
                HorizontalDivider(color = scheme.outlineVariant)
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Text(
                    text = stringResource(R.string.wizard_account_settings),
                    style = MaterialTheme.typography.titleMedium,
                    color = scheme.primary,
                )
                Text(
                    text = stringResource(R.string.wizard_account_window_hint),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
                state.accounts.forEach { acc ->
                    // windowVersion 参与 remember key：改偏好后自增即触发本行刷新（PrefsStore 非可观察源）
                    val current = remember(windowVersion, acc.id) {
                        PrefsStore.syncWindowDays(context, acc.id)
                    }
                    val label = acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(JmailTokens.settingRowHeight)
                            .clickable {
                                val next = when (current) {
                                    30L -> 90L
                                    90L -> PrefsStore.SYNC_WINDOW_ALL
                                    else -> 30L
                                }
                                PrefsStore.setSyncWindowDays(context, acc.id, next)
                                DiagLog.add("Wizard", "账户 ${acc.id} 首同步窗口偏好改为 $next 天")
                                windowVersion += 1
                            },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyMedium,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Spacer(Modifier.width(JmailTokens.spacingSm))
                        Text(
                            text = windowLabel(current),
                            style = MaterialTheme.typography.labelLarge,
                            color = scheme.primary,
                        )
                    }
                }
            }
            Spacer(Modifier.height(JmailTokens.spacingXl))
        }
    }
}

/** 窗口天数值 → 四语文案。 */
@Composable
private fun windowLabel(days: Long): String = when (days) {
    30L -> stringResource(R.string.wizard_window_30)
    90L -> stringResource(R.string.wizard_window_90)
    else -> stringResource(R.string.wizard_window_all)
}

/** 三档分段控件（自绘：colorScheme/tokens 取值，零新色值）。 */
@Composable
private fun SyncWindowSegmented(selectedIndex: Int, onSelect: (Int) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
    ) {
        SyncWindow.entries.forEachIndexed { idx, window ->
            val selected = idx == selectedIndex
            Text(
                text = windowLabel(window.days),
                style = MaterialTheme.typography.labelLarge,
                color = if (selected) scheme.onPrimary else scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .weight(1f)
                    .background(
                        if (selected) scheme.primary else scheme.surfaceVariant,
                        RoundedCornerShape(JmailTokens.radiusMd),
                    )
                    .clickable { onSelect(idx) }
                    .padding(
                        horizontal = JmailTokens.spacingSm,
                        vertical = JmailTokens.spacingMd,
                    ),
            )
        }
    }
}
