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
import com.jmail.app.notify.NotifyHelper
import uniffi.jmail_api.AccountConfig
import uniffi.jmail_api.AccountDeleteReport
import uniffi.jmail_api.AccountSummaryRecord
import uniffi.jmail_api.ComposeInput
import uniffi.jmail_api.ConflictRecord
import uniffi.jmail_api.SanitizedBody
import uniffi.jmail_api.ConnectionTestRecord
import uniffi.jmail_api.FolderRecord
import uniffi.jmail_api.IdentityInput
import uniffi.jmail_api.IdentityRecord
import uniffi.jmail_api.JmailException
import uniffi.jmail_api.KeepSide
import uniffi.jmail_api.LabelRecord
import uniffi.jmail_api.LicenseVerifyResult
import uniffi.jmail_api.RevokeApplyResult
import uniffi.jmail_api.MailAttachment
import uniffi.jmail_api.MessageRecord
import uniffi.jmail_api.OutboxRecord
import uniffi.jmail_api.RestoreReport
import uniffi.jmail_api.RuleInput
import uniffi.jmail_api.RuleRecord
import uniffi.jmail_api.ScheduledRecord
import uniffi.jmail_api.SendReceipt
import uniffi.jmail_api.SnoozeRecord
import uniffi.jmail_api.SyncEventRecord
import uniffi.jmail_api.SyncProgressCallback
import uniffi.jmail_api.SyncReport
import uniffi.jmail_api.ThreadSummaryRecord
import uniffi.jmail_model.SpecialUse

/**
 * 撤销清单唯一拉取点（S11 §11.3.1：父级站点托管，同 latest.json 目录，HTTPS 裸 GET）。
 * debug 联测覆盖开关（协调方 2026-12-15 10:29 裁定）：debug 构建读 BuildConfig.JMAIL_REVOKE_URL_DEBUG
 * （由 build.gradle.kts debug 块 buildConfigField 生成，可 -PjmailDebugRevokeHost 覆盖）；
 * release 走原硬编码常量——BuildConfig.DEBUG 恒 false，R8 静态折叠，字节语义不变。
 */
private val revokeManifestUrl: String
    get() = if (com.jmail.app.BuildConfig.DEBUG) com.jmail.app.BuildConfig.JMAIL_REVOKE_URL_DEBUG
    else "https://jmail.cn/update/revoke.json"

/**
 * 面向 UI 的最小 core 门面（05 §2 data/ 层职责：core 事件 → StateFlow；UI 层零协议零 SQL）。
 *
 * 聚合口径（brief 内测波）：多账户时对每账户 listThreads 分页，客户端合并按 lastAt 降序
 * 去重排序（分页 cursor = 每账户 offset，聚合页序在账户间不严格全局有序——内测可接受，
 * 正式聚合查询留 core 侧后置）；单账户（内测常态）即标准分页。
 *
 * 附件口径：ComposeScreen 内测波 attachments 恒空列表（SAF 选择器后置 开发阶段+），
 * 但发送链路走 sendMailWithAttachments 保持接口接线。
 */
