package com.jmail.app.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * 网络连接状态观察（docs/10 §5.7 离线态，W5-W6）：
 * ConnectivityManager 默认网络回调 → StateFlow<Boolean>；离线时邮箱页顶栏下常驻
 * warning 芯片「离线 · 邮件缓存可读」，空列表切「无网络」空态。
 * registerDefaultNetworkCallback 在 onAvailable/onLost 逐网络触发，onLost 后全量重查
 * activeNetwork 能力避免多网络（WiFi+蜂窝）切换误报。
 * 必须配对 [dispose]（DisposableEffect onDispose）注销回调。
 */
class ConnectivityObserver(context: Context) {

    private val cm =
        context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager

    private val _online = MutableStateFlow(query())
    val online: StateFlow<Boolean> = _online

    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            _online.value = true
        }

        override fun onLost(network: Network) {
            _online.value = query()
        }

        override fun onUnavailable() {
            _online.value = false
        }
    }

    init {
        runCatching { cm.registerDefaultNetworkCallback(callback) }
    }

    /** 当前默认网络是否具备 INTERNET 能力（无默认网络 = 离线）。 */
    private fun query(): Boolean {
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    fun dispose() {
        runCatching { cm.unregisterNetworkCallback(callback) }
    }
}
