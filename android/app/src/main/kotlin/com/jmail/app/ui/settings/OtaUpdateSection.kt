package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.jmail.app.R
import com.jmail.app.data.PrefsStore
import com.jmail.app.ota.OtaAutoCheckMode
import com.jmail.app.ota.OtaError
import com.jmail.app.ota.OtaInstaller
import com.jmail.app.ota.OtaManager
import com.jmail.app.ota.OtaPhase
import com.jmail.app.ota.OtaStage
import com.jmail.app.ui.theme.JmailTokens
import java.util.Locale

/**
 * 设置→关于「更新」区块（0.8.20 OTA 开发阶段）：
 * 检查更新（手动）/ 自动检查频率（每次启动·每天·每周·关闭）/ Beta 渠道 /
 * 新版弹窗 / 下载进度 / 校验中 / 等待安装或权限引导 / 结果 + 重试 + 官网下载。
 * 强制更新（minVersion/forced）弹窗不可关闭、不可忽略。
 */
@Composable
internal fun OtaUpdateSection(onBeforeManualCheck: () -> Unit = {}) {
    val context = LocalContext.current
    LaunchedEffect(Unit) { OtaManager.init(context) }
    val state by OtaManager.state.collectAsState()
    val phase = state.phase
    val installed = remember { runCatching { OtaInstaller.installedInfo(context) }.getOrNull() }
    var autoMode by remember { mutableStateOf(OtaAutoCheckMode.fromName(PrefsStore.otaAutoCheckModeName(context))) }
    var beta by remember { mutableStateOf(PrefsStore.otaBetaChannel(context)) }
    var autoDialogOpen by remember { mutableStateOf(false) }
    var dismissedFor by remember { mutableLongStateOf(-1L) }
    var linkFailed by remember { mutableStateOf(false) }

    // 从“安装未知应用”系统设置返回：已授权则自动继续安装
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) OtaManager.onResumeFromSettings()
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    fun openOfficial() {
        linkFailed = !OtaManager.openOfficialDownload(context)
    }

    JmailGroupHeader(stringResource(R.string.ota_group_title))
    JmailSettingRow(
        icon = Icons.Filled.Refresh,
        label = stringResource(R.string.about_check_update),
        summary = otaSummary(phase),
        enabled = phase !is OtaPhase.Checking && phase !is OtaPhase.Downloading &&
            phase !is OtaPhase.Verifying && phase !is OtaPhase.WaitingPermission &&
            phase !is OtaPhase.AwaitingInstall,
        onClick = {
            onBeforeManualCheck()
            OtaManager.checkAsync(manual = true)
        },
    )
    JmailSettingRow(
        icon = Icons.Filled.Schedule,
        label = stringResource(R.string.ota_auto_check_title),
        summary = stringResource(otaAutoCheckLabelRes(autoMode)),
        onClick = { autoDialogOpen = true },
    )
    JmailSwitchRow(
        icon = Icons.Filled.Build,
        label = stringResource(R.string.ota_beta_title),
        summary = stringResource(R.string.ota_beta_summary),
        checked = beta,
        onCheckedChange = { v ->
            beta = v
            OtaManager.setBetaChannel(context, v)
        },
    )
    if (linkFailed) {
        Text(
            text = stringResource(R.string.ota_open_link_failed),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
    }
    if (phase !is OtaPhase.Idle && phase !is OtaPhase.Checking) {
        OtaPhaseCard(
            phase = phase,
            installedVersionName = installed?.versionName ?: "",
            installedVersionCode = installed?.versionCode ?: 0L,
            onRetryCheck = { OtaManager.checkAsync(manual = true) },
            onDownload = { OtaManager.downloadAndInstall(context) },
            onRetryInstall = { OtaManager.retryInstall(context) },
            onOpenPermission = { OtaManager.openInstallPermissionSettings(context) },
            onIgnore = { OtaManager.ignoreCurrent(context) },
            onOfficial = { openOfficial() },
        )
    }

    // 新版弹窗（自动/手动发现均可弹出；强制更新不可关闭）
    val available = phase as? OtaPhase.Available
    if (available != null && dismissedFor != available.candidate.variant.versionCode) {
        val cand = available.candidate
        AlertDialog(
            onDismissRequest = { if (!cand.forced) dismissedFor = cand.variant.versionCode },
            title = {
                Text(
                    if (cand.forced) stringResource(R.string.ota_update_forced_title)
                    else stringResource(R.string.ota_update_available_title, cand.variant.version),
                )
            },
            text = {
                Column {
                    Text(
                        text = stringResource(
                            R.string.ota_current_version,
                            installed?.versionName ?: "",
                            installed?.versionCode ?: 0L,
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        text = stringResource(
                            R.string.ota_latest_version,
                            cand.variant.version,
                            cand.variant.versionCode,
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    if (cand.variant.notes.isNotBlank()) {
                        Spacer(Modifier.height(JmailTokens.spacingSm))
                        Text(
                            text = stringResource(R.string.ota_update_notes),
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            text = cand.variant.notes,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    if (cand.forced) {
                        Spacer(Modifier.height(JmailTokens.spacingSm))
                        Text(
                            text = stringResource(R.string.ota_update_forced_body),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    dismissedFor = cand.variant.versionCode
                    OtaManager.downloadAndInstall(context)
                }) { Text(stringResource(R.string.ota_update_now)) }
            },
            dismissButton = {
                if (!cand.forced) {
                    Row {
                        TextButton(onClick = {
                            OtaManager.ignoreCurrent(context)
                            dismissedFor = cand.variant.versionCode
                        }) { Text(stringResource(R.string.ota_update_ignore)) }
                        TextButton(onClick = { dismissedFor = cand.variant.versionCode }) {
                            Text(stringResource(R.string.ota_update_later))
                        }
                    }
                }
            },
        )
    }

    // minVersion 阻断：强制引导官网手动下载（不可关闭/不可忽略）
    val manual = phase as? OtaPhase.ManualRequired
    if (manual != null) {
        AlertDialog(
            onDismissRequest = { },
            title = { Text(stringResource(R.string.ota_update_forced_title)) },
            text = {
                Column {
                    Text(
                        text = stringResource(
                            R.string.ota_current_version,
                            installed?.versionName ?: "",
                            installed?.versionCode ?: 0L,
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        text = stringResource(
                            R.string.ota_latest_version,
                            manual.variant.version,
                            manual.variant.versionCode,
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    Text(
                        text = stringResource(R.string.ota_manual_body),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = { openOfficial() }) {
                    Text(stringResource(R.string.ota_update_official))
                }
            },
        )
    }

    if (autoDialogOpen) {
        AlertDialog(
            onDismissRequest = { autoDialogOpen = false },
            title = { Text(stringResource(R.string.ota_auto_check_dialog_title)) },
            text = {
                Column {
                    OtaAutoCheckMode.entries.forEach { mode ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(JmailTokens.settingRowHeight)
                                .clickable {
                                    autoMode = mode
                                    autoDialogOpen = false
                                    OtaManager.setAutoCheckMode(context, mode)
                                },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(
                                selected = autoMode == mode,
                                onClick = {
                                    autoMode = mode
                                    autoDialogOpen = false
                                    OtaManager.setAutoCheckMode(context, mode)
                                },
                            )
                            Spacer(Modifier.width(JmailTokens.spacingSm))
                            Text(
                                text = stringResource(otaAutoCheckLabelRes(mode)),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            },
            confirmButton = {},
        )
    }
}

@Composable
private fun OtaPhaseCard(
    phase: OtaPhase,
    installedVersionName: String,
    installedVersionCode: Long,
    onRetryCheck: () -> Unit,
    onDownload: () -> Unit,
    onRetryInstall: () -> Unit,
    onOpenPermission: () -> Unit,
    onIgnore: () -> Unit,
    onOfficial: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
    ) {
        when (phase) {
            is OtaPhase.UpToDate -> {
                OtaCardText(stringResource(R.string.ota_state_up_to_date), secondary = true)
            }
            is OtaPhase.Available -> {
                val c = phase.candidate
                OtaCardText(
                    stringResource(R.string.ota_current_version, installedVersionName, installedVersionCode),
                )
                OtaCardText(
                    stringResource(R.string.ota_latest_version, c.variant.version, c.variant.versionCode),
                )
                if (c.variant.notes.isNotBlank()) {
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    OtaCardText(stringResource(R.string.ota_update_notes), secondary = true)
                    OtaCardText(c.variant.notes)
                }
                if (c.forced) {
                    Spacer(Modifier.height(JmailTokens.spacingSm))
                    OtaCardText(stringResource(R.string.ota_update_forced_body), error = true)
                }
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                    Button(onClick = onDownload) { Text(stringResource(R.string.ota_update_now)) }
                    if (!c.forced) {
                        OutlinedButton(onClick = onIgnore) {
                            Text(stringResource(R.string.ota_update_ignore))
                        }
                    }
                }
                TextButton(onClick = onOfficial) {
                    Text(stringResource(R.string.ota_update_official))
                }
            }
            is OtaPhase.Downloading -> {
                val fraction = if (phase.total > 0L) {
                    (phase.downloaded.toFloat() / phase.total.toFloat()).coerceIn(0f, 1f)
                } else {
                    0f
                }
                LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
                Spacer(Modifier.height(JmailTokens.spacingSm))
                OtaCardText(
                    stringResource(
                        R.string.ota_download_progress,
                        phase.percent,
                        formatBytes(phase.downloaded),
                        formatBytes(phase.total),
                    ),
                    secondary = true,
                )
            }
            is OtaPhase.Verifying -> {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(JmailTokens.spacingSm))
                    OtaCardText(stringResource(R.string.ota_verifying), secondary = true)
                }
            }
            is OtaPhase.ManualRequired -> {
                OtaCardText(stringResource(R.string.ota_update_forced_title))
                OtaCardText(stringResource(R.string.ota_manual_body), secondary = true)
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Button(onClick = onOfficial) { Text(stringResource(R.string.ota_update_official)) }
            }
            is OtaPhase.Deferred -> {
                OtaCardText(stringResource(R.string.ota_deferred_short))
                OtaCardText(stringResource(R.string.ota_deferred_body), secondary = true)
                Spacer(Modifier.height(JmailTokens.spacingSm))
                TextButton(onClick = onOfficial) { Text(stringResource(R.string.ota_update_official)) }
            }
            is OtaPhase.WaitingPermission -> {
                OtaCardText(stringResource(R.string.ota_waiting_permission_title))
                OtaCardText(stringResource(R.string.ota_waiting_permission_body), secondary = true)
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                    Button(onClick = onOpenPermission) {
                        Text(stringResource(R.string.ota_open_permission_settings))
                    }
                    TextButton(onClick = onOfficial) {
                        Text(stringResource(R.string.ota_update_official))
                    }
                }
            }
            is OtaPhase.AwaitingInstall -> {
                OtaCardText(stringResource(R.string.ota_waiting_install_title))
                OtaCardText(stringResource(R.string.ota_waiting_install_body), secondary = true)
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                    Button(onClick = onRetryInstall) {
                        Text(stringResource(R.string.ota_open_installer))
                    }
                    TextButton(onClick = onOfficial) {
                        Text(stringResource(R.string.ota_update_official))
                    }
                }
            }
            is OtaPhase.Failed -> {
                OtaCardText(
                    stringResource(R.string.ota_failure_title, otaErrorText(phase.code)),
                    error = true,
                )
                Spacer(Modifier.height(JmailTokens.spacingSm))
                Row(horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                    Button(onClick = {
                        when {
                            phase.stage == OtaStage.CHECK -> onRetryCheck()
                            phase.stage == OtaStage.INSTALL && phase.code != OtaError.DOWNLOAD -> onRetryInstall()
                            else -> onDownload()
                        }
                    }) { Text(stringResource(R.string.ota_update_retry)) }
                    TextButton(onClick = onOfficial) {
                        Text(stringResource(R.string.ota_update_official))
                    }
                }
            }
            else -> Unit
        }
    }
}

@Composable
private fun OtaCardText(text: String, secondary: Boolean = false, error: Boolean = false) {
    Text(
        text = text,
        style = if (secondary) MaterialTheme.typography.labelMedium else MaterialTheme.typography.bodyMedium,
        color = when {
            error -> MaterialTheme.colorScheme.error
            secondary -> MaterialTheme.colorScheme.onSurfaceVariant
            else -> MaterialTheme.colorScheme.onSurface
        },
    )
}

@Composable
private fun otaSummary(phase: OtaPhase): String? = when (phase) {
    is OtaPhase.Checking -> stringResource(R.string.about_update_checking)
    is OtaPhase.UpToDate -> stringResource(R.string.about_update_latest)
    is OtaPhase.Available -> stringResource(R.string.ota_check_summary_available, phase.candidate.variant.version)
    is OtaPhase.Downloading -> stringResource(R.string.ota_downloading)
    is OtaPhase.Verifying -> stringResource(R.string.ota_verifying)
    is OtaPhase.ManualRequired -> stringResource(R.string.ota_manual_short)
    is OtaPhase.Deferred -> stringResource(R.string.ota_deferred_short)
    is OtaPhase.WaitingPermission, is OtaPhase.AwaitingInstall -> stringResource(R.string.ota_waiting_short)
    is OtaPhase.Failed -> if (phase.stage == OtaStage.CHECK) {
        stringResource(R.string.ota_check_failed_short)
    } else {
        stringResource(R.string.ota_update_failed_short)
    }
    else -> null
}

@Composable
private fun otaErrorText(code: String): String = when (code) {
    OtaError.NETWORK -> stringResource(R.string.ota_err_network)
    OtaError.HTTP -> stringResource(R.string.ota_err_http)
    OtaError.SIGNATURE -> stringResource(R.string.ota_err_signature)
    OtaError.SIGNATURE_UNAVAILABLE -> stringResource(R.string.ota_err_verify_unavailable)
    OtaError.MANIFEST -> stringResource(R.string.ota_err_manifest)
    OtaError.DOMAIN -> stringResource(R.string.ota_err_domain)
    OtaError.APP_ID -> stringResource(R.string.ota_err_app_id)
    OtaError.URL -> stringResource(R.string.ota_err_url)
    OtaError.DOWNLOAD -> stringResource(R.string.ota_err_download)
    OtaError.SIZE -> stringResource(R.string.ota_err_size)
    OtaError.SHA -> stringResource(R.string.ota_err_sha)
    OtaError.APK_INFO -> stringResource(R.string.ota_err_apk)
    OtaError.APK_PACKAGE -> stringResource(R.string.ota_err_apk_package)
    OtaError.APK_VERSION -> stringResource(R.string.ota_err_apk_version)
    OtaError.APK_SIGNATURE -> stringResource(R.string.ota_err_apk_cert)
    OtaError.PERMISSION -> stringResource(R.string.ota_err_permission)
    OtaError.INSTALLER -> stringResource(R.string.ota_err_installer)
    OtaError.PRIVACY -> stringResource(R.string.ota_err_privacy)
    else -> stringResource(R.string.ota_err_unknown)
}

private fun otaAutoCheckLabelRes(mode: OtaAutoCheckMode): Int = when (mode) {
    OtaAutoCheckMode.LAUNCH -> R.string.ota_auto_check_launch
    OtaAutoCheckMode.DAILY -> R.string.ota_auto_check_daily
    OtaAutoCheckMode.WEEKLY -> R.string.ota_auto_check_weekly
    OtaAutoCheckMode.OFF -> R.string.ota_auto_check_off
}

private fun formatBytes(bytes: Long): String = when {
    bytes >= 1024L * 1024L -> String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
    bytes >= 1024L -> String.format(Locale.US, "%.1f KB", bytes / 1024.0)
    else -> "$bytes B"
}
