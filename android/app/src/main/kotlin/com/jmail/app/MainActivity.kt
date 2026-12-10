package com.jmail.app

import android.content.Context
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.jmail.app.data.MailRepository
import com.jmail.app.data.PrefsStore
import com.jmail.app.ui.nav.JmailApp

/**
 * Jmail Android 入口（M2 W5-W6 交互波）。
 * 骨架红线（AGENTS.md 架构红线 2）：UI 层零协议、零 SQL；数据一律经 core/bindings（UniFFI）
 * → data 层 MailRepository（05 §2：feature 只依赖 data，data 只依赖 core）。
 * 主题（JmailTheme 三选 + 命令面板切换）由 JmailApp 内部承载。
 * 语言（四语波）：attachBaseContext 经 PrefsStore.wrapLocale 按偏好包装 Locale，
 * 设置页切换后 recreate() 即时生效（纯 ComponentActivity 方案，零新依赖）。
 */
class MainActivity : ComponentActivity() {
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
        val r = MailRepository()
        repo = r
        setContent {
            JmailApp(repo = r)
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
