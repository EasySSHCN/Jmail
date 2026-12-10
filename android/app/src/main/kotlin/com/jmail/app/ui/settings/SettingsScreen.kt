package com.jmail.app.ui.settings

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrefsStore.AppLanguage
import com.jmail.app.ui.theme.JmailTokens

/**
 * 设置 Tab（docs/10 §4 #13：分组列表形态——行 56dp `mobile.settingRowHeight`、
 * 分组头 600 字重；子页推栈随 W5+ 波）。本波接线：「账户管理」行 → 账户向导（内测口径），
 * 并显示当前账户数摘要；「列表手势」开关行（W5-W6：PrefsStore 持久化，默认开，§5.1）；
 * 「语言」行（四语波：AlertDialog 单选五项，选中即写 PrefsStore + Activity.recreate()，
 * 语言名一律自名键不翻译）。
 * 长度适配（英/韩文长于中文）：右侧 summary 一律 maxLines=1 + Ellipsis（不挤爆 56dp 行）。
 */
@Composable
fun SettingsScreen(repo: MailRepository, onOpenWizard: () -> Unit) {
    val state by repo.state.collectAsState()
    val context = LocalContext.current
    var gesturesOn by remember { mutableStateOf(PrefsStore.gesturesEnabled(context)) }
    // 语言偏好（四语波）：remember 读 PrefsStore，与 gesturesOn 同风格
    var languagePref by remember { mutableStateOf(PrefsStore.appLanguage(context)) }
    var languageDialogOpen by remember { mutableStateOf(false) }

    // 语言行 summary = 当前语言自名（system 显示「跟随系统」文案）；when 穷尽五档分支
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
        // ===== 分组：常用（分组头 600）=====
        item { GroupHeader(stringResource(R.string.settings_group_common)) }
        item { SettingRow(Icons.Filled.Notifications, stringResource(R.string.settings_row_notifications)) }
        item { SettingRow(Icons.Filled.Palette, stringResource(R.string.settings_row_appearance)) }
        item {
            // 语言行（四语波）：Icons.Filled.Language + 当前语言自名 summary，点击弹单选对话框
            SettingRow(
                Icons.Filled.Language,
                stringResource(R.string.settings_row_language),
                summary = languageSummary,
                onClick = { languageDialogOpen = true },
            )
        }
        item {
            // 列表手势开关（docs/10 §5.1：默认开；关时长按 = 等价动作菜单）
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(JmailTokens.settingRowHeight)
                    .padding(horizontal = JmailTokens.gutterEdge),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.Filled.TouchApp,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.width(JmailTokens.spacingLg))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = stringResource(R.string.settings_row_gestures),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                    Text(
                        text = stringResource(R.string.settings_gestures_summary),
                        style = MaterialTheme.typography.labelMedium, // xs 灰
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1, // 英/韩文摘要长于中文：单行省略防 56dp 行被挤爆
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Switch(
                    checked = gesturesOn,
                    onCheckedChange = { v ->
                        gesturesOn = v
                        PrefsStore.setGesturesEnabled(context, v)
                    },
                )
            }
        }
        item { Divider() }
        // ===== 分组：账户（真数据摘要：N 个账户；账户管理 → 向导）=====
        item { GroupHeader(stringResource(R.string.settings_group_account)) }
        item {
            SettingRow(
                Icons.Filled.Person,
                stringResource(R.string.settings_row_accounts),
                summary = state.accounts.size.toString(),
                onClick = onOpenWizard,
            )
        }
        item { SettingRow(Icons.Filled.Settings, stringResource(R.string.settings_row_outbox)) }
        item { Divider() }
        // ===== 分组：关于 =====
        item { GroupHeader(stringResource(R.string.settings_group_about)) }
        item { SettingRow(Icons.Filled.Info, stringResource(R.string.settings_row_about)) }
        item { SettingRow(Icons.Filled.Notifications, stringResource(R.string.settings_row_diagnostics)) }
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

@Composable
private fun GroupHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleMedium, // base 14 + 600 字重纪律
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier
            .fillMaxWidth()
            .padding(
                horizontal = JmailTokens.gutterEdge,
                vertical = JmailTokens.spacingMd,
            ),
    )
}

/** 设置行：高 56dp（settingRowHeight），图标 + 文字 + 右侧摘要/chevron，命中区全行。 */
@Composable
private fun SettingRow(
    icon: ImageVector,
    label: String,
    summary: String? = null,
    onClick: () -> Unit = {},
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(onClick = onClick)
            .padding(horizontal = JmailTokens.gutterEdge),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(JmailTokens.spacingLg))
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        if (summary != null) {
            Text(
                text = summary,
                style = MaterialTheme.typography.labelMedium, // 右侧摘要 xs 灰
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1, // 英/韩文摘要长于中文：单行省略（label weight(1f) 主文本可伸缩）
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
        }
        Icon(
            Icons.AutoMirrored.Filled.KeyboardArrowRight,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun Divider() {
    HorizontalDivider(
        color = MaterialTheme.colorScheme.outlineVariant,
        modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
    )
}
