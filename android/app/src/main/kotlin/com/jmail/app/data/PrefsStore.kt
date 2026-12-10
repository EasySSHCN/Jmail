package com.jmail.app.data

import android.content.Context
import android.content.res.Configuration
import android.os.LocaleList
import java.util.Locale

/**
 * 轻量偏好存取（W5-W6 交互波；docs/10 §5.1「列表手势」开关默认开）。
 * SharedPreferences 即可（单布尔面），DataStore 迁移随设置中心子页波统一处理。
 * 语言偏好（四语波）：AppLanguage 五档枚举，按 name 序列化入 SharedPreferences；
 * attachBaseContext 包装生效。
 */
object PrefsStore {

    private const val FILE = "jmail_prefs"
    private const val KEY_LIST_GESTURES = "list_gestures_enabled"
    private const val KEY_APP_LANGUAGE = "app_language"

    /**
     * 语言偏好值域（值与 SettingsScreen 单选一致；资源目录 values-zh-rTW ↔ zh-TW）。
     * 序列化契约：以枚举 name 存取（新档位追加 name 不变即零迁移）；
     * tag 供 Locale.forLanguageTag 解析包装 Locale。
     */
    enum class AppLanguage(val tag: String) {
        SYSTEM("system"),
        ZH_CN("zh-CN"),
        ZH_TW("zh-TW"),
        EN("en"),
        KO("ko"),
    }

    /** 列表手势（滑动归档/删除 + 长按多选）开关；默认开（§5.1）。 */
    fun gesturesEnabled(context: Context): Boolean =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .getBoolean(KEY_LIST_GESTURES, true)

    fun setGesturesEnabled(context: Context, value: Boolean) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_LIST_GESTURES, value).apply()
    }

    /** 应用语言偏好；默认跟随系统（AppLanguage.SYSTEM）。 */
    fun appLanguage(context: Context): AppLanguage =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .getString(KEY_APP_LANGUAGE, AppLanguage.SYSTEM.name)
            ?.let { stored -> AppLanguage.entries.firstOrNull { it.name == stored } }
            ?: AppLanguage.SYSTEM

    fun setAppLanguage(context: Context, value: AppLanguage) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .edit().putString(KEY_APP_LANGUAGE, value.name).apply()
    }

    /**
     * 按语言偏好包装 Context（纯 ComponentActivity 方案，零新依赖、无 AppCompat）：
     * SYSTEM 原样返回；否则 configuration.setLocales + createConfigurationContext。
     * MainActivity.attachBaseContext 调用；切换后 Activity.recreate() 即时生效。
     * zh-TW 用 "zh-TW" tag：Locale.forLanguageTag("zh-TW") 产出 Locale(zh, TW)，
     * 按 language+region 命中 values-zh-rTW（getScript 为空，非 Hant 脚本命中）。
     */
    fun wrapLocale(context: Context): Context {
        val lang = appLanguage(context)
        if (lang == AppLanguage.SYSTEM) return context
        val locale = Locale.forLanguageTag(lang.tag)
        val config = Configuration(context.resources.configuration)
        config.setLocales(LocaleList(locale))
        return context.createConfigurationContext(config)
    }
}