class MailRepository(
    /**
     * 应用 Context（可空）：只为**通知产出**提供入口（发件失败/安全告警），
     * 不参与任何业务判定。MainActivity 传 applicationContext；
     * 单测/无 Context 场景为 null → 通知静默跳过（业务行为不变）。
     */
    private val appContext: android.content.Context? = null,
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
        /** 协调方 16:37 补充指令：foldersDone/FoldersTotal = 夹级进度（FolderSynced 计数 / listFolders 快照）；
         *  foldersTotal <= 0（未知）→ UI 退半确定条 + 「已收 N 封」文案。 */
        data class Syncing(
            val detail: String,
            val fetched: Int = 0,
            val foldersDone: Int = 0,
            val foldersTotal: Int = -1,
        ) : SyncUiState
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

    /**
     * 会话聚合开关（相关改进 · 0.8.22）：**默认 false = 逐封平铺**（每封邮件独立
     * 一行，行身份 = message.id）；true = 会话聚合（同主题归并，原行为）。每次读偏好
     * 即时生效于下一次列表/搜索/动作展开。
     */
    private fun threadGroupEnabled(): Boolean =
        appContext?.let { PrefsStore.threadGroupEnabled(it) } ?: false

    /**
     * 联网门禁（相关改进：同意前零联网）。
     *
     * 为什么在 data 层收口：联网动作全在本类（同步/发信/取图/连通性测试），若各 UI 页各判一次，
     * 迟早漏一个入口；这里一次性短路，被拦时**发一条可见提示并写诊断**（不静默失败——
     * 用户点同步却毫无反应是最糟的体验）。
     */
    private suspend fun networkAllowed(scene: String): Boolean {
        if (PrivacyState.accepted()) return true
        DiagLog.add("Privacy", "$scene 被隐私门禁拦截（未同意）")
        _events.emit(UiEvent.Notice(R.string.privacy_required_toast))
        return false
    }

    // ===== 账户/文件夹/列表 =====

    /** 启动/刷新：账户 → 文件夹 → 有效账户上限 → 线程首页。core 未初始化抛 IllegalState 由 UI 降级。 */
    suspend fun refreshAll() {
        val rawAccounts = CoreRuntime.call { it.listAccounts() }
        // 0.8.25 账号抽屉顺序：按本地保存的 account_order_v1 投影（新账号追加末尾/删除清理）
        val accounts = applySavedAccountOrder(rawAccounts)
        val folders = accounts.flatMap { acc ->
            runCatching { CoreRuntime.call { c -> c.listFolders(acc.id) } }.getOrDefault(emptyList())
        }
        // 相关改进：同 special_use 双行（protected 默认夹 + 服务器自报夹）投影层去重
        _state.update { it.copy(accounts = accounts, folders = FolderListDeduper.dedupe(folders)) }
        // 上限与账户数同屏判定（设置页「已用/上限」、抽屉添加入口、向导门禁三处共读），
        // 故与账户列表在同一次刷新里取——保证两个值不会一新一旧。
        refreshVipState()
        reloadThreads()
    }

    /**
     * 0.8.25：按 `account_order_v1` 保存顺序给账户投影排序。
     * - 首次（无保存记录）→ 保存 core 当前顺序；
     * - 新账号（core 有、保存里无）→ 追加末尾并回写；
     * - 已删除账号（保存里有、core 无）→ 合并时丢弃并回写（删除清理的第二道保险）；
     * - appContext 为空（纯单测/无 Context）→ 原样返回。
     */
    private fun applySavedAccountOrder(raw: List<AccountSummaryRecord>): List<AccountSummaryRecord> {
        val ctx = appContext ?: return raw
        val currentIds = raw.map { it.id }
        val saved = PrefsStore.accountOrder(ctx)
        val merged = AccountOrder.merge(saved, currentIds)
        if (merged != saved) PrefsStore.setAccountOrder(ctx, merged)
        if (merged == currentIds) return raw
        val byId = raw.associateBy { it.id }
        return merged.mapNotNull { byId[it] }
    }

    /**
     * 0.8.25 抽屉账号拖拽排序提交：按 [orderedIds] 重排 [UiState.accounts] 并落盘 `account_order_v1`。
     * 幂等；未出现在 [orderedIds] 中的当前账号追加末尾（不丢账号）；只动账户顺序，
     * 不触碰 [UiState.currentFolderId]/[UiState.currentFolderAccountId]/folders 展开快照。
     */
    fun reorderAccounts(orderedIds: List<Long>) {
        val current = _state.value.accounts
        val currentIds = current.map { it.id }
        val merged = AccountOrder.applyUserOrder(currentIds, orderedIds)
        if (merged == currentIds) return
        val byId = current.associateBy { it.id }
        _state.update { it.copy(accounts = merged.mapNotNull { id -> byId[id] }) }
        appContext?.let { PrefsStore.setAccountOrder(it, merged) }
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
                    // 相关改进：平铺口径（默认）= listThreadsFlat 每封独立一行；聚合口径 = thread 归并
                    if (threadGroupEnabled()) {
                        c.listThreads(
                            accountId = acc.id,
                            folderId = st.currentFolderId.takeIf { st.currentFolderAccountId == acc.id },
                            offset = off.toLong(),
                            limit = PAGE_SIZE.toLong(),
                        )
                    } else {
                        c.listThreadsFlat(
                            accountId = acc.id,
                            folderId = st.currentFolderId.takeIf { st.currentFolderAccountId == acc.id },
                            offset = off.toLong(),
                            limit = PAGE_SIZE.toLong(),
                        )
                    }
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

    /** 阅读页：会话内邮件列表（时间正序，05 §3.2 缺口 #3）。
     *  相关改进：平铺口径（默认）= 行身份 message.id → 单封阅读。 */
    suspend fun threadMessages(threadId: Long): List<MessageRecord> =
        if (threadGroupEnabled()) {
            CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 200) }
        } else {
            listOf(CoreRuntime.call { c -> c.getMessage(threadId) })
        }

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

    /** 全库搜索（accountId=null=全账户；CJK bigram 召回）。失败返回空列表并 emit 事件。
     *  相关改进：平铺口径（默认）= searchThreadsFlat 命中邮件各占一行（无会话去重）。 */
    suspend fun searchThreads(query: String, limit: Long = 50): List<ThreadSummaryRecord> =
        if (threadGroupEnabled()) {
            runCatching {
                CoreRuntime.call { c -> c.searchThreads(query, null, 0, limit) }
            }.getOrElse { e ->
                emitFailure(e)
                emptyList()
            }
        } else {
            runCatching {
                CoreRuntime.call { c -> c.searchThreadsFlat(query, null, 0, limit) }
            }.getOrElse { e ->
                emitFailure(e)
                emptyList()
            }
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
            // 相关改进：同意前不发同步（首帧 auto-sync 路径同样走这里）
            if (!networkAllowed("手动同步")) return@launch
            var totalPulled = 0L
            var totalFlags = 0L
            var failed: CoreError? = null
            syncFetchedCount = 0
            syncFoldersDone = 0
            syncFoldersTotal = -1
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
            // 同步可能新建成服务器文件夹：完成后刷新 folders 快照（开发阶段 实证补强）
            refreshFoldersIntoState()
            // 完成态停留后回 Idle（UI 芯片行消失语义，docs/10 §4 #12）
            kotlinx.coroutines.delay(1500)
            _state.update { it.copy(sync = SyncUiState.Idle) }
        }
    }

    /** uniffi 回调仅单线程调用：实现内立即 post 到协程（05 §3.2 约定）。
     *  相关改进：MessageFetched 计数（向导「已收 N 封」阶段文案数据面）；
     *  协调方 16:37 补充：FolderSynced 逐夹完成计数（进度条分子）。 */
    private var syncFetchedCount: Int = 0
    private var syncFoldersDone: Int = 0

    /** 夹级进度分母（单账户 syncAccountNow 取 listFolders 快照；多账户 syncNow 未知 = -1）。 */
    private var syncFoldersTotal: Int = -1

    private fun progressCallback(accountId: Long) = object : SyncProgressCallback {
        override fun onEvent(event: SyncEventRecord) {
            scope.launch {
                if (event.kind == "MessageFetched") syncFetchedCount += 1
                if (event.kind == "FolderSynced") syncFoldersDone += 1
                _state.update {
                    it.copy(
                        sync = SyncUiState.Syncing(
                            event.folder ?: event.kind,
                            syncFetchedCount,
                            syncFoldersDone,
                            syncFoldersTotal,
                        ),
                    )
                }
            }
        }
    }

    /**
     * 相关改进：取消同步（core cancel_sync 语义——安全终止、保留已拉取数据、
     * 账户不落幽灵态可重试）。向导首同步取消入口。
     */
    suspend fun cancelSyncNow(accountId: Long): Boolean =
        runCatching { CoreRuntime.call { c -> c.cancelSync(accountId) } }
            .onFailure { DiagLog.add("Sync", "cancel_sync 调用失败: ${it.message}") }
            .getOrDefault(false)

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

    // ===== 批量操作 + 撤销体系（开发阶段 交互波，docs/10 §5.2/§5.6）=====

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
        // 相关改进：同 special_use 双行投影层去重（与 refreshAll 同口径）
        _state.update { it.copy(folders = FolderListDeduper.dedupe(folders)) }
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

    /** 会话内全部邮件（列表/批量单位 = 会话，操作单位 = 邮件 moveMessage）。
     *  相关改进：平铺口径（默认）= 行身份 message.id → 动作只作用该封。 */
    private suspend fun threadMessagesFor(threadId: Long): List<MessageRecord> =
        if (threadGroupEnabled()) {
            runCatching { CoreRuntime.call { c -> c.listThreadMessages(threadId, 0, 500) } }
                .getOrElse { emptyList() }
        } else {
            runCatching { listOf(CoreRuntime.call { c -> c.getMessage(threadId) }) }
                .getOrElse { emptyList() }
        }

    /** 批量归档/删除/垃圾（special_use 路由）→ 记撤销条目。folders 先实时刷新（防快照滞后，开发阶段 实证）。 */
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

    /** 连通性测试（向导「测试连接」）：真实 TCP+TLS 探测 = 联网，须过隐私门禁。 */
    suspend fun testConnection(cfg: AccountConfig, secret: String): ConnectionTestRecord {
        if (!networkAllowed("连通性测试")) throw JmailException.Config("隐私条款未同意")
        return CoreRuntime.call { c -> c.testConnection(cfg, secret) }
    }

    /** 内测简化口径：secret 明文直传 core（core 内 secrets.enc v1 落盘）；Keystore 桥 开发阶段。 */
    suspend fun addAccount(cfg: AccountConfig, secret: String): Long {
        // 添加账户 = 提交服务器地址 + 凭据（等于联网授权），未同意隐私一律拦下
        if (!networkAllowed("添加账户")) throw JmailException.Config("隐私条款未同意")
        val id = CoreRuntime.call { c -> c.addAccount(cfg, secret) }
        // 相关改进 可验证性（仅 debug）：把落库后的接收侧配置打到 logcat，
        // 使「POP3 账户写的是 pop3_* 而非 imap_*」可在真机上直接取证
        //（SQLCipher 库无法用 adb 直读，run-as 也拿不到 db_key，日志是最小侵入路径）。
        if (com.jmail.app.BuildConfig.DEBUG) {
            android.util.Log.i(
                "JmailDebug",
                "addAccount id=$id provider=${cfg.provider} authType=${cfg.authType} " +
                    "imapHost=${cfg.imapHost} pop3Host=${cfg.pop3Host} " +
                    "pop3Port=${cfg.pop3Port} pop3Security=${cfg.pop3Security}",
            )
        }
        refreshAll()
        return id
    }

    // ===== 账户管理（相关改进：删除/重新授权接线，与 Windows 开发阶段 相关改进① 同口径） =====

    /**
     * 删除单个账户（core `delete_account(id, purge=false)`，软删 + 本机缓存清除；
     * 与 Windows `doDelete` 一致 purge=false——服务器邮件不受影响）。
     * 纯本地库操作，不走联网门禁；成功后 refreshAll 重建账户/文件夹/线程面。
     * 返回 null = 失败（错误已经 emitFailure 上报 UI）。
     */
    suspend fun deleteAccount(accountId: Long): AccountDeleteReport? =
        runCatching {
            CoreRuntime.call { c -> c.deleteAccount(accountId, false) }
        }.onSuccess { report ->
            DiagLog.add("Account", "账户 $accountId 已删除 mode=${report.mode} blobs=${report.blobFilesRemoved}")
            // 0.8.25：账号顺序持久化里同步清理该 id（refreshAll 的合并也会再清一遍）
            appContext?.let { PrefsStore.removeAccountFromOrder(it, accountId) }
            refreshAll()
        }.onFailure { emitFailure(it) }.getOrNull()

    /**
     * 重新授权：以新凭据覆盖账户 secrets（core `update_account_secret`，core 内部
     * 先连通性分探再落盘——与 Windows `updateAccountSecret` 同语义）。离线/凭据错误
     * 由 core 报错，经 emitFailure 上报；返回是否成功。
     */
    suspend fun updateAccountSecret(accountId: Long, newSecret: String): Boolean =
        runCatching {
            CoreRuntime.call { c -> c.updateAccountSecret(accountId, newSecret) }
        }.onSuccess {
            DiagLog.add("Account", "账户 $accountId 凭据已更新（重新授权成功）")
        }.onFailure { emitFailure(it) }.isSuccess

    // ===== 单账户同步（向导「添加并同步」/ WorkManager / 前台服务共用） =====

    /**
     * 立即同步**单个**账户（向导添加成功后立即拉首封，05 §5.1/§5.2）。
     * 进度走 [UiState.sync]（与 [syncNow] 同一芯片行语义），返回是否成功。
     */
    suspend fun syncAccountNow(accountId: Long): Boolean {
        if (!networkAllowed("单账户同步")) return false
        syncFetchedCount = 0
        syncFoldersDone = 0
        // 协调方 16:37 补充指令：进度条分母 = 账户总夹数快照（添加成功后已落库）；
        // 取失败退半确定条（fetched 文案兜底），不阻断主流程。
        syncFoldersTotal = runCatching {
            CoreRuntime.call { c -> c.listFolders(accountId) }.size
        }.getOrDefault(-1)
        _state.update { it.copy(sync = SyncUiState.Syncing("")) }
        return try {
            val report: SyncReport = CoreRuntime.call { c ->
                c.syncAccount(accountId, progressCallback(accountId))
            }
            _state.update { it.copy(sync = SyncUiState.Success(report.pulledNew, report.flagsUpdated)) }
            DiagLog.add("Sync", "账户 $accountId 同步完成 新邮件 ${report.pulledNew}")
            reloadThreads()
            refreshFoldersIntoState()
            kotlinx.coroutines.delay(1500)
            _state.update { it.copy(sync = SyncUiState.Idle) }
            true
        } catch (e: JmailException) {
            val err = CoreError.from(e)
            _state.update { it.copy(sync = SyncUiState.Failed(err)) }
            DiagLog.add("Sync", "账户 $accountId 同步失败: ${err.detail}")
            false
        } catch (t: Throwable) {
            val err = t.toCoreError()
            _state.update { it.copy(sync = SyncUiState.Failed(err)) }
            DiagLog.add("Sync", "账户 $accountId 同步异常: ${t.javaClass.simpleName}: ${t.message}")
            false
        }
    }

    /** 账户快照（通知/前台服务/诊断用，不改 UiState）。 */
    suspend fun accounts(): List<AccountSummaryRecord> = CoreRuntime.call { it.listAccounts() }

    /** 通知用：该账户收件箱最新会话（深链目标）；无会话返回 null。 */
    suspend fun latestInboxThread(accountId: Long): ThreadSummaryRecord? = runCatching {
        val inbox = CoreRuntime.call { c -> c.listFolders(accountId) }
            .firstOrNull { it.specialUse == SpecialUse.INBOX }
        CoreRuntime.call { c ->
            c.listThreads(accountId, inbox?.id, 0, 1)
        }.firstOrNull()
    }.getOrNull()

    // ===== 附件（P1：阅读页附件条 / 撰写页附件） =====

    /**
     * 读附件字节（core `getAttachmentBytes`：blob 已落盘直读；未落盘联网 FETCH BODY[part] →
     * CTE 解码，**只读语义不落盘**）。失败抛 JmailException（离线时原文明确「需联网」），
     * 由调用方转成用户可见错误——禁止静默吞。
     */
    suspend fun attachmentBytes(messageId: Long, attachmentId: Long): ByteArray =
        CoreRuntime.call { c -> c.getAttachmentBytes(messageId, attachmentId) }

    /** 单封详情（草稿续写预填 / 诊断）。 */
    suspend fun message(messageId: Long): MessageRecord = CoreRuntime.call { c -> c.getMessage(messageId) }

    /**
     * 正文按需补拉（P0：审计发现 get_message_body 门面就绪但 UI 无调用点 →
     * 仅头同步的邮件正文空白）。HeaderOnly 时 core 内部会拉全量并回写，返回补拉后的正文与状态。
     */
    // ===== VIP 授权（VIP 方案 §9.4 Android 项 / §3.6 到期软降级 / §5.2 异常路径）=====
    //
    // 为什么收口在 data 层：① AGENTS 规范 2（UI 只经门面，零协议零 SQL）；
    // ② 「有效账户上限」是设置页 / 抽屉入口 / 向导入口**三处共用**的判据，各页各调一次
    //    core 必然漂移（Windows 侧已吃过「只改向导、左栏仍硬编码」的亏），故这里缓存一份
    //    StateFlow 供三处同读。
    //
    // 线程：全部经 [CoreRuntime.call]（固定 Dispatchers.IO），UI 线程零阻塞。
    // 文案：激活/解除的**逐类错误文案由 core 给**（verify_license 的 message 字段），
    // 这里原样透传，不另编。

    /** 有效账户上限（-1 = 不限）；**null = 尚未取到**（此时不显示任何上限提示）。 */
    private val _accountLimit = MutableStateFlow<Long?>(null)
    val accountLimit: StateFlow<Long?> = _accountLimit

    /**
     * VIP 状态（读 keystore + 验签；无码/码失效/已过期都返回 valid=false，
     * 靠 `expired` 与 `payload` 区分三态）。
     */
    suspend fun vipStatus(): LicenseVerifyResult = CoreRuntime.call { c -> c.proStatusFfi() }

    /**
     * 校验激活码但**不落盘**（「先验后存」；VIP 页当前走 activatePro 一步到位，
     * 本方法留给后续「校验完再确认」的交互与自动化断言）。
     */
    suspend fun verifyLicense(code: String): LicenseVerifyResult =
        CoreRuntime.call { c -> c.verifyLicenseFfi(code) }

    /** 激活 VIP：验签通过才写 keystore；返回 core 的 result（含逐类 message）。 */
    suspend fun activatePro(code: String): LicenseVerifyResult =
        CoreRuntime.call { c -> c.activateProFfi(code) }

    /**
     * 撤销清单同步（S11 §11.5④）：拉 `https://jmail.cn/update/revoke.json` 原文字节
     * 交 core（解析/验签/合并全在 core）。判据（接口标准 §11.3）：
     * - 200 → `applyRevokeManifestFfi` 合并（验签失败/过期/回滚整份丢弃，保留旧表）；
     * - 404 / 网络失败 / **超 5s** → 返回 null，**保留旧表**（撤销是最终一致，非 fail-closed）；
     * - 返回值脱敏：只有 accepted/generation/entries/reasonCode，无清单内容与码本体。
     */
    suspend fun syncRevokeManifest(
        /** 拉取原文（默认=真实 GET revoke.json；单测注入桩，形状与 [CoreRuntime] 同路径返回 String）。 */
        fetch: suspend () -> String = {
            // debug 私网 TLS 例外（2026-12-15 协调方 裁定）：debug 走 DebugTls 变体
            // （core 内限私网/回环）；release 走原方法，BuildConfig.DEBUG 恒 false，
            // R8 静态折叠，字节语义不变。
            CoreRuntime.call { c ->
                if (com.jmail.app.BuildConfig.DEBUG) c.fetchLatestUpdateJsonDebugTls(revokeManifestUrl, true)
                else c.fetchLatestUpdateJson(revokeManifestUrl)
            }
        },
        /** 应用原文（默认=core applyRevokeManifestFfi；单测注入桩，返回真实 uniffi RevokeApplyResult）。 */
        apply: suspend (String) -> RevokeApplyResult = {
            CoreRuntime.call { c -> c.applyRevokeManifestFfi(it.encodeToByteArray()) }
        },
    ): RevokeApplyResult? {
        val body = runCatching {
            kotlinx.coroutines.withTimeout(5_000L) { fetch() }
        }.getOrElse { t ->
            DiagLog.add("VIP", "revoke.json 拉取失败（保留旧表）: ${t.javaClass.simpleName}: ${t.message}")
            return null
        }
        val r = runCatching { apply(body) }.getOrElse { t ->
            DiagLog.add("VIP", "revoke.json 应用异常（保留旧表）: ${t.javaClass.simpleName}: ${t.message}")
            return null
        }
        DiagLog.add("VIP", "revoke.json accepted=${r.accepted} generation=${r.generation} reason=${r.reasonCode}")
        return r
    }

    /** 解除激活（回到免费档；core 侧两个历史 key 一并清）。 */
    suspend fun deactivatePro(): Boolean =
        runCatching { CoreRuntime.call { c -> c.deactivateProFfi() } }
            .onFailure { emitFailure(it) }
            .isSuccess

    /**
     * 刷新有效账户上限（照 Windows `store.refreshVipState()` 的口径）：
     * **启动一次 + 激活/解除后各一次**。读取失败时保留上一次的值——绝不把
     * 「读不到」当成「已达上限」（那会让 VIP 用户被自己的 UI 拦住）。
     */
    suspend fun refreshVipState(): Long? {
        val v = runCatching { CoreRuntime.call { c -> c.effectiveAccountLimitFfi() } }
            .onFailure { DiagLog.add("VIP", "有效账户上限读取失败: ${it.javaClass.simpleName}") }
            .getOrNull()
        if (v != null) _accountLimit.value = v
        return v
    }

    suspend fun messageBody(messageId: Long): SanitizedBody? =
        runCatching { CoreRuntime.call { c -> c.getMessageBody(messageId) } }
            .onFailure { emitFailure(it) }
            .getOrNull()

    /** 文件夹内邮件（导出 .eml 取 id 用；头部级投影，正文不随列表出）。 */
    suspend fun messagesInFolder(folderId: Long, limit: Long = 200): List<MessageRecord> =
        runCatching { CoreRuntime.call { c -> c.listMessages(folderId, 0, limit) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    // ===== 规则（listRules/createRule/deleteRule/setRuleEnabled；相关改进 零 UI 补齐） =====
    //
    // 为什么必须有 UI：core 侧规则引擎（jmail-rules）早已落地并被同步管线调用，但三端只有
    // Windows 有规则界面 —— Android 用户既看不到"哪条规则在动我的邮件"，也无法关掉一条
    // 误伤规则，属于"能力存在但不可达"的功能缺口。

    /** 规则清单（accountId = null → 全局规则；core 侧按 priority 升序）。 */
    suspend fun listRules(accountId: Long?): List<RuleRecord> =
        runCatching { CoreRuntime.call { c -> c.listRules(accountId) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    suspend fun createRule(input: RuleInput): RuleRecord? =
        runCatching { CoreRuntime.call { c -> c.createRule(input) } }
            .onFailure { emitFailure(it) }
            .getOrNull()

    suspend fun deleteRule(ruleId: Long): Boolean =
        runCatching { CoreRuntime.call { c -> c.deleteRule(ruleId) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    suspend fun setRuleEnabled(ruleId: Long, enabled: Boolean): Boolean =
        runCatching { CoreRuntime.call { c -> c.setRuleEnabled(ruleId, enabled) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    // ===== 发件身份 CRUD（listIdentities/upsertIdentity/deleteIdentity；相关改进 ①） =====

    /** 新建或更新身份（`input.id = null` → 新建；返回 null = core 报错）。 */
    suspend fun upsertIdentity(input: IdentityInput): IdentityRecord? =
        runCatching { CoreRuntime.call { c -> c.upsertIdentity(input) } }
            .onFailure { emitFailure(it) }
            .getOrNull()

    suspend fun deleteIdentity(identityId: Long): Boolean =
        runCatching { CoreRuntime.call { c -> c.deleteIdentity(identityId) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    // ===== 发件箱 / 草稿箱（设置子页：outbox / drafts） =====

    /** 发件队列全账户聚合（入队序 = id 升序；state ∈ queued/retrying/failed/sent）。 */
    suspend fun outboxItems(): List<OutboxRecord> {
        val accs = runCatching { accounts() }.getOrDefault(emptyList())
        val items = ArrayList<OutboxRecord>()
        for (acc in accs) {
            val page = runCatching { CoreRuntime.call { c -> c.listOutbox(acc.id, 0, 100) } }
                .onFailure { emitFailure(it) }
                .getOrDefault(emptyList())
            items += page
        }
        return items.sortedBy { it.id }
    }

    /** 处理发件队列（全部账户，单次上限 10 封）。返回成功投递数。 */
    suspend fun processOutboxNow(): Long {
        if (!networkAllowed("处理发件队列")) return 0L
        val accs = runCatching { accounts() }.getOrDefault(emptyList())
        var sent = 0L
        for (acc in accs) {
            sent += runCatching { CoreRuntime.call { c -> c.processOutbox(acc.id, 10) } }
                .onFailure { emitFailure(it) }
                .getOrDefault(0L)
        }
        if (sent > 0) _events.emit(UiEvent.Notice(R.string.outbox_sent_toast, "$sent"))
        // 相关改进 ②：`send_failed` 渠道原先**没有任何生产者**（渠道建了却不发）。
        // 处理队列后按真实结果产出：失败项计数 + 最后一条错误原文 → 系统通知（可点进发件箱）。
        notifySendFailures()
        return sent
    }

    /**
     * 发件失败通知产出（真实数据源 = core `listOutbox` 的 `failed` 态）。
     * 频道为 DEFAULT 级：不打断正在做的事，但能看见（05 §6 send_failed 口径）。
     */
    private suspend fun notifySendFailures() {
        val ctx = appContext ?: return
        val failed = runCatching { outboxItems().filter { it.state == "failed" } }.getOrDefault(emptyList())
        if (failed.isEmpty()) return
        val detail = failed.lastOrNull()?.lastError?.takeIf { it.isNotBlank() }
            ?: ctx.getString(R.string.outbox_state_failed)
        runCatching { NotifyHelper.sendFailed(ctx, failed.size.toLong(), detail) }
            .onFailure { DiagLog.add("Notify", "发件失败通知下发失败 ${it.javaClass.simpleName}") }
    }

    /** 失败重投（core retryOutboxItem：failed → queued）。 */
    suspend fun retryOutbox(outboxId: Long): Boolean =
        runCatching { CoreRuntime.call { c -> c.retryOutboxItem(outboxId) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    /** 撤回排队项（core cancelOutboxItem：queued/retrying → failed「用户取消」）。 */
    suspend fun cancelOutbox(outboxId: Long): Boolean =
        runCatching { CoreRuntime.call { c -> c.cancelOutboxItem(outboxId) } }
            .onSuccess { _events.emit(UiEvent.Notice(R.string.outbox_cancelled_toast)) }
            .onFailure { emitFailure(it) }
            .isSuccess

    // ===== 草稿表（相关改进：数据源从「IMAP DRAFTS 会话」纠偏为 core drafts 表）=====
    //
    // 旧的 `draftThreads()`（读 IMAP DRAFTS 文件夹会话投影）已**删除**而不是留着标记废弃：
    // 它读错了数据源且有调用方就会被again误用，删掉是唯一的"防回退"手段。

    /**
     * 草稿清单（跨账户聚合，`updatedAt` 降序）。
     *
     * **为什么换数据源**：草稿是「我自己还没写完的信」，产生它的只有本机撰写页
     * （`saveDraft` → drafts 表），而旧实现读的是 **IMAP 服务器 DRAFTS 文件夹的会话投影** ——
     * 那条链路要么空（本机草稿从未 APPEND 到服务器）、要么与本地草稿重复，
     * 且删除一份本地草稿对服务器会话毫无影响。现改为 core `list_drafts` 门面。
     *
     * 绑定未再生时（[DraftBridge.available] = false）返回空清单 + 诊断留痕，
     * 由 UI 显示「草稿去重待绑定再生」的说明（不静默空白）。
     */
    suspend fun listDrafts(): List<DraftItem> {
        val accs = runCatching { accounts() }.getOrDefault(emptyList())
        val out = ArrayList<DraftItem>()
        var supported = true
        for (acc in accs) {
            val rows = CoreRuntime.call { core ->
                DraftBridge.listDrafts(core, acc.id)
            }
            if (rows == null) {
                supported = false
                break
            }
            out += rows.map { DraftBridge.toDraftItem(it) }
        }
        if (!supported) {
            DiagLog.add("Drafts", "草稿门面 listDrafts 绑定待再生 → 草稿箱暂空（建议删除 DraftBridge 改直连）")
            return emptyList()
        }
        return out.sortedByDescending { it.updatedAt }
    }

    /** 草稿门面绑定是否就绪（UI 决定是否显示「待再生」说明行）。 */
    suspend fun draftsSupported(): Boolean = runCatching {
        CoreRuntime.call { core -> DraftBridge.available(core) }
    }.getOrDefault(false)

    /** `updateDraft` 是否可用（草稿去重能力；缺失时 ComposeScreen 只跳过不 INSERT）。 */
    suspend fun draftUpdateSupported(): Boolean = runCatching {
        CoreRuntime.call { core -> DraftBridge.updateAvailable(core) }
    }.getOrDefault(false)

    /** 按 id 续写草稿（core 无 get_draft 门面：从清单里挑，草稿量级很小，O(n) 可接受）。 */
    suspend fun draftById(draftId: Long): DraftItem? =
        listDrafts().firstOrNull { it.id == draftId }

    /** 删除草稿（core `delete_draft` 幂等：不存在也返回成功）。 */
    suspend fun deleteDraft(draftId: Long): Boolean = runCatching {
        CoreRuntime.call { core -> DraftBridge.deleteDraft(core, draftId) }
    }.onFailure { emitFailure(it) }.getOrDefault(false)

    /**
     * 续写草稿（core `update_draft`：覆盖 subject/正文/to/cc/bcc/scheduled/encrypt，
     * 保留 account_id/identity_id/created_at）。返回 false = 绑定未就绪或 core 报错。
     */
    suspend fun updateDraft(draftId: Long, compose: ComposeInput): Boolean = runCatching {
        CoreRuntime.call { core -> DraftBridge.updateDraft(core, draftId, compose) != null }
    }.onFailure { emitFailure(it) }.getOrDefault(false)

    /**
     * 单张远程图片取字节（core `fetch_remote_image`：reqwest 无 cookie jar、UA
     * `Jmail/1.0 (+https://jmail.cn)`、10MB/15s、重定向 ≤3）。
     *
     * 为什么必须经 core：07 §13 图片代理是 core 的能力；UI 自建 HTTP 客户端会变成
     * 第二条协议栈（AGENTS 规范 2），且会把 WebView 的 cookie/Referer 语义带进图片请求。
     */
    suspend fun fetchRemoteImage(url: String): ByteArray? {
        // 取图 = 出站请求（追踪像素回连面），同样受隐私门禁约束
        if (!PrivacyState.accepted()) {
            DiagLog.add("Image", "隐私未同意 → 不取图: $url")
            return null
        }
        return runCatching {
            CoreRuntime.call { c -> c.fetchRemoteImage(url) }
        }.onFailure { e ->
            // 取图失败属常态（离线/超时/发件方图已删）：只记诊断，不弹错误打断阅读
            DiagLog.add("Image", "取图失败 ${e.javaClass.simpleName}: $url")
        }.getOrNull()
    }

    // ===== 发件身份（撰写页 listIdentities；core 已导出） =====

    /** 账户身份清单（默认身份优先）；空列表 = 该账户只有 core 内部默认身份（发送时 identityId=null）。 */
    suspend fun identities(accountId: Long): List<IdentityRecord> =
        runCatching { CoreRuntime.call { it.listIdentities(accountId) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    // ===== 标签（listLabels/createLabel/deleteLabel/setMessageLabels/messageLabels/listMessagesByLabel） =====

    suspend fun labels(accountId: Long): List<LabelRecord> =
        runCatching { CoreRuntime.call { it.listLabels(accountId) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    suspend fun createLabel(accountId: Long, name: String, color: String? = null): LabelRecord? =
        runCatching { CoreRuntime.call { it.createLabel(accountId, name, color) } }
            .onFailure { emitFailure(it) }
            .getOrNull()

    suspend fun deleteLabel(labelId: Long): Long =
        runCatching { CoreRuntime.call { it.deleteLabel(labelId) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(0L)

    suspend fun messageLabelIds(messageId: Long): List<Long> =
        runCatching { CoreRuntime.call { it.messageLabels(messageId) } }.getOrDefault(emptyList())

    /** 整封替换标签集（返回受影响数）。 */
    suspend fun setMessageLabels(messageId: Long, labelIds: List<Long>): Long =
        runCatching { CoreRuntime.call { it.setMessageLabels(messageId, labelIds) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(0L)

    /**
     * 会话级打标签：对会话内**每封**邮件应用同一标签集（core 标签语义在 message 级，
     * 无 thread 级 API；批量走逐封，与会话为 UI 单位的口径一致）。
     */
    suspend fun setThreadLabels(threadId: Long, labelIds: List<Long>): Int {
        var changed = 0
        for (m in threadMessagesFor(threadId)) {
            changed += setMessageLabels(m.id, labelIds).toInt()
        }
        if (changed > 0) reloadThreads()
        return changed
    }

    /** 会话内各封的标签并集（标签多选对话框的初始勾选）。 */
    suspend fun threadLabelIds(threadId: Long): List<Long> =
        threadMessagesFor(threadId).flatMap { messageLabelIds(it.id) }.distinct()

    /** 按标签列邮件（标签页内容；MessageRecord 无 threadId，故列表只读展示）。 */
    suspend fun messagesByLabel(labelId: Long, limit: Long = 100): List<MessageRecord> =
        runCatching { CoreRuntime.call { it.listMessagesByLabel(labelId, 0, limit) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    // ===== 稍后处理（snoozeThread/unsnoozeThread/listSnoozed） =====

    suspend fun snoozeThread(threadId: Long, until: Long): Boolean =
        runCatching {
            CoreRuntime.call { it.snoozeThread(threadId, until) }
            reloadThreads()
        }.onFailure { emitFailure(it) }.isSuccess

    suspend fun unsnoozeThread(threadId: Long): Boolean =
        runCatching {
            CoreRuntime.call { it.unsnoozeThread(threadId) }
            reloadThreads()
        }.onFailure { emitFailure(it) }.isSuccess

    suspend fun snoozedThreads(): List<SnoozeRecord> =
        runCatching { CoreRuntime.call { it.listSnoozed() } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    // ===== 定时发送（scheduleSend/cancelScheduled/listScheduled） =====

    /** 定时发送：`scheduledAt` = UTC epoch ms，core 只入队，到点由 processOutbox 投递。 */
    suspend fun scheduleMail(compose: ComposeInput, scheduledAt: Long): SendReceipt =
        CoreRuntime.call { it.scheduleSend(compose, scheduledAt) }

    suspend fun scheduledMails(): List<ScheduledRecord> =
        runCatching { CoreRuntime.call { it.listScheduled() } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    /** 取消定时（键 = 排队行 rowid，即 [ScheduledRecord.outboxId]）。 */
    suspend fun cancelScheduled(outboxId: Long): Boolean =
        runCatching { CoreRuntime.call { it.cancelScheduled(outboxId) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    // ===== 冲突（listConflicts/resolveConflict） =====

    suspend fun conflicts(limit: Long = 50): List<ConflictRecord> =
        runCatching { CoreRuntime.call { it.listConflicts(0, limit) } }
            .onFailure { emitFailure(it) }
            .getOrDefault(emptyList())

    suspend fun resolveConflict(opId: Long, keep: KeepSide): Boolean =
        runCatching { CoreRuntime.call { it.resolveConflict(opId, keep) } }
            .onFailure { emitFailure(it) }
            .isSuccess

    // ===== 备份 / 恢复 / 导出（core 写私有路径；SAF 搬运在 StorageBridge） =====

    /** 备份库到 `dirPath`（core 自建 zip），返回备份包绝对路径。 */
    suspend fun backupTo(dirPath: String): String =
        CoreRuntime.call { it.backup(dirPath, null) }

    /** 从备份 zip 恢复（core 内事务 + 失败回滚，见 [RestoreReport.rolledBack]）。 */
    suspend fun restoreFrom(zipPath: String): RestoreReport =
        CoreRuntime.call { it.restore(zipPath, null) }

    /** 导出文件夹为 mbox（返回写入字节数）。 */
    suspend fun exportMbox(folderId: Long, path: String): Long =
        CoreRuntime.call { it.exportMbox(folderId, path) }

    /** 导出若干封为 .eml（返回落地文件路径列表）。 */
    suspend fun exportEml(messageIds: List<Long>, dirPath: String): List<String> =
        CoreRuntime.call { it.exportEml(messageIds, dirPath) }

    // ===== 实时通道（IDLE；core 自管连接与重连，无回调参数） =====

    /** 开启 IDLE 通道（真实 IMAP 长连接 = 联网，须过隐私门禁）。 */
    suspend fun startIdle(accountId: Long): Boolean {
        if (!networkAllowed("实时收信")) return false
        return CoreRuntime.call { it.startIdle(accountId) }
    }

    suspend fun stopIdle(accountId: Long): Boolean =
        CoreRuntime.call { it.stopIdle(accountId) }

    suspend fun isIdleRunning(accountId: Long): Boolean =
        CoreRuntime.call { it.isIdleRunning(accountId) }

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
