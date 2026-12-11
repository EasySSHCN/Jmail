package com.jmail.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density

/**
 * JmailTheme — design/tokens.json v0.2.0 双主题（light/dark 等权，DESIGN.md §1）。
 *
 * Compose Material3 槽位 ↔ tokens.json 对应关系（映射注释，禁止绕过 tokens 写色）：
 *   primary = color.primary            唯一动作色（主按钮/选中文字/未读角标）
 *   onPrimary = color.surface          primary 底上的文字（浅=白/深=面板深色，tokens 既有值）
 *   background = color.bg              窗口底
 *   surface = color.surface            面板/卡片/顶栏
 *   onSurface = color.text             正文
 *   surfaceVariant = color.surfaceAlt  hover/active/嵌入面板（compact 选中态底色）
 *   onSurfaceVariant = color.textSecondary  次要信息/时间/计数灰化
 *   outline / outlineVariant = color.border  1px hairline
 *   error = color.danger               失败/删除语义（DESIGN.md §2 状态色）
 *   secondary = color.textSecondary    语义槽：次要文字（项目无 secondary 语义色，复用 textSecondary，
 *                                      后续如需真 secondary 语义先扩 tokens.json 再回填）
 *   tertiary = color.accent            辅助强调（少量）
 *   *Container 系槽位 = surfaceAlt / surface 等既有 token 值，防 Material 默认紫泄漏。
 */
enum class JmailThemeMode { SYSTEM, LIGHT, DARK }

/** 主题明暗下发（品牌区双皮肤按此判定：浅 J 红 mail 正文色 / 暗 J 白 mail 红，红线 8）。 */
val LocalJmailDarkTheme = staticCompositionLocalOf { false }

/** 主题模式三选（跟随系统/浅/深），设置页接入后经此下发（docs/10 §9 主题机制）。 */
val LocalJmailThemeMode = staticCompositionLocalOf { JmailThemeMode.SYSTEM }

/**
 * 列表密度系数（会话行高等比缩放）：1f = 宽松（默认），0.85f = 紧凑。
 * 由 `JmailTheme` 按 `PrefsStore.ListDensity.rowFactor` 下发，行组件读本值乘基准行高。
 */
val LocalListDensity = staticCompositionLocalOf { 1f }

private fun jmailLightColorScheme(): ColorScheme = lightColorScheme(
    primary = JmailTokens.LightPrimary,
    onPrimary = JmailTokens.LightSurface,
    primaryContainer = JmailTokens.LightSurfaceAlt,
    onPrimaryContainer = JmailTokens.LightPrimary,
    inversePrimary = JmailTokens.LightPrimaryHover,
    secondary = JmailTokens.LightTextSecondary,      // 语义槽复用 textSecondary（见头部注释）
    onSecondary = JmailTokens.LightSurface,
    secondaryContainer = JmailTokens.LightSurfaceAlt,
    onSecondaryContainer = JmailTokens.LightText,
    tertiary = JmailTokens.LightAccent,
    onTertiary = JmailTokens.LightSurface,
    tertiaryContainer = JmailTokens.LightSurfaceAlt,
    onTertiaryContainer = JmailTokens.LightAccent,
    background = JmailTokens.LightBg,
    onBackground = JmailTokens.LightText,
    surface = JmailTokens.LightSurface,
    onSurface = JmailTokens.LightText,
    surfaceVariant = JmailTokens.LightSurfaceAlt,    // = surfaceAlt：hover/active/选中态底
    onSurfaceVariant = JmailTokens.LightTextSecondary,
    surfaceDim = JmailTokens.LightBg,
    surfaceBright = JmailTokens.LightSurface,
    surfaceContainerLowest = JmailTokens.LightSurface,
    surfaceContainerLow = JmailTokens.LightSurface,
    surfaceContainer = JmailTokens.LightSurface,
    surfaceContainerHigh = JmailTokens.LightSurfaceAlt,
    surfaceContainerHighest = JmailTokens.LightSurfaceAlt,
    outline = JmailTokens.LightBorder,
    outlineVariant = JmailTokens.LightBorder,
    error = JmailTokens.LightDanger,
    onError = JmailTokens.LightSurface,
    errorContainer = JmailTokens.LightSurfaceAlt,
    onErrorContainer = JmailTokens.LightDanger,
    inverseSurface = JmailTokens.LightText,
    inverseOnSurface = JmailTokens.LightBg,
    scrim = JmailTokens.LightBg, // 桌面 mask rgba(0,0,0,.35) 的平台遮罩由组件自管，此处仅兜底
)

