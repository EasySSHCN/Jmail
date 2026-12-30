package com.jmail.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

/**
 * compact 选中态变体（DESIGN.md v1.1 §4 列表节「compact 选中态变体」/ docs/10 §1.2-2）：
 * 选中时整行 surfaceAlt 底 + primary 文字（触控反馈需要更大视觉面积）。
 *
 * 本 Modifier 只负责底色；文字色由调用方按选中态取
 * MaterialTheme.colorScheme.primary（选中）/ onSurface 或 onSurfaceVariant（未选）。
 *
 * medium/expanded 的「左侧 3px primary 内嵌条」原语义留给 开发阶段 medium 波与 开发阶段 expanded 波；
 * 本波（开发阶段 开发阶段 compact/medium 骨架）按 DESIGN.md v1.1 只实现 compact 整行变体。
 */
@Composable
fun Modifier.jmailSelectedRow(selected: Boolean): Modifier {
    val bg = if (selected) MaterialTheme.colorScheme.surfaceVariant else Color.Transparent
    return this.background(bg)
}
