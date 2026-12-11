package com.jmail.app.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android Keystore 桥（D-15 / 05 §3.2 `AndroidKeyStoreBridge` 的 Android 侧落地）。
 *
 * 职责：把「主密码」这类小体积高价值明文用 **不可导出** 的 AES-256-GCM 密钥（KEK）封装后落盘，
 * 落盘格式 = `IV(12B) || ciphertext||tag`。KEK 只存在于 AndroidKeyStore（硬件后备时不可离线提取），
 * 应用私有目录被盗（root/备份/取证镜像）也拿不到明文——修掉 W3-W4 遗留的 `master.pass` 明文缺陷。
 *
 * 约束（05 §6 明示 + 本波指令）：
 * - `setUserAuthenticationRequired(false)`：主密码解密不能绑生物识别，否则后台收信（WorkManager/
 *   前台服务）在锁屏态无法解密库密钥；生物识别仅用于「应用锁」UI 闸门（security/AppLock.kt）。
 * - 本类只做加解密，不决定降级策略（降级 = [MasterSecretStore] 职责，release 禁明文）。
 * - 失败一律 `Log.w` + 返回 null，由调用方给出用户可见反馈（禁止静默吞异常）。
 */
object KeystoreBridge {

    private const val TAG = "JmailKeystore"
    private const val PROVIDER = "AndroidKeyStore"
    private const val ALIAS = "jmail_master_kek_v1"
    private const val TRANSFORM = "AES/GCM/NoPadding"
    private const val IV_LEN = 12
    private const val GCM_TAG_BITS = 128

    /** Keystore 是否可用（首次调用会生成 KEK）。不可用时返回 false 并已打日志。 */
    fun available(): Boolean = secretKey() != null

    /** 取/建 KEK：不可导出 AES-256-GCM。任何异常返回 null（已日志）。 */
    private fun secretKey(): SecretKey? = try {
        val keyStore = KeyStore.getInstance(PROVIDER).apply { load(null) }
        val existing = (keyStore.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.secretKey
        existing ?: generateKey()
    } catch (t: Throwable) {
        // 部分定制 ROM 的 TEE 初始化失败会抛 RuntimeException，降级路径由调用方决定
        Log.w(TAG, "AndroidKeyStore 不可用: ${t.javaClass.simpleName}: ${t.message}")
        null
    }

    private fun generateKey(): SecretKey? = try {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            // 后台收信必须在锁屏态可解密：主密码 KEK 不绑生物识别（应用锁另走 AppLock）
            .setUserAuthenticationRequired(false)
            .build()
        generator.init(spec)
        val key = generator.generateKey()
        Log.i(TAG, "KEK 已生成: $ALIAS")
        key
    } catch (t: Throwable) {
        Log.w(TAG, "KEK 生成失败: ${t.javaClass.simpleName}: ${t.message}")
        null
    }

    /** 加密（返回 `IV || ciphertext`）；失败返回 null。 */
    fun seal(plain: ByteArray): ByteArray? {
        val key = secretKey() ?: return null
        return try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.ENCRYPT_MODE, key)
            val iv = cipher.iv
            val body = cipher.doFinal(plain)
            iv + body
        } catch (t: Throwable) {
            Log.w(TAG, "seal 失败: ${t.javaClass.simpleName}: ${t.message}")
            null
        }
    }

    /** 解密（入参 `IV || ciphertext`）；失败返回 null（KEK 失效/数据损坏/跨设备恢复）。 */
    fun open(blob: ByteArray): ByteArray? {
        if (blob.size <= IV_LEN) {
            Log.w(TAG, "open 失败: 密文长度非法 ${blob.size}")
            return null
        }
        val key = secretKey() ?: return null
        return try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(
                Cipher.DECRYPT_MODE,
                key,
                GCMParameterSpec(GCM_TAG_BITS, blob, 0, IV_LEN),
            )
            cipher.doFinal(blob, IV_LEN, blob.size - IV_LEN)
        } catch (t: Throwable) {
            Log.w(TAG, "open 失败: ${t.javaClass.simpleName}: ${t.message}")
            null
        }
    }
}