private fun jmailDarkColorScheme(): ColorScheme = darkColorScheme(
    primary = JmailTokens.DarkPrimary,
    onPrimary = JmailTokens.DarkSurface,
    primaryContainer = JmailTokens.DarkSurfaceAlt,
    onPrimaryContainer = JmailTokens.DarkPrimary,
    inversePrimary = JmailTokens.DarkPrimaryHover,
    secondary = JmailTokens.DarkTextSecondary,
    onSecondary = JmailTokens.DarkSurface,
    secondaryContainer = JmailTokens.DarkSurfaceAlt,
    onSecondaryContainer = JmailTokens.DarkText,
    tertiary = JmailTokens.DarkAccent,
    onTertiary = JmailTokens.DarkSurface,
    tertiaryContainer = JmailTokens.DarkSurfaceAlt,
    onTertiaryContainer = JmailTokens.DarkAccent,
    background = JmailTokens.DarkBg,
    onBackground = JmailTokens.DarkText,
    surface = JmailTokens.DarkSurface,
    onSurface = JmailTokens.DarkText,
    surfaceVariant = JmailTokens.DarkSurfaceAlt,
    onSurfaceVariant = JmailTokens.DarkTextSecondary,
    surfaceDim = JmailTokens.DarkBg,
    surfaceBright = JmailTokens.DarkSurface,
    surfaceContainerLowest = JmailTokens.DarkSurface,
    surfaceContainerLow = JmailTokens.DarkSurface,
    surfaceContainer = JmailTokens.DarkSurface,
    surfaceContainerHigh = JmailTokens.DarkSurfaceAlt,
    surfaceContainerHighest = JmailTokens.DarkSurfaceAlt,
    outline = JmailTokens.DarkBorder,
    outlineVariant = JmailTokens.DarkBorder,
    error = JmailTokens.DarkDanger,
    onError = JmailTokens.DarkSurface,
    errorContainer = JmailTokens.DarkSurfaceAlt,
    onErrorContainer = JmailTokens.DarkDanger,
    inverseSurface = JmailTokens.DarkText,
    inverseOnSurface = JmailTokens.DarkBg,
    scrim = JmailTokens.DarkBg,
)

/**
 * 双主题入口。darkTheme 判定：SYSTEM 跟随系统 / LIGHT / DARK 三选（docs/10 §9：
 * 默认跟随系统，设置内三选，切换即时生效）；每个新组件 light/dark 双验。
 *
 * @param fontScale 字号系数（设置页三档 0.9/1.0/1.15），乘在系统 `fontScale` 之上——
 *   只影响 sp（文字），不影响 dp（间距/行高），因此不会把 56dp 定高行撑破。
 */
@Composable
fun JmailTheme(
    themeMode: JmailThemeMode = JmailThemeMode.SYSTEM,
    darkTheme: Boolean = when (themeMode) {
        JmailThemeMode.SYSTEM -> isSystemInDarkTheme()
        JmailThemeMode.LIGHT -> false
        JmailThemeMode.DARK -> true
    },
    fontScale: Float = 1f,
    content: @Composable () -> Unit,
) {
    val baseDensity = LocalDensity.current
    val scaledDensity = remember(baseDensity, fontScale) {
        Density(baseDensity.density, baseDensity.fontScale * fontScale)
    }
    CompositionLocalProvider(
        LocalJmailDarkTheme provides darkTheme,
        LocalJmailThemeMode provides themeMode,
        LocalDensity provides scaledDensity,
    ) {
        MaterialTheme(
            colorScheme = if (darkTheme) jmailDarkColorScheme() else jmailLightColorScheme(),
            typography = JmailTypography,
            content = content,
        )
    }
}
