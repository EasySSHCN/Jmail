package com.jmail.app.data

import uniffi.jmail_api.ComposeInput
import java.lang.reflect.Method

/**
 * UI 侧草稿投影（**不依赖 core 生成类型的稳定模型**，绑定再生前后同形）。
 *
 * 存在理由：`DraftRecord` 是 UniFFI 生成类型，绑定未再生时不可引用；本模型让
 * `MailRepository.listDrafts()` 的返回类型在绑定再生前后保持不变，UI 无需二次改动。
 */
data class DraftItem(
    val id: Long,
    val accountId: Long,
    /** 发件身份（null = 账户默认身份；续写草稿时据此还原身份选择）。 */
    val identityId: Long?,
    val subject: String?,
    val bodyText: String,
    /**
     * R-034：HTML 正文（core `DraftRecord.bodyHtml`；null = 纯文本草稿）。
     * 撰写页据此还原「HTML / 纯文本」模式并回填 HTML 源码。
     */
    val bodyHtml: String? = null,
    val to: List<String>,
    val updatedAt: Long,
)

/**
 * 草稿门面适配层（R-20261211-008 / R-20261211-022 配套）。
 *
 * ## 为什么需要这一层（而不是直接 `core.listDrafts(...)`）
 *
 * core（`jmail-api`）已导出 `list_drafts` / `delete_draft` / `update_draft` 三个门面
 * （core/crates/jmail-api/src/lib.rs，另一 worker 正在导出），但 **Kotlin 绑定
 * （core/bindings/android/uniffi/jmail_api/jmail_api.kt）尚未随 core 重新生成** ——
 * 此刻直接写 `c.listDrafts(...)` 会编译失败。
 *
 * 纪律约束：
 * - AGENTS 红线 2：UI 不得绕过 core 直接读 SQL/文件；草稿只能经 core 门面拿；
 * - 绑定文件是 UniFFI 生成物（05 §3.1「提交仓库，禁手改」）——本 worker 不改它。
 *
 * 因此本层用**运行时能力探测 + 反射调用**做过渡：
 * - 绑定已再生（方法存在）→ 反射直连 core，功能完整；
 * - 绑定未再生（方法缺失）→ [available] = false，调用方走**明确降级**（不静默、不伪造数据、
 *   不在本地另建第二份草稿存储——那会变成第二个数据真源，违反红线）。
 *
 * ## 绑定再生后怎么收尾
 *
 * 删除本文件，把 [MailRepository.listDrafts] / [deleteDraft] / [updateDraft] 的
 * `DraftBridge.*` 调用换成直接门面调用（签名见各方法 KDoc），行为一字不改。
 * 交付报告「遗留」一节已登记该收尾项。
 */
internal object DraftBridge {

    /** 反射查到的门面方法（null = 该绑定点尚未再生）。 */
    private class Handles(
        val listDrafts: Method?,
        val deleteDraft: Method?,
        val updateDraft: Method?,
    )

    @Volatile
    private var handles: Handles? = null

    private fun handlesOf(core: Any): Handles {
        handles?.let { return it }
        // 只按名字精确匹配 + 形参个数校验：绑定里的 suspend 方法在 JVM 上多一个
        // Continuation 尾参（listDrafts(long, Continuation) / updateDraft(long, ComposeInput, Continuation)）
        val declared = core.javaClass.methods
        val list = declared.firstOrNull { it.name == "listDrafts" && it.parameterCount == 2 }
        val del = declared.firstOrNull { it.name == "deleteDraft" && it.parameterCount == 2 }
        val upd = declared.firstOrNull { it.name == "updateDraft" && it.parameterCount == 3 }
        val built = Handles(
            listDrafts = list?.also { it.isAccessible = true },
            deleteDraft = del?.also { it.isAccessible = true },
            updateDraft = upd?.also { it.isAccessible = true },
        )
        handles = built
        return built
    }

    /** 绑定是否已就绪（UI 据此决定是否显示「草稿去重待绑定再生」的说明）。 */
    fun available(core: Any): Boolean = handlesOf(core).listDrafts != null

    /** `updateDraft` 是否可用（草稿去重的关键能力；缺它时只跳过不 INSERT）。 */
    fun updateAvailable(core: Any): Boolean = handlesOf(core).updateDraft != null

    /** `suspend fun listDrafts(accountId: Long): List<DraftRecord>`。 */
    suspend fun listDrafts(core: Any, accountId: Long): List<Any>? {
        val method = handlesOf(core).listDrafts ?: return null
        return invokeSuspend(core, method, arrayOf(accountId)) as? List<Any>
    }

    /**
     * 生成类型 → [DraftItem]：按 getter 名（`getId`/`getBodyText`…）读取，
     * 缺字段时给安全默认值（不抛异常——一条投影失败不该让整页草稿箱空白）。
     */
    fun toDraftItem(record: Any): DraftItem {
        fun getter(name: String): Any? {
            val method = record.javaClass.methods.firstOrNull { it.name == name && it.parameterCount == 0 }
                ?: return null
            return runCatching { method.invoke(record) }.getOrNull()
        }
        @Suppress("UNCHECKED_CAST")
        val recipients = (getter("getTo") as? List<Any?>)
            ?.mapNotNull { it?.toString() }
            .orEmpty()
        return DraftItem(
            id = (getter("getId") as? Long) ?: -1L,
            accountId = (getter("getAccountId") as? Long) ?: -1L,
            identityId = getter("getIdentityId") as? Long,
            subject = getter("getSubject") as? String,
            bodyText = (getter("getBodyText") as? String).orEmpty(),
            // R-034：绑定再生前没有 getBodyHtml → getter 返回 null → 按纯文本草稿处理
            bodyHtml = getter("getBodyHtml") as? String,
            to = recipients,
            updatedAt = (getter("getUpdatedAt") as? Long) ?: 0L,
        )
    }

    /** `suspend fun deleteDraft(draftId: Long)`（幂等：草稿不存在时 core 返回 Ok）。 */
    suspend fun deleteDraft(core: Any, draftId: Long): Boolean {
        val method = handlesOf(core).deleteDraft ?: return false
        invokeSuspend(core, method, arrayOf(draftId))
        return true
    }

    /** `suspend fun updateDraft(draftId: Long, compose: ComposeInput): Long`。 */
    suspend fun updateDraft(core: Any, draftId: Long, compose: ComposeInput): Long? {
        val method = handlesOf(core).updateDraft ?: return null
        return invokeSuspend(core, method, arrayOf(draftId, compose)) as? Long
    }

    /**
     * 反射调用 **suspend** 门面：把本协程的续体当作 JVM 方法尾参传入——
     * uniffi 生成的挂起函数要么直接返回结果，要么返回 `COROUTINE_SUSPENDED` 并在
     * 完成后 resume 该续体；`suspendCoroutine` 两种情形都成立，无需感知 uniffi 内部。
     */
    private suspend fun invokeSuspend(
        target: Any,
        method: Method,
        args: Array<Any?>,
    ): Any? = kotlin.coroutines.suspendCoroutine { cont ->
        try {
            method.invoke(target, *args, cont)
        } catch (t: Throwable) {
            // 反射层不吞异常语义：原样带回给调用方的 runCatching（core 的业务错误是
            // JmailException，经 InvocationTargetException 包了一层）
            val cause = (t as? java.lang.reflect.InvocationTargetException)?.targetException ?: t
            cont.resumeWith(Result.failure(cause))
        }
    }
}
