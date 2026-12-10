package com.jmail.app.data

import androidx.annotation.StringRes
import com.jmail.app.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.jmail_api.AccountConfig
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_api.ComposeInput
import uniffi.jmail_api.ConnectionTestRecord
import uniffi.jmail_api.FolderRecord
import uniffi.jmail_api.JmailException
import uniffi.jmail_api.MailAttachment
import uniffi.jmail_api.MessageRecord
import uniffi.jmail_api.SendReceipt
import uniffi.jmail_api.SyncEventRecord
import uniffi.jmail_api.SyncProgressCallback
import uniffi.jmail_api.SyncReport
import uniffi.jmail_api.ThreadSummaryRecord
import uniffi.jmail_model.SpecialUse

/**
 * 面向 UI 的最小 core 门面（05 §2 data/ 层职责：core 事件 → StateFlow；UI 层零协议零 SQL）。
 *
 * 聚合口径（brief 内测波）：多账户时对每账户 listThreads 分页，客户端合并按 lastAt 降序
 * 去重排序（分页 cursor = 每账户 offset，聚合页序在账户间不严格全局有序——内测可接受，
 * 正式聚合查询留 core 侧后置）；单账户（内测常态）即标准分页。
 *
 * 附件口径：ComposeScreen 内测波 attachments 恒空列表（SAF 选择器后置 W6+），
 * 但发送链路走 sendMailWithAttachments 保持接口接线。
 */
