package com.jmail.app.ui.settings

import android.app.TimePickerDialog
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccessTime
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.theme.JmailTokens
import java.util.Locale

/**
 * 通知设置页（05 §6 通知与免打扰）：
 * - 新邮件通知总开关（关 = 全部邮件类通知静默，安全/发送失败仍按各自渠道）；
 * - 按账户静音（多渠道账户场景，`muted_account_ids` 持久化）；
 * - 免打扰时段（起/止，支持跨零点，如 22:00–08:00）；
 * - 锁屏预览（关 = PublicVersion 只显示「新邮件 N 封」）；
 * - 智能通知 Pro（占位：规则判定由 core 后续波次提供；渠道 `mail_important` 已按
 *   R-20261111-011 ④ 移除 —— 无判定源时它只会是一个空转渠道，待 Pro 判定源落地再连同生产者加回）。
 */
@Composable
fun NotificationSettingsScreen(repo: MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val state by repo.state.collectAsState()
    var enabled by remember { mutableStateOf(PrefsStore.notificationsEnabled(context)) }
    var mutedIds by remember { mutableStateOf(PrefsStore.mutedAccountIds(context)) }
    var quietEnabled by remember { mutableStateOf(PrefsStore.quietHoursEnabled(context)) }
    var quietStart by remember { mutableStateOf(PrefsStore.quietStartMinute(context)) }
    var quietEnd by remember { mutableStateOf(PrefsStore.quietEndMinute(context)) }
    var lockPreview by remember { mutableStateOf(PrefsStore.lockScreenPreview(context)) }
    var proEnabled by remember { mutableStateOf(PrefsStore.smartNotifyPro(context)) }

    fun minuteLabel(minute: Int): String =
        String.format(Locale.US, "%02d:%02d", minute / 60, minute % 60)

    fun pickTime(initial: Int, onPicked: (Int) -> Unit) {
        TimePickerDialog(
            context,
            { _, hour, minute -> onPicked(hour * 60 + minute) },
            initial / 60,
            initial % 60,
            true,
        ).show()
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        JmailSubPageBar(title = stringResource(R.string.notify_title), onBack = onBack)

        JmailGroupHeader(stringResource(R.string.notify_group_mail))
        JmailSwitchRow(
            icon = Icons.Filled.Notifications,
            label = stringResource(R.string.notify_new_mail),
            summary = stringResource(R.string.notify_new_mail_summary),
            checked = enabled,
            onCheckedChange = { v ->
                enabled = v
                PrefsStore.setNotificationsEnabled(context, v)
            },
        )
        JmailSettingDivider()

        // ===== 按账户静音 =====
        JmailGroupHeader(stringResource(R.string.notify_group_account_mute))
        if (state.accounts.isEmpty()) {
            Text(
                text = stringResource(R.string.notify_no_account),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.height(JmailTokens.touchTargetMin),
            )
        } else {
            state.accounts.forEach { acc ->
                val label = acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email
                JmailSwitchRow(
                    icon = null,
                    label = label,
                    summary = stringResource(R.string.notify_account_mute_summary),
                    checked = acc.id in mutedIds,
                    enabled = enabled,
                    onCheckedChange = { muted ->
                        PrefsStore.setAccountMuted(context, acc.id, muted)
                        mutedIds = PrefsStore.mutedAccountIds(context)
                    },
                )
            }
        }
        JmailSettingDivider()

        // ===== 免打扰 =====
        JmailGroupHeader(stringResource(R.string.notify_group_dnd))
        JmailSwitchRow(
            icon = Icons.Filled.Bedtime,
            label = stringResource(R.string.notify_dnd_enable),
            summary = stringResource(R.string.notify_dnd_summary),
            checked = quietEnabled,
            onCheckedChange = { v ->
                quietEnabled = v
                PrefsStore.setQuietHoursEnabled(context, v)
            },
        )
        JmailSettingRow(
            icon = Icons.Filled.AccessTime,
            label = stringResource(R.string.notify_dnd_start),
            summary = minuteLabel(quietStart),
            enabled = quietEnabled,
            onClick = {
                pickTime(quietStart) { picked ->
                    quietStart = picked
                    PrefsStore.setQuietHours(context, quietStart, quietEnd)
                }
            },
        )
        JmailSettingRow(
            icon = Icons.Filled.AccessTime,
            label = stringResource(R.string.notify_dnd_end),
            summary = minuteLabel(quietEnd),
            enabled = quietEnabled,
            onClick = {
                pickTime(quietEnd) { picked ->
                    quietEnd = picked
                    PrefsStore.setQuietHours(context, quietStart, quietEnd)
                }
            },
        )
        JmailSettingDivider()

        // ===== 隐私 =====
        JmailGroupHeader(stringResource(R.string.notify_group_privacy))
        JmailSwitchRow(
            icon = Icons.Filled.Lock,
            label = stringResource(R.string.notify_lock_preview),
            summary = stringResource(R.string.notify_lock_preview_summary),
            checked = lockPreview,
            onCheckedChange = { v ->
                lockPreview = v
                PrefsStore.setLockScreenPreview(context, v)
            },
        )
        JmailSettingDivider()

        // ===== 智能通知（Pro 占位）=====
        JmailGroupHeader(stringResource(R.string.notify_pro_title))
        JmailSwitchRow(
            icon = Icons.Filled.Star,
            label = stringResource(R.string.notify_pro_switch),
            summary = stringResource(R.string.notify_pro_summary),
            checked = proEnabled,
            enabled = false, // Pro 未上线：置灰（避免开关可点但无规则引擎）
            onCheckedChange = { v ->
                proEnabled = v
                PrefsStore.setSmartNotifyPro(context, v)
            },
        )
        Text(
            text = stringResource(R.string.notify_pro_soon),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}
