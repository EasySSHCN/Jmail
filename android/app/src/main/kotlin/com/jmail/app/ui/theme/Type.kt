package com.jmail.app.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight

/**
 * Jmail Typography — 字号六级映射（tokens.fontSize：xs12/sm13/base14/lg16/title18/page22）。
 *
 * 字重纪律（DESIGN.md §3）：400 正文 / 600 品牌名·标题·active 行·未读主题 /
 * 700 仅保留给未读发件人（[UnreadSenderTextStyle]）。无 800/900（DESIGN.md Don't）。
 */
val JmailTypography = Typography(
    // page 22 —— 页面级大标题
    displayLarge = TextStyle(fontSize = JmailTokens.fontSizePage, fontWeight = FontWeight.Normal),
    displayMedium = TextStyle(fontSize = JmailTokens.fontSizePage, fontWeight = FontWeight.Normal),
    displaySmall = TextStyle(fontSize = JmailTokens.fontSizeTitle, fontWeight = FontWeight.Normal),
    // title 18 —— 页面标题
    headlineLarge = TextStyle(fontSize = JmailTokens.fontSizeTitle, fontWeight = FontWeight.SemiBold),
    headlineMedium = TextStyle(fontSize = JmailTokens.fontSizeTitle, fontWeight = FontWeight.SemiBold),
    headlineSmall = TextStyle(fontSize = JmailTokens.fontSizeLg, fontWeight = FontWeight.SemiBold),
    // 标题/分组头一律 600（字重纪律）
    titleLarge = TextStyle(fontSize = JmailTokens.fontSizeTitle, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = JmailTokens.fontSizeBase, fontWeight = FontWeight.SemiBold),
    titleSmall = TextStyle(fontSize = JmailTokens.fontSizeSm, fontWeight = FontWeight.SemiBold),
    // 正文 base 14（DESIGN.md §3：正文 base=14，UI 紧凑）；lg 16 留给正文强调位
    bodyLarge = TextStyle(fontSize = JmailTokens.fontSizeLg, fontWeight = FontWeight.Normal),
    bodyMedium = TextStyle(fontSize = JmailTokens.fontSizeBase, fontWeight = FontWeight.Normal),
    bodySmall = TextStyle(fontSize = JmailTokens.fontSizeSm, fontWeight = FontWeight.Normal),
    // 辅助信息 xs 12 + 灰化（时间/计数/snippet 由调用方配 onSurfaceVariant）
    labelLarge = TextStyle(fontSize = JmailTokens.fontSizeSm, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = JmailTokens.fontSizeXs, fontWeight = FontWeight.Normal),
    labelSmall = TextStyle(fontSize = JmailTokens.fontSizeXs, fontWeight = FontWeight.Normal),
)

/** 未读发件人专用样式：base 14 + 700（全工程唯一 700 使用点，DESIGN.md §3 字重纪律）。 */
val UnreadSenderTextStyle = TextStyle(
    fontSize = JmailTokens.fontSizeBase,
    fontWeight = FontWeight.Bold,
)
