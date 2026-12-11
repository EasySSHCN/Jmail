package com.jmail.app.data

import android.content.Context

/**
 * 隐私同意的**进程内缓存**（配合纯逻辑裁决 [PrivacyGate]）。
 *
 * 为什么需要它：`MailRepository` 是 data 层单例、不持有 Context（05 §2 分层纪律），但
 * 它的联网门面（同步/发信/取图/连通性测试）必须在「同意前零联网」下直接短路。
 * 于是把 `PrefsStore.privacyAccepted(context)`（要 Context）在 Activity 起点与「点同意」
 * 时刷新到本对象，data 层只读这个布尔值。
 *
 * 收敛纪律：**唯一写入口是 [refresh] / [accept]**（MainActivity.onCreate 与隐私弹窗确认各调一次）；
 * 其它地方禁止直接 set，避免出现「缓存说同意、Preferences 说没同意」的撕裂态。
 */
object PrivacyState {

    @Volatile
    private var cached = false

    /** 从偏好刷新（Activity 起点调用）。 */
    fun refresh(context: Context) {
        cached = PrefsStore.privacyAccepted(context)
    }

    /**
     * 用户点了「同意」：落盘 + 立即更新缓存。
     *
     * 不返回裁决结果 —— 调用方需要裁决时自己用**真值**（通知权限此刻可能还没申请，
     * 由调用方调 [PrivacyGate.evaluate] 复算），避免本方法返回一份"猜的通知权限"。
     */
    fun accept(context: Context) {
        PrefsStore.setPrivacyAccepted(context, true)
        cached = true
    }

    /** 当前是否已同意（data 层唯一只读入口）。 */
    fun accepted(): Boolean = cached
}
