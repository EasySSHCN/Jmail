package com.jmail.app.security

import android.content.Context
import android.os.SystemClock
import android.util.Log
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * 应用锁（05 §6：`BiometricPrompt` 解锁 / Pro 可选；`FLAG_SECURE` 锁屏遮蔽另在 MainActivity）。
 *
 * - 闸门时机：冷启动 + 回前台（后台停留超过 [GRACE_MS] 才重新上锁，避免权限弹窗/系统设置往返
 *   被反复拦）。用户关闭开关即永不上锁。
 * - 认证器：`BIOMETRIC_WEAK or DEVICE_CREDENTIAL`（无指纹设备的机型退化为锁屏 PIN/图案，
 *   避免「开了应用锁但打不开」的死锁）；两者都不可用时 UI 明示不可用并提供关闭开关的入口。
 * - 解锁成功只解 UI 闸门，**不触碰** Keystore KEK（主密码 KEK 不绑生物识别，后台收信不受影响）。
 */
object AppLock {

    private const val TAG = "JmailAppLock"

    /** 后台停留宽限：< 30s 回前台不重新上锁。 */
    private const val GRACE_MS = 30_000L

    private val _locked = MutableStateFlow(false)
    val locked: StateFlow<Boolean> = _locked

    private var backgroundedAt = 0L
    private var unlockedAt = 0L

    /** 冷启动判定：开关打开即上锁。 */
    fun lockIfEnabled(context: Context) {
        if (PrefsStore.appLockEnabled(context)) {
            _locked.value = true
        } else {
            _locked.value = false
        }
    }

    fun onBackground() {
        backgroundedAt = SystemClock.elapsedRealtime()
    }

    /** 回前台：开关开且后台停留超宽限 → 重新上锁（刚解锁的宽限期内不重复上锁）。 */
    fun onForeground(context: Context) {
        if (!PrefsStore.appLockEnabled(context)) {
            _locked.value = false
            return
        }
        val now = SystemClock.elapsedRealtime()
        if (unlockedAt != 0L && now - unlockedAt <= GRACE_MS) return
        val away = if (backgroundedAt == 0L) Long.MAX_VALUE else now - backgroundedAt
        if (_locked.value || away > GRACE_MS) {
            _locked.value = true
        }
    }

    fun unlock() {
        _locked.value = false
        unlockedAt = SystemClock.elapsedRealtime()
        DiagLog.add(TAG, "应用锁已解锁")
    }

    fun lock() {
        _locked.value = true
    }

    /** 当前设备是否具备可用认证方式（生物识别或设备凭据）。 */
    fun canAuthenticate(context: Context): Boolean =
        BiometricManager.from(context).canAuthenticate(
            BiometricManager.Authenticators.BIOMETRIC_WEAK or
                BiometricManager.Authenticators.DEVICE_CREDENTIAL,
        ) == BiometricManager.BIOMETRIC_SUCCESS

    /**
     * 弹系统认证框。
     * @param onError 失败原因（已本地化原文）给 UI 展示——不静默。
     */
    fun prompt(
        activity: FragmentActivity,
        onSuccess: () -> Unit,
        onError: (String) -> Unit,
    ) {
        if (!canAuthenticate(activity)) {
            onError(activity.getString(R.string.lock_unavailable))
            return
        }
        val executor = ContextCompat.getMainExecutor(activity)
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                unlock()
                onSuccess()
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                Log.w(TAG, "认证失败 code=$errorCode: $errString")
                DiagLog.add(TAG, "应用锁认证失败 code=$errorCode")
                onError(errString.toString())
            }
        }
        val prompt = BiometricPrompt(activity, executor, callback)
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle(activity.getString(R.string.lock_prompt_title))
            .setSubtitle(activity.getString(R.string.lock_prompt_subtitle))
            // DEVICE_CREDENTIAL 参与时不得设置 setNegativeButtonText（系统受限）
            .setAllowedAuthenticators(
                BiometricManager.Authenticators.BIOMETRIC_WEAK or
                    BiometricManager.Authenticators.DEVICE_CREDENTIAL,
            )
            .build()
        runCatching { prompt.authenticate(info) }
            .onFailure {
                Log.w(TAG, "BiometricPrompt 拉起失败: ${it.message}")
                onError(it.message ?: it.javaClass.simpleName)
            }
    }
}
