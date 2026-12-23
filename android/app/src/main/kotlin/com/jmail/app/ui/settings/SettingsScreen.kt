package com.jmail.app.ui.settings

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AlternateEmail
import androidx.compose.material.icons.filled.Backup
import androidx.compose.material.icons.filled.BarChart
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.FilterAlt
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Inbox
import androidx.compose.material.icons.filled.Label
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Switch
import androidx.compose.material3.TextButton
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrefsStore.AppLanguage
import com.jmail.app.data.StatsReport
import com.jmail.app.notify.NotifyHelper
import com.jmail.app.security.AppLock
import com.jmail.app.security.AppLockGuide
import com.jmail.app.service.IdleForegroundService
import com.jmail.app.ui.theme.JmailThemeMode
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.work.SyncScheduler

/**
 * 设置 Tab（docs/10 §4 #13：分组列表形态——行 56dp `mobile.settingRowHeight`、分组头 600 字重）。
 *
 * 本波把原先**全部无 onClick 的死行**接通（P0 功能缺陷）：
 * 通知 → [NotificationSettingsScreen]；外观 → [AppearanceSettingsScreen]；
 * 发件箱 → [OutboxScreen]；关于 → [AboutScreen]；诊断导出 → [DiagnosticsScreen]。
 * 同时新增「后台与安全」分组：实时收信（前台服务 IDLE）/ 后台同步周期（WorkManager）/ 应用锁 / 防截屏。
 *
 * 偏好刷新策略：子页返回时 NavHost 会重建本页组合 → `remember` 重跑即读到最新 PrefsStore
 * （所有偏好显示值都用 `remember` 而非 `rememberSaveable`，避免返回后仍显示旧值）。
 */
