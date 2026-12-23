package com.jmail.app

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.data.PrivacyState
import com.jmail.app.notify.DeepLink
import com.jmail.app.notify.NotifyChannels
import com.jmail.app.notify.NotifyHelper
import com.jmail.app.security.AppLock
import com.jmail.app.ui.nav.JmailApp
import com.jmail.app.ui.theme.UiPrefs

/**
 * Jmail Android 入口（M2 W5-W6 交互波；本波挂后台收信/通知/应用锁生命周期）。
 *
 * 骨架红线（AGENTS.md 架构红线 2）：UI 层零协议、零 SQL；数据一律经 core/bindings（UniFFI）
 * → data 层 MailRepository（05 §2：feature 只依赖 data，data 只依赖 core）。
 *
 * 为什么是 FragmentActivity：`androidx.biometric.BiometricPrompt` 只接受 FragmentActivity/Fragment
 * （ComponentActivity 会直接抛类型不符）。FragmentActivity 是 ComponentActivity 子类，
 * setContent / enableEdgeToEdge / BackHandler 全部照旧可用。
 *
 * 生命周期职责：
 * - `onCreate`：通知渠道幂等创建 → UI 偏好装载 → 应用锁判定 → 通知深链解析 → FLAG_SECURE；
 * - `onStart/onStop`：前后台切换驱动应用锁重新上锁（后台 > 30s 才锁）；
 * - `onNewIntent`：点通知复用实例时重新解析深链。
 */
class MainActivity : FragmentActivity() {

    companion object {
        private const val TAG = "JmailNative"

        init {
            // M1-W14b 冒烟：显式 dlopen UniFFI cdylib（cargo-ndk 三 ABI 产物）。
            // M2 W3-W4 起 JNA Native.load("jmail_api") 接管业务加载；本块保留为 so 存在性
            // 早期冒烟（失败仅告警不阻塞，降级链路见 CoreRuntime.initialize）。
            try {
                System.loadLibrary("jmail_api")
                Log.i(TAG, "libjmail_api.so loaded")
            } catch (e: UnsatisfiedLinkError) {
                Log.w(TAG, "libjmail_api.so not available yet: ${e.message}")
            }
        }
    }

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(PrefsStore.wrapLocale(newBase))
    }

    /** 数据门面（评审 E2）：Activity 字段持有，onDestroy 统一 dispose 旧实例协程。 */
    private var repo: MailRepository? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // 通知五渠道（05 §6）：幂等创建，早于任何通知发出
        NotifyChannels.ensure(this)
        // 隐私同意状态进 data 层缓存（R-20261211-022：MailRepository 无 Context，
        // 其联网门禁只读这份缓存；必须早于任何 core/网络调用）
        PrivacyState.refresh(this)
        // 外观偏好（主题/字号/密度）装载到可观察层
        UiPrefs.refresh(this)
        // 应用锁：开关打开则冷启动即锁
        AppLock.lockIfEnabled(this)
        // 通知点击深链（冷启动路径）
        handleDeepLink(intent)
        applySecureFlag()
        val r = MailRepository(applicationContext)
        repo = r
        setContent {
            JmailApp(repo = r)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleDeepLink(intent)
    }

    override fun onStart() {
        super.onStart()
        AppLock.onForeground(this)
        applySecureFlag()
    }

    override fun onResume() {
        super.onResume()
        applySecureFlag()
    }

    override fun onStop() {
        super.onStop()
        AppLock.onBackground()
    }

    /** 解析通知深链 extra → 交给 Compose 导航（消费后清除，避免旋屏重复跳转）。 */
    private fun handleDeepLink(intent: Intent?) {
        val threadId = intent?.getLongExtra(NotifyHelper.EXTRA_THREAD_ID, -1L) ?: -1L
        if (threadId > 0) {
            DeepLink.post(threadId)
            intent?.removeExtra(NotifyHelper.EXTRA_THREAD_ID)
        }
    }

    /** 防截屏（05 §6：锁屏内容遮蔽可选；仅在「应用锁 + 防截屏」同时开启时生效）。 */
    private fun applySecureFlag() {
        val enabled = PrefsStore.secureScreenEnabled(this) && PrefsStore.appLockEnabled(this)
        if (enabled) {
            window.setFlags(
                WindowManager.LayoutParams.FLAG_SECURE,
                WindowManager.LayoutParams.FLAG_SECURE,
            )
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        // recreate()（切语/旋屏）与真退出均触发：旧实例 scope.cancel 防孤儿任务；
        // 新 Activity onCreate 已建新实例，此处置空仅断引用。
        repo?.dispose()
        repo = null
    }
}
