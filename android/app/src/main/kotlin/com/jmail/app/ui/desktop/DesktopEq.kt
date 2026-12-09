package com.jmail.app.ui.desktop

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalConfiguration

/**
 * desktop-eq 检测（docs/10 §1.1/§10，C4 口径；M4 候选顺延线 R-20261209-001/002）：
 * expanded 宽度基础上检测物理键盘/2in1 接入：
 *   Configuration.hardKeyboardHidden != HARDKEYBOARDHIDDEN_YES
 *   || Configuration.keyboard != KEYBOARD_NOKEYS
 * CompositionLocal 下发：JmailApp 根部装配键盘快捷键 + Ctrl+K 命令面板。
 * 读取 LocalConfiguration 使配置变化（键盘插拔/悬浮窗形态）自动触发重组。
 */
val LocalDesktopEq = staticCompositionLocalOf { false }

@Composable
fun rememberDesktopEq(): Boolean {
    val config = LocalConfiguration.current
    return config.hardKeyboardHidden != Configuration.HARDKEYBOARDHIDDEN_YES ||
        config.keyboard != Configuration.KEYBOARD_NOKEYS
}
