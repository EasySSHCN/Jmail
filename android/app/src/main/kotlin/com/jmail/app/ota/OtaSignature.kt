package com.jmail.app.ota

import com.jmail.app.data.DiagLog
import uniffi.jmail_api.JmailCore

/**
 * 移动 OTA 清单 raw Ed25519 验签桥（core FFI，m1 已合入并重生成绑定）。
 *
 * 生成绑定（`core/bindings/android/uniffi/jmail_api/jmail_api.kt`）：
 *   `JmailCore.verifyOtaSignature(data: ByteArray, sig: ByteArray, pubkey: ByteArray): Boolean`
 *   `JmailCore.otaMobilePublicKey(): ByteArray`
 * 对应 Rust `jmail_api::verify_ota_signature(data, sig, pubkey) -> bool`（对 manifest 精确响应字节验签）。
 * 公钥使用 App 内置生产常量 [OtaLogic.OTA_PUBKEY_HEX]（32 字节 raw，与 `otaMobilePublicKey()` 同值），
 * 不从网络/清单/URL 取公钥。
 *
 * 安全语义：长度不为 64/32、弱公钥、验签失败一律抛 [OtaError.SIGNATURE]（fail-closed）；
 * native so 未含新符号（UnsatisfiedLinkError 等）抛 [OtaError.SIGNATURE_UNAVAILABLE]。
 */
object OtaSignature {

    fun verify(core: JmailCore, data: ByteArray, sig: ByteArray, pubkey: ByteArray): Boolean {
        if (sig.size != 64) {
            throw OtaException(OtaError.SIGNATURE, "sig length=${sig.size} (expect 64 raw Ed25519)")
        }
        if (pubkey.size != 32) {
            throw OtaException(OtaError.SIGNATURE, "pubkey length=${pubkey.size} (expect 32 raw Ed25519)")
        }
        val ok = try {
            core.verifyOtaSignature(data, sig, pubkey)
        } catch (t: Throwable) {
            DiagLog.add("OTA", "验签 FFI 不可用 ${t.javaClass.simpleName}: ${t.message}")
            throw OtaException(OtaError.SIGNATURE_UNAVAILABLE, t.message ?: t.javaClass.simpleName, t)
        }
        if (!ok) {
            DiagLog.add("OTA", "清单验签失败（ed25519 verify=false）")
            throw OtaException(OtaError.SIGNATURE, "ed25519 verify returned false")
        }
        return true
    }
}
