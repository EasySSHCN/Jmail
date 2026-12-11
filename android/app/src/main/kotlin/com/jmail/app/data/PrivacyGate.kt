package com.jmail.app.data

/**
 * 隐私同意硬门禁（R-20261211-022「同意前零联网」）。
 *
 * ## 缺陷（审计确认）
 * 首帧 `JmailApp` 无条件 `SyncScheduler.schedule` 注册了周期同步 Worker；IdleService 只靠
 * 「通知权限」间接挡（而通知权限与隐私同意是两件事，Android 12 以下更是恒真）；
 * 隐私弹窗选「稍后」仍能进向导添加账户并联网。即：**没同意也能联网**，与 05 §5.3 /
 * 02 §7.2 承诺的「同意前完全不联网」相违。
 *
 * ## 设计
 * 把「能不能联网」收敛成一处**纯函数裁决**，所有联网入口（周期 Worker / 前台 IDLE 服务 /
 * 账户向导 / 任何 core 网络门面）都来问它，而不是各自 `if` 一堆条件漂移。
 * 纯逻辑（无 Android/无 Context/无协程）→ 直接 JVM 单测（`PrivacyGateTest`）。
 */
object PrivacyGate {

    /** 隐私同意在哪些能力上生效（每条都是独立证据，便于单测逐条断言与代码逐条接线）。 */
    data class Decision(
        /** 可否注册/保留周期同步 Worker（第 1 级收信）。 */
        val allowSyncWorker: Boolean,
        /** 可否启动实时收信前台服务（第 2 级，IMAP IDLE —— 本就联网）。 */
        val allowIdleService: Boolean,
        /** 可否进入账户向导（添加账户 = 提交服务器地址与凭据 = 联网）。 */
        val allowWizard: Boolean,
        /** 可否发起任何 core 网络调用（同步/发信/取图/连通性测试）。 */
        val allowNetwork: Boolean,
        /** 是否需要给用户「请先同意隐私条款」的可见提示（= 未同意）。 */
        val needConsentPrompt: Boolean,
    ) {
        companion object {
            /** 已同意：全部放行（仍受各自业务开关约束，见调用点）。 */
            val CONSENTED = Decision(
                allowSyncWorker = true,
                allowIdleService = true,
                allowWizard = true,
                allowNetwork = true,
                needConsentPrompt = false,
            )

            /** 未同意：全关 + 需要提示。 */
            val BLOCKED = Decision(
                allowSyncWorker = false,
                allowIdleService = false,
                allowWizard = false,
                allowNetwork = false,
                needConsentPrompt = true,
            )
        }
    }

    /**
     * 裁决入口（**唯一**）。`notificationsGranted` / `realtimeEnabled` 只影响「已同意之后」要不要
     * 启前台服务，不参与「是否允许联网」的判定 —— 这正是修掉「靠通知权限间接挡」的关键：
     * 未同意时，无论通知权限/实时开关如何，一律不联网。
     */
    fun evaluate(
        privacyAccepted: Boolean,
        notificationsGranted: Boolean,
        realtimeEnabled: Boolean,
    ): Decision {
        if (!privacyAccepted) return Decision.BLOCKED
        return Decision(
            allowSyncWorker = true,
            // 前台服务需要通知权限（05 §5.2 常驻通知是它合法的前提），且用户开关打开
            allowIdleService = notificationsGranted && realtimeEnabled,
            allowWizard = true,
            allowNetwork = true,
            needConsentPrompt = false,
        )
    }
}