@Composable
fun SettingsScreen(
    repo: MailRepository,
    onOpenWizard: () -> Unit,
    onOpenNotifications: () -> Unit,
    onOpenAppearance: () -> Unit,
    onOpenOutbox: () -> Unit,
    onOpenAbout: () -> Unit,
    onOpenDiagnostics: () -> Unit,
    onOpenBackup: () -> Unit = {},
    onOpenLabels: () -> Unit = {},
    onOpenSnooze: () -> Unit = {},
    onOpenRules: () -> Unit = {},
    onOpenIdentities: () -> Unit = {},
    onOpenAccounts: () -> Unit = {},
    onOpenVip: () -> Unit = {},
) {
    val state by repo.state.collectAsState()
    // 有效账户上限（-1 = VIP 不限；null = 还没取到）：本页**不再**直接调 free_account_limit，
    // 免费档上限由 core 的 effective_account_limit 统一给出（VIP 方案 §9.4「账户计数改用
    // effectiveAccountLimit」）。缓存由 data 层 refreshAll/refreshVipState 维护。
    val accountLimit by repo.accountLimit.collectAsState()
    // 本行摘要只显示四态（未激活/已激活/已过期/已吊销）——逐类原因在 VIP 页里由 core 的 message 给。
    var vipState by remember { mutableStateOf<VipUiState?>(null) }
    LaunchedEffect(Unit) {
        vipState = runCatching { repo.vipStatus() }
            .getOrNull()
            ?.let { vipUiStateOf(it.valid, it.expired, it.message) }
    }
    val context = LocalContext.current
    var gesturesOn by remember { mutableStateOf(PrefsStore.gesturesEnabled(context)) }
    var languagePref by remember { mutableStateOf(PrefsStore.appLanguage(context)) }
    var languageDialogOpen by remember { mutableStateOf(false) }
    var outboxCount by remember { mutableStateOf(0) }

    // 偏好派生显示值（返回本页即重读）
    val themeLabel = remember {
        when (runCatching { JmailThemeMode.valueOf(PrefsStore.themeModeName(context)) }.getOrDefault(JmailThemeMode.SYSTEM)) {
            JmailThemeMode.SYSTEM -> context.getString(R.string.theme_system)
            JmailThemeMode.LIGHT -> context.getString(R.string.theme_light)
            JmailThemeMode.DARK -> context.getString(R.string.theme_dark)
        }
    }
    var notifyOn by remember { mutableStateOf(PrefsStore.notificationsEnabled(context)) }
    var realtimeOn by remember { mutableStateOf(PrefsStore.realtimeEnabled(context)) }
    var syncInterval by remember { mutableStateOf(PrefsStore.syncIntervalMinutes(context)) }
    var appLockOn by remember { mutableStateOf(PrefsStore.appLockEnabled(context)) }
    // R-20261215-008：无生物凭据时点「开启」不给死提示，弹可行动引导（跳系统设置录入）
    var appLockGuideOpen by remember { mutableStateOf(false) }
    var secureOn by remember { mutableStateOf(PrefsStore.secureScreenEnabled(context)) }
    // 匿名使用统计开关（R-20261214-004 · 0.8.22）：读写 StatsReport（关闭=core 清队列零外发）
    var statsOn by remember { mutableStateOf(StatsReport.isEnabled(context)) }

    // 发件箱未处理条数（摘要展示；进页刷新一次）
    LaunchedEffect(state.accounts) {
        outboxCount = runCatching { repo.outboxItems().count { it.state != "sent" } }.getOrDefault(0)
    }

    val languageSummary = when (languagePref) {
        AppLanguage.SYSTEM -> stringResource(R.string.language_system)
        AppLanguage.ZH_CN -> stringResource(R.string.language_zh_hans)
        AppLanguage.ZH_TW -> stringResource(R.string.language_zh_hant)
        AppLanguage.EN -> stringResource(R.string.language_en)
        AppLanguage.KO -> stringResource(R.string.language_ko)
    }

    fun pickLanguage(value: AppLanguage) {
        // 判重：重选当前语言仅关对话框直接返回（防白付一次 recreate + refreshAll 全量重查）
        if (value == languagePref) {
            languageDialogOpen = false
            return
        }
        languagePref = value
        languageDialogOpen = false
        PrefsStore.setAppLanguage(context, value)
        // attachBaseContext 重新包装，即时生效（unwrapActivity 沿包装链取宿主，
        // ContextThemeWrapper 包装下 as? Activity 直转型静默失败）
        unwrapActivity(context)?.recreate()
    }

    LazyColumn(modifier = Modifier.fillMaxSize()) {
        // ===== 分组：常用 =====
        item { JmailGroupHeader(stringResource(R.string.settings_group_common)) }
        item {
            JmailSettingRow(
                Icons.Filled.Notifications,
                stringResource(R.string.settings_row_notifications),
                summary = if (notifyOn) stringResource(R.string.settings_summary_on)
                else stringResource(R.string.settings_summary_off),
                onClick = onOpenNotifications,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Palette,
                stringResource(R.string.settings_row_appearance),
                summary = themeLabel,
                onClick = onOpenAppearance,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Language,
                stringResource(R.string.settings_row_language),
                summary = languageSummary,
                onClick = { languageDialogOpen = true },
            )
        }
        item {
            JmailSwitchRow(
                icon = Icons.Filled.TouchApp,
                label = stringResource(R.string.settings_row_gestures),
                summary = stringResource(R.string.settings_gestures_summary),
                checked = gesturesOn,
                onCheckedChange = { v ->
                    gesturesOn = v
                    PrefsStore.setGesturesEnabled(context, v)
                },
            )
        }
        item {
            // 匿名使用统计开关（R-20261214-004 · 0.8.22）：StatsReport.setEnabled
            // 关闭 ⇒ core 端立即清空离线队列且零外发（fail-silent）
            JmailSwitchRow(
                icon = Icons.Filled.BarChart,
                label = stringResource(R.string.settings_row_stats),
                summary = stringResource(R.string.settings_stats_summary),
                checked = statsOn,
                onCheckedChange = { v ->
                    statsOn = v
                    StatsReport.setEnabled(context, v)
                },
            )
        }
        item {
            // 会话聚合开关（R-20261221-003 · 0.8.22）：默认关=逐封平铺；开=会话线程聚合。
            // 区别于账户层「聚合收件箱 vs 逐账户视图」（Android 无该开关）。
            var threadGroupOn by remember { mutableStateOf(PrefsStore.threadGroupEnabled(context)) }
            JmailSwitchRow(
                icon = Icons.Filled.Forum,
                label = stringResource(R.string.settings_row_thread_group),
                summary = stringResource(R.string.settings_thread_group_summary),
                checked = threadGroupOn,
                onCheckedChange = { v ->
                    threadGroupOn = v
                    PrefsStore.setThreadGroupEnabled(context, v)
                },
            )
        }
        item { JmailSettingDivider() }

        // ===== 分组：账户 =====
        item { JmailGroupHeader(stringResource(R.string.settings_group_account)) }
        item {
            // VIP 会员（VIP 方案 §9.4：Android 此前「有 FFI 无 UI」）
            JmailSettingRow(
                Icons.Filled.Star,
                stringResource(R.string.settings_row_vip),
                summary = when (vipState) {
                    VipUiState.ACTIVE -> stringResource(R.string.vip_state_active)
                    VipUiState.EXPIRED -> stringResource(R.string.vip_state_expired)
                    VipUiState.REVOKED -> stringResource(R.string.vip_state_revoked)
                    VipUiState.INACTIVE -> stringResource(R.string.vip_state_inactive)
                    null -> ""
                },
                onClick = onOpenVip,
            )
        }
        item {
            // 上限判据改读 effectiveAccountLimit（-1 = 不限）：
            // 「已达上限」只在 limit >= 0 且 used >= limit 时出现；不限/未取到一律只显示账户数。
            val used = state.accounts.size
            val over = isAtAccountLimit(accountLimit, used)
            val limit = accountLimit
            JmailSettingRow(
                Icons.Filled.Person,
                stringResource(R.string.settings_row_accounts),
                summary = when {
                    over -> stringResource(
                        R.string.settings_accounts_limit_reached,
                        limit?.toInt() ?: used,
                    )
                    limit != null && limit >= 0 -> "$used/$limit"
                    else -> used.toString()
                },
                // R-20261214-001：账户管理行 → AccountsSettingsScreen（删除/重新授权入口）；
                // 添加账户仍走「添加」入口（openWizardGuarded），不再混用
                onClick = onOpenAccounts,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Inbox,
                stringResource(R.string.settings_row_outbox),
                summary = outboxCount.toString(),
                onClick = onOpenOutbox,
            )
        }
        // 发件身份 CRUD（R-20261211-021 ①：撰写页能切身份，但此前无处新建/改签名/删除）
        item {
            JmailSettingRow(
                Icons.Filled.AlternateEmail,
                stringResource(R.string.settings_row_identities),
                summary = stringResource(R.string.settings_identities_summary),
                onClick = onOpenIdentities,
            )
        }
        item { JmailSettingDivider() }

        // ===== 分组：数据（标签 / 稍后处理 / 规则 / 备份导出）=====
        item { JmailGroupHeader(stringResource(R.string.settings_group_data)) }
        item {
            JmailSettingRow(
                Icons.Filled.Label,
                stringResource(R.string.settings_row_labels),
                onClick = onOpenLabels,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Schedule,
                stringResource(R.string.settings_row_snooze),
                onClick = onOpenSnooze,
            )
        }
        // 规则（R-20261211-019 ①：core 规则引擎早已在跑，此前 Android 端零 UI）
        item {
            JmailSettingRow(
                Icons.Filled.FilterAlt,
                stringResource(R.string.settings_row_rules),
                summary = stringResource(R.string.settings_rules_summary),
                onClick = onOpenRules,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Backup,
                stringResource(R.string.settings_row_backup),
                summary = stringResource(R.string.settings_backup_summary),
                onClick = onOpenBackup,
            )
        }
        item { JmailSettingDivider() }

        // ===== 分组：后台与安全（05 §5 三级收信 + §6 应用锁）=====
        item { JmailGroupHeader(stringResource(R.string.settings_group_background)) }
        item {
            JmailSwitchRow(
                icon = Icons.Filled.Sync,
                label = stringResource(R.string.settings_row_realtime),
                summary = stringResource(R.string.settings_realtime_summary),
                checked = realtimeOn,
                onCheckedChange = { v ->
                    realtimeOn = v
                    PrefsStore.setRealtimeEnabled(context, v)
                    if (v) IdleForegroundService.start(context) else IdleForegroundService.stop(context)
                },
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.Schedule,
                stringResource(R.string.settings_row_sync_interval),
                summary = stringResource(R.string.settings_sync_interval_value, syncInterval),
                onClick = {
                    val next = when (syncInterval) {
                        15 -> 30
                        30 -> 60
                        else -> 15
                    }
                    syncInterval = next
                    PrefsStore.setSyncIntervalMinutes(context, next)
                    SyncScheduler.schedule(context)
                },
            )
        }
        item {
            JmailSwitchRow(
                icon = Icons.Filled.Lock,
                label = stringResource(R.string.settings_row_applock),
                summary = stringResource(R.string.settings_applock_summary),
                checked = appLockOn,
                onCheckedChange = { v ->
                    // R-20261215-008：无凭据时「开启」直达引导（跳系统录入），不落死开关
                    if (v && !AppLock.canAuthenticate(context)) {
                        appLockGuideOpen = true
                    } else {
                        appLockOn = v
                        PrefsStore.setAppLockEnabled(context, v)
                        // 关闭即清闸门状态；开启不立即上锁（避免在设置页被自己锁住），
                        // 下一次冷启动/回前台生效（05 §6 时机口径）。
                        if (!v) AppLock.unlock()
                    }
                },
            )
        }
        // R-20261215-008：无凭据引导弹窗——跳系统「设置 → 安全/生物识别」录入后返回即生效
        if (appLockGuideOpen) {
            item {
                AlertDialog(
                    onDismissRequest = { appLockGuideOpen = false },
                    title = { Text(stringResource(R.string.lock_unavailable)) },
                    text = {
                        Column {
                            Text(stringResource(R.string.lock_unavailable_body))
                            Spacer(Modifier.height(JmailTokens.spacingSm))
                            Text(
                                text = stringResource(R.string.lock_settings_fallback),
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    },
                    confirmButton = {
                        TextButton(onClick = {
                            openSystemCredentialSettings(context)
                            appLockGuideOpen = false
                        }) { Text(stringResource(R.string.lock_go_settings)) }
                    },
                    dismissButton = {
                        TextButton(onClick = { appLockGuideOpen = false }) {
                            Text(stringResource(R.string.dialog_cancel))
                        }
                    },
                )
            }
        }
        item {
            JmailSwitchRow(
                icon = Icons.Filled.Lock,
                label = stringResource(R.string.settings_row_secure_screen),
                summary = stringResource(R.string.settings_secure_screen_summary),
                checked = secureOn,
                enabled = appLockOn,
                onCheckedChange = { v ->
                    secureOn = v
                    PrefsStore.setSecureScreenEnabled(context, v)
                },
            )
        }
        item { JmailSettingDivider() }

        // ===== 分组：通知权限状态（拒绝时给可见入口指引）=====
        if (!NotifyHelper.notificationsGranted(context)) {
            item {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(JmailTokens.settingRowHeight)
                        .clickable { unwrapActivity(context)?.let { NotifyHelper.requestPermission(it) } }
                        .padding(horizontal = JmailTokens.gutterEdge),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = stringResource(R.string.notify_perm_rationale),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.error,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        // ===== 分组：关于 =====
        item { JmailGroupHeader(stringResource(R.string.settings_group_about)) }
        item {
            JmailSettingRow(
                Icons.Filled.Info,
                stringResource(R.string.settings_row_about),
                summary = com.jmail.app.BuildConfig.VERSION_NAME,
                onClick = onOpenAbout,
            )
        }
        item {
            JmailSettingRow(
                Icons.Filled.DeleteSweep,
                stringResource(R.string.settings_row_diagnostics),
                onClick = onOpenDiagnostics,
            )
        }
    }

    // 语言选择对话框：五项单选，当前项 RadioButton 高亮；语言名自名键（不翻译）
    if (languageDialogOpen) {
        AlertDialog(
            onDismissRequest = { languageDialogOpen = false },
            title = { Text(stringResource(R.string.language_dialog_title)) },
            text = {
                Column {
                    LanguageOption(
                        label = stringResource(R.string.language_system),
                        selected = languagePref == AppLanguage.SYSTEM,
                        onSelect = { pickLanguage(AppLanguage.SYSTEM) },
                    )
                    LanguageOption(
                        label = stringResource(R.string.language_zh_hans),
                        selected = languagePref == AppLanguage.ZH_CN,
                        onSelect = { pickLanguage(AppLanguage.ZH_CN) },
                    )
                    LanguageOption(
                        label = stringResource(R.string.language_zh_hant),
                        selected = languagePref == AppLanguage.ZH_TW,
                        onSelect = { pickLanguage(AppLanguage.ZH_TW) },
                    )
                    LanguageOption(
                        label = stringResource(R.string.language_en),
                        selected = languagePref == AppLanguage.EN,
                        onSelect = { pickLanguage(AppLanguage.EN) },
                    )
                    LanguageOption(
                        label = stringResource(R.string.language_ko),
                        selected = languagePref == AppLanguage.KO,
                        onSelect = { pickLanguage(AppLanguage.KO) },
                    )
                }
            },
            confirmButton = {},
        )
    }
}

/**
 * 沿 ContextWrapper 链 unwrap 取宿主 Activity：Compose LocalContext 可能被
 * ContextThemeWrapper 等包装，`as? Activity` 直转型在包装场景静默失败（recreate
 * 不执行、语言不切换）；循环 unwrap baseContext 直到命中 Activity 或链尽。
 */
/**
 * R-20261215-008：跳系统安全设置（含锁屏密码/生物识别录入入口）。
 * 机型不认 SECURITY_SETTINGS 时兜底到系统设置主页（AppLockGuide 的字面量与系统常量一致）。
 */
private fun openSystemCredentialSettings(context: Context) {
    val activity = unwrapActivity(context) ?: return
    runCatching {
        activity.startActivity(Intent(AppLockGuide.ACTION_SECURITY_SETTINGS))
    }.onFailure {
        runCatching { activity.startActivity(Intent(AppLockGuide.ACTION_SETTINGS)) }
    }
}

private fun unwrapActivity(context: Context): Activity? {
    var cur: Context = context
    while (cur is ContextWrapper) {
        if (cur is Activity) return cur
        cur = cur.baseContext
    }
    return null
}

/** 语言对话框选项行：RadioButton + 自名文本，整行命中；无固定宽（文本自适应）。 */
@Composable
private fun LanguageOption(label: String, selected: Boolean, onSelect: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(onClick = onSelect),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = onSelect)
        Spacer(Modifier.width(JmailTokens.spacingSm))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
