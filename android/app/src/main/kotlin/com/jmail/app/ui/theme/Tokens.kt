package com.jmail.app.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * JmailTokens — design/tokens.json v0.2.0（2026-12-09）派生常量。
 *
 * 纪律（DESIGN.md 头部 + AGENTS.md §4）：数值唯一权威 = Jmail/design/tokens.json，
 * 本 object 全部数值逐字抄录，禁止新增任何 tokens.json 之外的色值/魔法数；
 * tokens.json 升版时先改 JSON 再同步本文件（升版流程 docs/10 §1.3）。
 *
 * 唯一例外（非 UI 色，规范钦定）：[BrandRed] / [BrandWhite] 来自 DESIGN.md §4「品牌区」
 * 与 AGENTS.md 红线 8（LOGO+Jmail 字符双皮肤搭配，永久强制），属品牌资产色而非 UI token。
 */
object JmailTokens {

    // ===== color.light（13 值，逐字对齐 tokens.json v0.2.0）=====
    val LightBg = Color(0xFFF5F7FA)
    val LightSurface = Color(0xFFFFFFFF)
    val LightSurfaceAlt = Color(0xFFEEF2F7)
    val LightPrimary = Color(0xFF2563EB)
    val LightPrimaryHover = Color(0xFF1D4ED8)
    val LightAccent = Color(0xFF0EA5E9)
    val LightSuccess = Color(0xFF16A34A)
    val LightWarning = Color(0xFFD97706)
    val LightDanger = Color(0xFFDC2626)
    val LightText = Color(0xFF1F2937)
    val LightTextSecondary = Color(0xFF6B7280)
    val LightBorder = Color(0xFFD1D5DB)
    val LightUnreadBadge = Color(0xFF2563EB)

    // ===== color.dark（13 值，逐字对齐）=====
    val DarkBg = Color(0xFF111827)
    val DarkSurface = Color(0xFF1F2937)
    val DarkSurfaceAlt = Color(0xFF273449)
    val DarkPrimary = Color(0xFF60A5FA)
    val DarkPrimaryHover = Color(0xFF93C5FD)
    val DarkAccent = Color(0xFF38BDF8)
    val DarkSuccess = Color(0xFF4ADE80)
    val DarkWarning = Color(0xFFFBBF24)
    val DarkDanger = Color(0xFFF87171)
    val DarkText = Color(0xFFE5E7EB)
    val DarkTextSecondary = Color(0xFF9CA3AF)
    val DarkBorder = Color(0xFF374151)
    val DarkUnreadBadge = Color(0xFF60A5FA)

    // ===== 品牌区双皮肤（DESIGN.md §4 / AGENTS.md 红线 8，非 tokens UI 色）=====
    val BrandRed = Color(0xFFEF5350)   // 浅色「J」/ 暗色「mail」
    val BrandWhite = Color(0xFFFFFFFF) // 暗色「J」

    // ===== fontSize（六级）=====
    val fontSizeXs: TextUnit = 12.sp
    val fontSizeSm: TextUnit = 13.sp
    val fontSizeBase: TextUnit = 14.sp
    val fontSizeLg: TextUnit = 16.sp
    val fontSizeTitle: TextUnit = 18.sp
    val fontSizePage: TextUnit = 22.sp

    // ===== spacing =====
    val spacingUnit: Dp = 4.dp
    val spacingXs: Dp = 4.dp
    val spacingSm: Dp = 8.dp
    val spacingMd: Dp = 12.dp
    val spacingLg: Dp = 16.dp
    val spacingXl: Dp = 24.dp
    val listRowHeight: Dp = 44.dp        // 侧栏/抽屉行高（desktop 语义复用）
    val sidebarWidth: Dp = 220.dp        // Windows 左栏 / expanded 树栏（M4 候选）
    val threadListWidth: Dp = 320.dp     // medium 双栏左列表栏

    // ===== radius =====
    val radiusSm: Dp = 4.dp
    val radiusMd: Dp = 6.dp
    val radiusLg: Dp = 10.dp
    val radiusPill: Dp = 9999.dp

    // ===== mobile（v0.2.0 新增组，docs/10 §1.3）=====
    val threadRowHeight: Dp = 72.dp       // 触控会话行高（桌面 64 保留）
    val drawerRowHeight: Dp = 44.dp       // 抽屉账户/文件夹行高（= listRowHeight 语义）
    val bottomNavHeight: Dp = 80.dp       // 底部导航（= Material3 NavigationBar 默认 80dp，B6 不自定义高度）
    val topBarHeight: Dp = 56.dp          // 手机顶栏 / 阅读线程条
    val actionBarHeight: Dp = 56.dp       // 阅读页底部动作栏
    val settingRowHeight: Dp = 56.dp      // 设置分组列表行高
    val avatarSize: Dp = 40.dp            // 列表头像
    val fabSize: Dp = 56.dp               // 撰写 FAB（= Material3 FAB 默认 56dp）
    val touchTargetMin: Dp = 44.dp        // 全局最小触控目标
    val gutterEdge: Dp = 24.dp            // 列表项与屏幕边缘间距（兼手势起算边距，B3）
    val syncChipHeight: Dp = 20.dp        // 顶栏下方同步状态芯片行

    // ===== breakpoint（v0.2.0 新增组）=====
    val breakpointMedium: Dp = 600.dp
    val breakpointExpanded: Dp = 840.dp

    // ===== reader（v0.2.0 新增组）=====
    val readerBodySize: TextUnit = 16.sp  // 阅读正文基准（与 fontSize.lg 同值、语义独立，C1）
    val readerGutterCompactPercent = 0.10f // reader.gutterCompact 10%（compact 正文水平留白比例）

    // ===== 组件规范值（DESIGN.md §4 列表节，非色值类规范承袭）=====
    val unreadBadgeMinWidth: Dp = 18.dp   // 未读 badge pill min-width（DESIGN.md §4 badge 规范）
}
