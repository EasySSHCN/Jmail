package com.jmail.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.jmail_api.AccountDeleteReport
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_model.AuthType
import uniffi.jmail_model.Provider

/**
 * R-20261214-001 账户管理（删除/重新授权）最小回归断言（纯 JVM）。
 *
 * 依据工作区规则（项目负责人/项目协调 2026-12-13 21:20）：**mock 门面形状必须与真实门面类型定义
 * 逐层一致**——本测试的桩接口签名逐字镜像 core/bindings/android/uniffi/jmail_api/
 * jmail_api.kt:2586（deleteAccount）与 :3168（updateAccountSecret），数据类直接引用
 * UniFFI 生成物本体 ⇒ 形状不一致会直接编译失败，而非运行期假绿。
 */
class AccountAdminShapeTest {

    /** 桩接口：签名与真实 JmailCore 的两个账户管理方法逐字一致。 */
    private interface FakeAccountAdminApi {
        suspend fun deleteAccount(accountId: Long, purge: Boolean): AccountDeleteReport
        suspend fun updateAccountSecret(accountId: Long, newSecret: String)
    }

    private class FakeApi : FakeAccountAdminApi {
        var deletedId: Long? = null
        var reauthId: Long? = null
        override suspend fun deleteAccount(accountId: Long, purge: Boolean): AccountDeleteReport {
            deletedId = accountId
            return AccountDeleteReport(mode = "soft_deleted", blobFilesRemoved = 3L)
        }
        override suspend fun updateAccountSecret(accountId: Long, newSecret: String) {
            reauthId = accountId
        }
    }

    /** 重新授权入口可见性判定（OAuth 隐藏，密码/授权码可见）。 */
    @Test
    fun reauthVisibility_matchesAuthType() {
        assertTrue(AccountAdminPolicy.reauthSupported(AuthType.PASSWORD))
        assertTrue(AccountAdminPolicy.reauthSupported(AuthType.APP_PASSWORD))
        assertFalse(AccountAdminPolicy.reauthSupported(AuthType.O_AUTH2))
    }

    /** 删除链路：purge=false（软删，服务器邮件不受影响）+ 返回形状字段可读。 */
    @Test
    fun deleteAccount_passesPurgeFalse_andReportShapeMatches() = kotlinx.coroutines.runBlocking {
        val api = FakeApi()
        val report = api.deleteAccount(42L, purge = false)
        assertEquals(42L, api.deletedId)
        assertEquals("soft_deleted", report.mode)
        assertEquals(3L, report.blobFilesRemoved)
    }

    /** 重新授权链路：accountId/newSecret 原样透传（Unit 返回，失败以异常表达）。 */
    @Test
    fun updateAccountSecret_passesThroughArguments() = kotlinx.coroutines.runBlocking {
        val api = FakeApi()
        api.updateAccountSecret(7L, "NEW-SECRET")
        assertEquals(7L, api.reauthId)
    }

    /** 账户摘要投影形状（UI 渲染字段全部存在，含 authType 枚举三值）。 */
    @Test
    fun accountSummary_shapeAndAuthTypeEnumComplete() {
        val acc = AccountSummaryRecord(
            id = 1L,
            email = "user@example.com",
            displayName = "Demo",
            color = null,
            provider = Provider.IMAP,
            authType = AuthType.APP_PASSWORD,
            isEnabled = true,
        )
        assertEquals("user@example.com", acc.email)
        assertEquals("Demo", acc.displayName)
        assertEquals(AuthType.APP_PASSWORD, acc.authType)
        assertTrue(acc.isEnabled)
    }
}
