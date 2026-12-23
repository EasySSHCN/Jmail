package com.jmail.app.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalJmailDarkTheme

/**
 * 品牌区（LOGO 图标 + 「Jmail」字符 · AGENTS.md 红线 8 / DESIGN.md §4 品牌区，永久强制）。
 *
 * 红线自检（逐条）：
 * 1. 「Jmail」拆双 Text（等效 web 端 bw-j/bw-mail 拆分纪律，禁整串拼接）；
 * 2. 浅色：LOGO 图标 + 「J」#ef5350 红 + 「mail」正文色（onBackground）；
 * 3. 暗色：LOGO 图标 + 「J」#ffffff 白 + 「mail」#ef5350 红；
 * 4. 明暗判定经 LocalJmailDarkTheme（由 JmailTheme 下发，与 colorScheme 同源）。
 * LOGO 用 logo_plate 双态切图（drawable/drawable-night 限定符，资产=Windows TopBar logo-plate-light/dark 同源 LOGO1/LOGO2 64px 板式，项目负责人 2026-12-10 对齐指令）。
 */
@Composable
fun JmailBrandRow(modifier: Modifier = Modifier) {
    val dark = LocalJmailDarkTheme.current
    val jColor = if (dark) JmailTokens.BrandWhite else JmailTokens.BrandRed
    val mailColor = if (dark) JmailTokens.BrandRed else MaterialTheme.colorScheme.onBackground
    val brandTextStyle = TextStyle(
        fontSize = JmailTokens.fontSizeLg,
        fontWeight = FontWeight.SemiBold, // 600：品牌名字重纪律（DESIGN.md §3）
    )
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(JmailTokens.topBarHeight) // 抽屉品牌区高 mobile.topBarHeight（docs/10 §2.2）
            .padding(horizontal = JmailTokens.spacingLg),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            painter = painterResource(R.drawable.logo_plate),
            contentDescription = "Jmail",
            modifier = Modifier.size(JmailTokens.avatarSize), // 40dp 图标位（token 复用）
        )
        Spacer(Modifier.width(JmailTokens.spacingSm))
        // 双 Text 红线：「J」与「mail」禁止整串拼接
        Text(text = "J", color = jColor, style = brandTextStyle)
        Text(text = "mail", color = mailColor, style = brandTextStyle)
    }
}
