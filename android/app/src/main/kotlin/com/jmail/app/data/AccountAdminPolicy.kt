package com.jmail.app.data

import uniffi.jmail_model.AuthType

/**
 * 账户管理能力判定（R-20261214-001）。
 *
 * - 删除账户：所有账户类型可用（core delete_account，全类型支持）；
 * - 重新授权：仅 PASSWORD / APP_PASSWORD——O_AUTH2 需浏览器授权流程，Android 端
 *   core 未接入（wizard_preset_oauth2_hint 同口径），按需求「无该能力的账户类型
 *   只显示适用项」隐藏入口。
 *
 * 抽成纯对象是为了给单测最小可跑断言（无 Context/无协程依赖）。
 */
object AccountAdminPolicy {
    fun reauthSupported(authType: AuthType): Boolean = authType != AuthType.O_AUTH2
}
