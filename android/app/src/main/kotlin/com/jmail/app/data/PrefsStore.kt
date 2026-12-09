package com.jmail.app.data

import android.content.Context

/**
 * 轻量偏好存取（W5-W6 交互波；docs/10 §5.1「列表手势」开关默认开）。
 * SharedPreferences 即可（单布尔面），DataStore 迁移随设置中心子页波统一处理。
 */
object PrefsStore {

    private const val FILE = "jmail_prefs"
    private const val KEY_LIST_GESTURES = "list_gestures_enabled"

    /** 列表手势（滑动归档/删除 + 长按多选）开关；默认开（§5.1）。 */
    fun gesturesEnabled(context: Context): Boolean =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .getBoolean(KEY_LIST_GESTURES, true)

    fun setGesturesEnabled(context: Context, value: Boolean) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_LIST_GESTURES, value).apply()
    }
}
