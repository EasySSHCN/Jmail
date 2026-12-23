package com.jmail.app.data

import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.jmail_api.RevokeApplyResult

/**
 * 撤销清单同步（S11 §11.5④）壳侧降级语义的纯 JVM 单测。
 *
 * 桩纪律（AGENTS「验证替身返回形状必须与真实门面逐层一致」）：
 * - fetch/apply 桩的类型即 `MailRepository.syncRevokeManifest` 的真实注入点签名；
 * - 成功分支返回**真实 uniffi 类型** `uniffi.jmail_api.RevokeApplyResult`
 *   （jmail_api.kt:8689：accepted: Boolean / generation: Long / entries: Long / reasonCode: String），
 *   不另造平铺替身。
 */
class RevokeSyncTest {

    private val repo = MailRepository(appContext = null)

    /** ① 网络失败（fetch 抛异常）→ 返回 null 保留旧表，且 apply 不被调用。 */
    @Test
    fun fetchFailureKeepsOldTableAndSkipsApply() = runBlocking {
        var applied = 0
        val r = repo.syncRevokeManifest(
            fetch = { throw java.io.IOException("404 / offline") },
            apply = {
                applied++
                RevokeApplyResult(
                    accepted = true,
                    generation = 1L,
                    entries = 2L,
                    reasonCode = "merged",
                )
            },
        )
        assertNull("拉取失败必须返回 null（保留旧表）", r)
        assertEquals("失败路径不得触碰 core 合并入口", 0, applied)
    }

    /** ② 超 5s 超时 → 与网络失败同语义：null 保留旧表（withTimeout 降级）。 */
    @Test
    fun fetchTimeoutKeepsOldTable() = runBlocking {
        val r = repo.syncRevokeManifest(
            fetch = {
                delay(50_000L) // 远超 5s 闸；withTimeout 应在 5s 处取消
                "should-not-arrive"
            },
            apply = { RevokeApplyResult(true, 1L, 2L, "merged") },
        )
        assertNull("超时必须降级为 null（保留旧表）", r)
    }

    /** ③ 拉取+应用成功 → 返回真实 RevokeApplyResult 且字段逐层透传。 */
    @Test
    fun successAppliesAndReturnsCoreResult() = runBlocking {
        var fetched = ""
        val expected = RevokeApplyResult(
            accepted = true,
            generation = 1L,
            entries = 2L,
            reasonCode = "merged",
        )
        val r = repo.syncRevokeManifest(
            fetch = {
                fetched = "{\"generation\":1}"
                fetched
            },
            apply = { body ->
                assertEquals("原文必须逐字节交给 core", "{\"generation\":1}", body)
                expected
            },
        )
        assertTrue("成功路径必须拿到 core 结果", r != null)
        assertEquals(expected.accepted, r!!.accepted)
        assertEquals(expected.generation, r.generation)
        assertEquals(expected.entries, r.entries)
        assertEquals(expected.reasonCode, r.reasonCode)
    }
}