class MailRepository(
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO),
) {

    /**
     * 终结本实例全部协程（四语波评审 E2）：Activity 重建（recreate 切语/旋屏）时
     * 旧实例经 onDestroy → dispose 取消进行中的同步等后台任务，防孤儿协程白跑；
     * 新实例随新 Activity onCreate 重建，UiState 由 bootstrap 重新拉取。
     */
    fun dispose() {
        scope.cancel()
    }

    companion object {
        const val PAGE_SIZE = 30
        /**
         * msg_flags 位镜像（core jmail-model::msg_flags；绑定未导出常量面，
         * Windows 壳 types.ts MsgFlags 同构镜像：SEEN=1<<0 ANSWERED=1<<1 FLAGGED=1<<2 DELETED=1<<3 DRAFT=1<<4）。
         */
        const val FLAG_SEEN = 1L
        const val FLAG_ANSWERED = 1L shl 1
        const val FLAG_FLAGGED = 1L shl 2
        const val FLAG_DELETED = 1L shl 3
    }

    // ===== UiState =====
    sealed interface SyncUiState {
        data object Idle : SyncUiState
        data class Syncing(val detail: String) : SyncUiState
        data class Success(val pulledNew: Long, val flagsUpdated: Long) : SyncUiState
        data class Failed(val error: CoreError) : SyncUiState
    }

    data class UiState(
        val accounts: List<AccountSummaryRecord> = emptyList(),
        /** 抽屉文件夹树：全部账户扁平（UI 按 accountId 分组渲染）。 */
        val folders: List<FolderRecord> = emptyList(),
        /** 当前文件夹锚（accountId, folderId）；folderId=null = 聚合收件箱。 */
        val currentFolderId: Long? = null,
        val currentFolderAccountId: Long? = null,
        val threads: List<ThreadSummaryRecord> = emptyList(),
        val loadingThreads: Boolean = false,
        val hasMore: Boolean = false,
        val sync: SyncUiState = SyncUiState.Idle,
    )

    sealed interface UiEvent {
        /** Snackbar/Toast 文案（资源键 + 可选原文摘要）。 */
        data class Notice(@StringRes val resId: Int, val detail: String? = null) : UiEvent
        data class Failure(val error: CoreError) : UiEvent
    }

    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state

    private val _events = MutableSharedFlow<UiEvent>(extraBufferCapacity = 32)
    val events: SharedFlow<UiEvent> = _events.asSharedFlow()

    /** 每账户分页 offset（重查/切夹时重置）。 */
    private val offsets = HashMap<Long, Int>()

    // ===== 账户/文件夹/列表 =====

    /** 启动/刷新：账户 → 文件夹 → 线程首页。core 未初始化抛 IllegalState 由 UI 降级。 */
    suspend fun refreshAll() {
        val accounts = CoreRuntime.call { it.listAccounts() }
        val folders = accounts.flatMap { acc ->
            runCatching { CoreRuntime.call { c -> c.listFolders(acc.id) } }.getOrDefault(emptyList())
        }
        _state.update { it.copy(accounts = accounts, folders = folders) }
        reloadThreads()
    }

    /** 切换文件夹（null = 聚合收件箱）。 */
    suspend fun selectFolder(folderId: Long?) {
        val accId = if (folderId == null) {
            null
        } else {
            _state.value.folders.firstOrNull { it.id == folderId }?.accountId
        }
        _state.update { it.copy(currentFolderId = folderId, currentFolderAccountId = accId) }
        reloadThreads()
    }

    /** 重查线程首页（同步完成回写列表同一路径）。 */
    suspend fun reloadThreads() {
        offsets.clear()
        _state.update { it.copy(threads = emptyList(), loadingThreads = true, hasMore = false) }
        appendThreadsPage()
    }

    /** 无限滚动：追加下一页（末行触发）。 */
    suspend fun loadMoreThreads() {
        val cur = _state.value
        if (cur.loadingThreads || !cur.hasMore) return
        appendThreadsPage()
    }

    private suspend fun appendThreadsPage() {
        val st = _state.value
        val accounts = st.accounts
        if (accounts.isEmpty()) {
            _state.update { it.copy(threads = emptyList(), loadingThreads = false, hasMore = false) }
            return
        }
        _state.update { it.copy(loadingThreads = true) }
        // 文件夹锚定单账户；聚合 = 全账户各拉一页合并。
        val targets = st.currentFolderAccountId?.let { accounts.filter { a -> a.id == it } } ?: accounts
        val fetched = ArrayList<ThreadSummaryRecord>()
        var anyFull = false
        for (acc in targets) {
            val off = (offsets[acc.id] ?: 0)
            val page = runCatching {
                CoreRuntime.call { c ->
                    c.listThreads(
                        accountId = acc.id,
                        folderId = st.currentFolderId.takeIf { st.currentFolderAccountId == acc.id },
                        offset = off.toLong(),
                        limit = PAGE_SIZE.toLong(),
                    )
                }
            }.getOrElse { e ->
                emitFailure(e)
                emptyList()
            }
            if (page.size >= PAGE_SIZE) anyFull = true
            offsets[acc.id] = off + page.size
            fetched += page
        }
        val merged = (st.threads + fetched)
            .distinctBy { it.threadId }
            .sortedWith(compareByDescending<ThreadSummaryRecord> { it.isPinned }.thenByDescending { it.lastAt })
        _state.update { it.copy(threads = merged, loadingThreads = false, hasMore = anyFull) }
    }

    /** 阅读页：会话内邮件列表（时间正序，05 §3.2 缺口 #3）。 */
    suspend fun threadMessages(threadId: Long): List<MessageRecord> =
        CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 200) }

    /** 标记单封已读（打开阅读页延迟 1s 后整会话逐封落 SEEN，docs/10 §5.3）。 */
    suspend fun markSeen(messageId: Long, currentFlags: Long) {
        runCatching {
            CoreRuntime.call { c -> c.setMessageFlags(messageId, currentFlags or FLAG_SEEN) }
        }.onFailure { emitFailure(it) }
    }

    /** 任意标志位落库（星标切换/标未读；本地即时 + sync_op 上推，05 §3.2 缺口 #4）。 */
    suspend fun setMessageFlags(messageId: Long, flags: Long) {
        runCatching {
            CoreRuntime.call { c -> c.setMessageFlags(messageId, flags) }
        }.onFailure { emitFailure(it) }
    }

    // ===== 搜索 =====

    /** 全库搜索（accountId=null=全账户；CJK bigram 召回）。失败返回空列表并 emit 事件。 */
    suspend fun searchThreads(query: String, limit: Long = 50): List<ThreadSummaryRecord> =
        runCatching {
            CoreRuntime.call { c -> c.searchThreads(query, null, 0, limit) }
        }.getOrElse { e ->
            emitFailure(e)
            emptyList()
        }

    // ===== 撰写 / 发送 / 草稿 =====

    /** 草稿落核心（ComposeScreen 5s 防抖调用）。 */
    suspend fun saveDraft(compose: ComposeInput): Long =
        CoreRuntime.call { c -> c.saveDraft(compose) }

    /**
     * 发送（附件恒空列表内测口径，链路走 sendMailWithAttachments）→ 处理发件队列。
     * 发送成功 toast 由 UI 侧基于返回 receipt 判定（state == "sent"）。
     */
    suspend fun sendMailWithAttachments(
        compose: ComposeInput,
        attachments: List<MailAttachment> = emptyList(),
    ): SendReceipt {
        val receipt = CoreRuntime.call { c -> c.sendMailWithAttachments(compose, attachments) }
        runCatching { CoreRuntime.call { c -> c.processOutbox(compose.accountId, 10) } }
            .onFailure { emitFailure(it) }
        return receipt
    }

    // ===== 同步 =====

    /** 立即同步全部账户（逐账户串行；进度经 SyncProgressCallback → sync StateFlow 实时）。 */
    fun syncNow() {
        val accounts = _state.value.accounts
        if (accounts.isEmpty()) return
        scope.launch {
            var totalPulled = 0L
            var totalFlags = 0L
            var failed: CoreError? = null
            _state.update { it.copy(sync = SyncUiState.Syncing("")) }
            for (acc in accounts) {
                try {
                    val report: SyncReport = CoreRuntime.call { c ->
                        c.syncAccount(acc.id, progressCallback(acc.id))
                    }
                    totalPulled += report.pulledNew
                    totalFlags += report.flagsUpdated
                    _state.update { it.copy(sync = SyncUiState.Success(report.pulledNew, report.flagsUpdated)) }
                } catch (e: JmailException) {
                    failed = CoreError.from(e)
                    _state.update { it.copy(sync = SyncUiState.Failed(failed!!)) }
                } catch (t: Throwable) {
                    failed = t.toCoreError()
                    _state.update { it.copy(sync = SyncUiState.Failed(failed!!)) }
                }
            }
            if (failed != null) {
                _events.emit(UiEvent.Failure(failed))
            } else {
                _events.emit(UiEvent.Notice(R.string.sync_done_toast, "$totalPulled"))
            }
            reloadThreads()
            // 同步可能新建成服务器文件夹：完成后刷新 folders 快照（W5-W6 实证补强）
            refreshFoldersIntoState()
            // 完成态停留后回 Idle（UI 芯片行消失语义，docs/10 §4 #12）
            kotlinx.coroutines.delay(1500)
            _state.update { it.copy(sync = SyncUiState.Idle) }
        }
    }

    /** uniffi 回调仅单线程调用：实现内立即 post 到协程（05 §3.2 约定）。 */
    private fun progressCallback(accountId: Long) = object : SyncProgressCallback {
        override fun onEvent(event: SyncEventRecord) {
            scope.launch {
                _state.update {
                    it.copy(sync = SyncUiState.Syncing(event.folder ?: event.kind))
                }
            }
        }
    }

    // ===== 动作：全部已读 / 标志位 / 归档 / 删除 =====

    suspend fun markFolderRead(folderId: Long) {
        runCatching { CoreRuntime.call { c -> c.markFolderRead(folderId) } }
            .onSuccess { _events.emit(UiEvent.Notice(R.string.mark_read_done_toast, "${it.affected}")) }
            .onFailure { emitFailure(it) }
        reloadThreads()
    }

    /** 归档/删除 = moveMessage 到 special_use 对应夹（失败 toast 原文）。 */
    suspend fun moveMessageToSpecialUse(messageId: Long, use: SpecialUse): Boolean {
        val folder = _state.value.folders.firstOrNull { it.specialUse == use }
        if (folder == null) {
            _events.emit(UiEvent.Notice(R.string.err_no_special_folder, use.name))
            return false
        }
        return runCatching { CoreRuntime.call { c -> c.moveMessage(messageId, folder.id) } }
            .onSuccess { reloadThreads() }
            .onFailure { emitFailure(it) }
            .isSuccess
    }

    // ===== 批量操作 + 撤销体系（W5-W6 交互波，docs/10 §5.2/§5.6）=====

    /**
     * 撤销条目：一次归档/删除/移动产生的反向移动表。
     * **core 无专用 undo**（§5.6 前置核对结论）：撤销 = 逐条反向 moveMessage 回原夹。
     */
    data class UndoEntry(
        @StringRes val labelRes: Int, // 已归档/已删除/已移动 N 项（带 %1$d）
        val count: Int,
        /** 反向移动表：messageId → 原文件夹 id。 */
        val backMoves: List<Pair<Long, Long>>,
    )

    private val _undo = MutableStateFlow<UndoEntry?>(null)

    /** 当前撤销条目（null = 无）；UI 5s 计时到期调 [dismissUndo]。 */
    val undo: StateFlow<UndoEntry?> = _undo

    fun dismissUndo() {
        _undo.value = null
    }

    /** folders 实时刷新进 state（moveMessageToSpecialUse 路由与抽屉投影共用快照）。 */
    private suspend fun refreshFoldersIntoState() {
        val accounts = _state.value.accounts
        val folders = accounts.flatMap { acc ->
            runCatching { CoreRuntime.call { c -> c.listFolders(acc.id) } }.getOrDefault(emptyList())
        }
        _state.update { it.copy(folders = folders) }
    }

    /** 撤销：逐条反向 moveMessage 回原夹 → 重查列表。失败逐条 toast 原文。 */
    suspend fun undoLast() {
        val entry = _undo.value ?: return
        for ((messageId, folderId) in entry.backMoves) {
            runCatching { CoreRuntime.call { c -> c.moveMessage(messageId, folderId) } }
                .onFailure { emitFailure(it) }
        }
        _undo.value = null
        reloadThreads()
    }

    /** 会话内全部邮件（列表/批量单位 = 会话，操作单位 = 邮件 moveMessage）。 */
    private suspend fun threadMessagesFor(threadId: Long): List<MessageRecord> =
        runCatching { CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 500) } }
            .getOrElse { emptyList() }

    /** 批量归档/删除/垃圾（special_use 路由）→ 记撤销条目。folders 先实时刷新（防快照滞后，W5-W6 实证）。 */
    suspend fun moveThreads(threadIds: List<Long>, use: SpecialUse, @StringRes labelRes: Int): Boolean {
        refreshFoldersIntoState()
        val folder = _state.value.folders.firstOrNull { it.specialUse == use }
        if (folder == null) {
            _events.emit(UiEvent.Notice(R.string.err_no_special_folder, use.name))
            return false
        }
        return moveThreadsToFolder(threadIds, folder.id, labelRes)
    }

    /** 批量移动到指定文件夹（L2 文件夹选择 sheet 路径）→ 记撤销条目。 */
    suspend fun moveThreadsToFolder(
        threadIds: List<Long>,
        folderId: Long,
        @StringRes labelRes: Int,
    ): Boolean {
        val backMoves = ArrayList<Pair<Long, Long>>()
        for (threadId in threadIds) {
            for (m in threadMessagesFor(threadId)) {
                runCatching { CoreRuntime.call { c -> c.moveMessage(m.id, folderId) } }
                    .onSuccess { backMoves += m.id to m.folderId }
                    .onFailure { emitFailure(it) }
            }
        }
        if (backMoves.isNotEmpty()) {
            _undo.value = UndoEntry(labelRes, backMoves.size, backMoves)
            reloadThreads()
            return true
        }
        return false
    }

    /** 单封删除/归档（阅读页邮件卡菜单路径）：fromFolderId 供撤销回原夹。folders 先实时刷新。 */
    suspend fun moveSingleMessage(
        messageId: Long,
        fromFolderId: Long,
        use: SpecialUse,
        @StringRes labelRes: Int,
    ): Boolean {
        refreshFoldersIntoState()
        val folder = _state.value.folders.firstOrNull { it.specialUse == use }
        if (folder == null) {
            _events.emit(UiEvent.Notice(R.string.err_no_special_folder, use.name))
            return false
        }
        return runCatching { CoreRuntime.call { c -> c.moveMessage(messageId, folder.id) } }
            .onSuccess {
                _undo.value = UndoEntry(labelRes, 1, listOf(messageId to fromFolderId))
                reloadThreads()
            }
            .onFailure { emitFailure(it) }
            .isSuccess
    }

    /**
     * 批量标志位（已读/未读/星标切换）：set=true 置位，false 清位。
     * 标志类不做撤销（§5.6：低破坏性，长按菜单可改回）。
     */
    suspend fun setThreadsFlag(threadIds: List<Long>, flag: Long, set: Boolean): Boolean {
        var changed = false
        for (threadId in threadIds) {
            for (m in threadMessagesFor(threadId)) {
                val next = if (set) m.flags or flag else m.flags and flag.inv()
                if (next != m.flags) {
                    runCatching { CoreRuntime.call { c -> c.setMessageFlags(m.id, next) } }
                        .onSuccess { changed = true }
                        .onFailure { emitFailure(it) }
                }
            }
        }
        if (changed) reloadThreads()
        return changed
    }

    // ===== 账户向导 =====

    suspend fun testConnection(cfg: AccountConfig, secret: String): ConnectionTestRecord =
        CoreRuntime.call { c -> c.testConnection(cfg, secret) }

    /** 内测简化口径：secret 明文直传 core（core 内 secrets.enc v1 落盘）；Keystore 桥 W7。 */
    suspend fun addAccount(cfg: AccountConfig, secret: String): Long {
        val id = CoreRuntime.call { c -> c.addAccount(cfg, secret) }
        refreshAll()
        return id
    }

    // ===== 事件 =====

    /** UI 侧动作失败上报（向导测试连接等非 State 链路）。 */
    suspend fun notifyFailure(t: Throwable) = emitFailure(t)

    /** UI 侧通知上报（成功 toast 等）。 */
    suspend fun notify(@StringRes resId: Int, detail: String? = null) {
        _events.emit(UiEvent.Notice(resId, detail))
    }

    private suspend fun emitFailure(t: Throwable) {
        _events.emit(UiEvent.Failure(t.toCoreError()))
    }
}
