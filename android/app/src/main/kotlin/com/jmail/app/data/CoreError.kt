package com.jmail.app.data

import androidx.annotation.StringRes
import com.jmail.app.R
import uniffi.jmail_api.JmailException

/**
 * core 门面错误 → UI 可展示错误的分型映射（05 §3.2：JmailException 六分型直出）。
 *
 * UI 层只消费 [CoreError]（标题资源 + 原文 detail），不触碰协议/SQL 语义（AGENTS.md 红线 2）。
 * 文案三语走 string 资源（values / values-zh-rTW / values-en）。
 */
data class CoreError(
    @StringRes val titleRes: Int,
    /** 门面原文摘要（协议错误串等），UI 错误卡 / toast 第二行灰字展示。 */
    val detail: String,
) {
    companion object {
        /** JmailException 六分型 → 三语标题映射。 */
        fun from(e: JmailException): CoreError {
            val (res, detail) = when (e) {
                is JmailException.Store -> R.string.err_store to e.v1
                is JmailException.Crypto -> R.string.err_crypto to e.v1
                is JmailException.Protocol -> R.string.err_protocol to e.v1
                is JmailException.Config -> R.string.err_config to e.v1
                is JmailException.NotFound -> R.string.err_not_found to e.v1
                is JmailException.Locked -> R.string.err_locked to e.v1
            }
            return CoreError(res, detail)
        }

        /** 非 JmailException（初始化失败/IO 等）兜底：初始化失败专用标题 + 原文。 */
        fun init(t: Throwable): CoreError =
            CoreError(R.string.err_core_init, t.message ?: t.javaClass.simpleName)
    }
}

/** Throwable 快捷转换（suspend 链路统一 catch 处）。 */
fun Throwable.toCoreError(): CoreError =
    (this as? JmailException)?.let(CoreError::from) ?: CoreError(R.string.err_generic, message ?: javaClass.simpleName)
