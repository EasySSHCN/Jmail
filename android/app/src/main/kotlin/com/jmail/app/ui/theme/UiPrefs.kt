package com.jmail.app.ui.theme

import android.content.Context
import com.jmail.app.data.PrefsStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * UI 偏好可观察镜像（主题三态 / 字号 / 列表密度）。
 *
 * 为什么需要：`PrefsStore` 是纯 SharedPreferences（不可观察），而外观三档必须**即时生效且持久**
 * （原实现只在命令面板可达 + `rememberSaveable` 不持久 → 重启即丢，属于文档要求外的缺陷）。
 * 这里做一层「内存 StateFlow + PrefsStore 落盘」双写：
 * - 启动时 [refresh] 从磁盘装载；
 * - 设置页改档 → `set*` 同时落盘 + 推流 → `JmailApp` 侧 collect 到即重组（无需 recreate）；
 * - 因此切主题/字号/密度不重建 Activity，也不丢导航栈。
 */
object UiPrefs {

    private val _themeMode = MutableStateFlow(JmailThemeMode.SYSTEM)
    val themeMode: StateFlow<JmailThemeMode> = _themeMode

    private val _fontScale = MutableStateFlow(PrefsStore.FontScale.NORMAL)
    val fontScale: StateFlow<PrefsStore.FontScale> = _fontScale

    private val _listDensity = MutableStateFlow(PrefsStore.ListDensity.COMFORTABLE)
    val listDensity: StateFlow<PrefsStore.ListDensity> = _listDensity

    /** 从磁盘装载（MainActivity.onCreate 调一次；幂等）。 */
    fun refresh(context: Context) {
        _themeMode.value = runCatching { JmailThemeMode.valueOf(PrefsStore.themeModeName(context)) }
            .getOrDefault(JmailThemeMode.SYSTEM)
        _fontScale.value = PrefsStore.fontScale(context)
        _listDensity.value = PrefsStore.listDensity(context)
    }

    fun setThemeMode(context: Context, mode: JmailThemeMode) {
        PrefsStore.setThemeModeName(context, mode.name)
        _themeMode.value = mode
    }

    fun setFontScale(context: Context, scale: PrefsStore.FontScale) {
        PrefsStore.setFontScale(context, scale)
        _fontScale.value = scale
    }

    fun setListDensity(context: Context, density: PrefsStore.ListDensity) {
        PrefsStore.setListDensity(context, density)
        _listDensity.value = density
    }
}
