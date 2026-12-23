package com.jmail.app.ui.read

import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ReportProblem
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.ui.theme.JmailTokens
import com.jmail.app.ui.theme.LocalJmailDarkTheme

/**
 * 反钓鱼风险位镜像（core `jmail-mail::risk` 位定义，07 §12；绑定未导出常量面，
 * 与 Windows 壳同构镜像——改核心位定义时必须同步本表）。
 */
object RiskBits {
    const val SPOOFED_DISPLAY = 1L shl 0       // 显示名/域名仿冒
    const val REPLYTO_MISMATCH = 1L shl 1      // Reply-To 与 From 域不一致
    const val AUTH_RESULTS_FAIL = 1L shl 2     // SPF/DKIM/DMARC 失败
    const val LINK_TEXT_MISMATCH = 1L shl 3    // 链接文本与 URL 不一致
    const val DANGEROUS_ATTACHMENT = 1L shl 4  // 危险附件扩展名

    /** 高危位：任一命中即升级为红色横幅（可组合命中，位与位独立）。 */
    const val HIGH_RISK_MASK = SPOOFED_DISPLAY or AUTH_RESULTS_FAIL or DANGEROUS_ATTACHMENT
}

/** 三态严重级：0 = 不显示；低危 = 黄色「可疑邮件」；高危 = 红色「高风险邮件」。 */
enum class RiskLevel { NONE, LOW, HIGH }

fun riskLevelOf(flags: Long): RiskLevel = when {
    flags == 0L -> RiskLevel.NONE
    (flags and RiskBits.HIGH_RISK_MASK) != 0L -> RiskLevel.HIGH
    else -> RiskLevel.LOW
}

/**
 * 阅读页顶部反钓鱼横幅（docs/10 §5.3 邮件卡头部；07 §12 风险信号）。
 *
 * - flags == 0 → 不渲染（零占位，避免正常邮件被噪声干扰）；
 * - 非 0 → 黄色「可疑邮件」/ 高危组合红色「高风险邮件」，点击展开逐项明细（列具体触发项）；
 * - 明细项文案来自四语资源，逐位列举（未知位兜底显示十六进制掩码，便于回传定位）。
 */
@Composable
fun RiskBanner(
    flags: Long,
    modifier: Modifier = Modifier,
) {
    val level = riskLevelOf(flags)
    if (level == RiskLevel.NONE) return
    var expanded by remember(flags) { mutableStateOf(false) }
    val dark = LocalJmailDarkTheme.current
    val accent = when (level) {
        RiskLevel.HIGH -> MaterialTheme.colorScheme.error
        RiskLevel.LOW -> if (dark) JmailTokens.DarkWarning else JmailTokens.LightWarning
        RiskLevel.NONE -> MaterialTheme.colorScheme.onSurfaceVariant
    }
    val title = when (level) {
        RiskLevel.HIGH -> stringResource(R.string.risk_banner_title_high)
        else -> stringResource(R.string.risk_banner_title)
    }
    val items = riskItems(flags)

    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(accent.copy(alpha = 0.12f), RoundedCornerShape(JmailTokens.radiusMd))
            .clickable { expanded = !expanded }
            .padding(JmailTokens.spacingMd),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(
                imageVector = if (level == RiskLevel.HIGH) Icons.Filled.ReportProblem else Icons.Filled.Warning,
                contentDescription = null,
                tint = accent,
                modifier = Modifier.size(JmailTokens.avatarSize / 2),
            )
            Spacer(Modifier.width(JmailTokens.spacingSm))
            Text(
                text = title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                color = accent,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = stringResource(
                    if (expanded) R.string.risk_banner_collapse else R.string.risk_banner_expand,
                ),
                style = MaterialTheme.typography.labelMedium,
                color = accent,
            )
        }
        if (expanded) {
            Spacer(Modifier.height(JmailTokens.spacingSm))
            Column(verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingXs)) {
                items.forEach { label ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "·",
                            style = MaterialTheme.typography.bodySmall,
                            color = accent,
                        )
                        Spacer(Modifier.width(JmailTokens.spacingXs))
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        }
    }
}

/** flags → 明细文案（无匹配位时兜底显示原始掩码，防止「有横幅但说不清原因」）。 */
@Composable
private fun riskItems(flags: Long): List<String> {
    val items = ArrayList<String>()
    if (flags and RiskBits.SPOOFED_DISPLAY != 0L) items += stringResource(R.string.risk_flag_spoofed)
    if (flags and RiskBits.REPLYTO_MISMATCH != 0L) items += stringResource(R.string.risk_flag_replyto)
    if (flags and RiskBits.AUTH_RESULTS_FAIL != 0L) items += stringResource(R.string.risk_flag_auth)
    if (flags and RiskBits.LINK_TEXT_MISMATCH != 0L) items += stringResource(R.string.risk_flag_link)
    if (flags and RiskBits.DANGEROUS_ATTACHMENT != 0L) items += stringResource(R.string.risk_flag_attachment)
    if (items.isEmpty()) items += stringResource(R.string.risk_flag_unknown, flags.toString(16))
    return items
}
