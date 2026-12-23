package com.jmail.app.security

/**
 * R-20261215-008（用例4，项目负责人 主旨口径）：无生物凭据时用户无路可走。
 *
 * 应用锁闸门/设置入口在设备没有指纹与锁屏凭据时，只给「不可用」死提示 —— 用户没有任何
 * 可行动出口。修复方向：**给可行动引导**（跳系统「设置 → 安全/生物识别」录入凭据），
 * 而非单纯禁用。
 *
 * 本对象是纯逻辑层（可 JVM 单测）：只做「该不该给引导」与「跳哪个系统页」的判定；
 * Intent 构造与跳转在 UI 层（`SettingsScreen` / `JmailApp.LockGate`）完成。
 *
 * 两个 action 字面量与 `android.provider.Settings` 的系统常量逐字一致
 * （`ACTION_SECURITY_SETTINGS = "android.settings.SECURITY_SETTINGS"`、
 * `ACTION_SETTINGS = "android.settings.SETTINGS"`）；用字面量而非引用框架常量，
 * 使纯 JVM 单测可以在不加载 android stub 的前提下断言真实值。
 */
object AppLockGuide {

    /** UI 应采取的动作。 */
    enum class Action {
        /** 凭据可用：走正常解锁/开启流程。 */
        NONE,

        /** 无凭据：引导用户去系统安全设置录入。 */
        OPEN_SYSTEM_SETTINGS,
    }

    /** 系统安全设置页（含锁屏密码/生物识别入口）。 */
    const val ACTION_SECURITY_SETTINGS = "android.settings.SECURITY_SETTINGS"

    /** 机型不认 SECURITY_SETTINGS 时的兜底系统设置主页。 */
    const val ACTION_SETTINGS = "android.settings.SETTINGS"

    /** 判定：无凭据 → 给「去系统设置」引导；有凭据 → 正常流程。 */
    fun resolve(hasCredential: Boolean): Action =
        if (hasCredential) Action.NONE else Action.OPEN_SYSTEM_SETTINGS
}
