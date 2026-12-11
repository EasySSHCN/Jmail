package com.jmail.app.data

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * 后台变更信号（前台服务 IDLE 通道 → UI 刷新）。
 *
 * core 的 `startIdle(accountId)` 内部自管连接/重连，**没有回调参数**（真实签名见绑定
 * `startIdle(accountId: Long): Boolean`），因此壳侧用「数值变化探测 + 信号广播」补上 UI 侧
 * 的实时性：前台服务发现账户会话数增长 → 发通知 + [emit] → `JmailApp` 收到即 refreshAll。
 *
 * 单进程单例；`extraBufferCapacity` 取 8，避免服务高频 emit 时挂起。
 */
object SyncSignals {

    private val _onRemoteChange = MutableSharedFlow<Long>(extraBufferCapacity = 8)
    val onRemoteChange: SharedFlow<Long> = _onRemoteChange.asSharedFlow()

    fun emit(accountId: Long) {
        _onRemoteChange.tryEmit(accountId)
    }
}
