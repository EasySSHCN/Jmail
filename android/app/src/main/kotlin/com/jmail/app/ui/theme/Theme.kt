package com.jmail.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable

// TODO(M2)：design/tokens.json 生成的 Compose Theme（三端一致，01 §3.5 / 05 §2 design 模块）。
// 当前为 Material3 默认配色占位；tokens.json 就位后由 design 模块生成替换。

private val LightColors = lightColorScheme()
private val DarkColors = darkColorScheme()

@Composable
fun JmailTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit
) {
    MaterialTheme(
        colorScheme = if (darkTheme) DarkColors else LightColors,
        content = content
    )
}
