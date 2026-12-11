package com.jmail.app.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.jmail.app.R
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.theme.JmailThemeMode
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.UiPrefs

/**
 * 外观设置页（docs/10 §9 主题机制 + 本波新增字号/列表密度）：
 * - 主题三态：跟随系统 / 浅色 / 深色 —— 即时生效（[UiPrefs] 推流，不重建 Activity）且持久化；
 * - 字号：小 / 标准 / 大 —— 走 `LocalDensity.fontScale` 系数，正文与控件同步放大；
 * - 列表密度：宽松 / 紧凑 —— 会话行高系数（紧凑 = 0.85×72dp，docs/10 §13 风险 10 的兜底开关）。
 * 全部落 [PrefsStore]（重启保留），值域枚举 name 序列化 → 追加档位零迁移。
 */
@Composable
fun AppearanceSettingsScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val themeMode by UiPrefs.themeMode.collectAsState()
    val fontScale by UiPrefs.fontScale.collectAsState()
    val density by UiPrefs.listDensity.collectAsState()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        JmailSubPageBar(title = stringResource(R.string.appearance_title), onBack = onBack)

        // ===== 主题 =====
        JmailGroupHeader(stringResource(R.string.appearance_group_theme))
        JmailThemeMode.entries.forEach { mode ->
            JmailRadioRow(
                label = when (mode) {
                    JmailThemeMode.SYSTEM -> stringResource(R.string.theme_system)
                    JmailThemeMode.LIGHT -> stringResource(R.string.theme_light)
                    JmailThemeMode.DARK -> stringResource(R.string.theme_dark)
                },
                selected = themeMode == mode,
                onSelect = { UiPrefs.setThemeMode(context, mode) },
            )
        }
        JmailSettingDivider()

        // ===== 字号 =====
        JmailGroupHeader(stringResource(R.string.appearance_group_font))
        PrefsStore.FontScale.entries.forEach { scale ->
            JmailRadioRow(
                label = when (scale) {
                    PrefsStore.FontScale.SMALL -> stringResource(R.string.font_small)
                    PrefsStore.FontScale.NORMAL -> stringResource(R.string.font_normal)
                    PrefsStore.FontScale.LARGE -> stringResource(R.string.font_large)
                },
                selected = fontScale == scale,
                onSelect = { UiPrefs.setFontScale(context, scale) },
            )
        }
        JmailSettingDivider()

        // ===== 列表密度 =====
        JmailGroupHeader(stringResource(R.string.appearance_group_density))
        PrefsStore.ListDensity.entries.forEach { item ->
            JmailRadioRow(
                label = when (item) {
                    PrefsStore.ListDensity.COMFORTABLE -> stringResource(R.string.density_comfortable)
                    PrefsStore.ListDensity.COMPACT -> stringResource(R.string.density_compact)
                },
                selected = density == item,
                onSelect = { UiPrefs.setListDensity(context, item) },
            )
        }

        Spacer(Modifier.height(JmailTokens.spacingXl))
        Text(
            text = stringResource(R.string.appearance_hint),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}
