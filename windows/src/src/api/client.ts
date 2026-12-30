// Tauri invoke / event 封装（唯一 IPC 出口；前端零协议零 SQL，规范 2）。
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import type { MailAlertOpenPayload, MailAlertPayload } from "../mailAlert";
import type {
  AccountConfigDto,
  AccountIndexEntry,
  AppInfo,
  LicenseVerifyResult,
  AttachmentDto,
  ComposeDto,
  ConnTestInput,
  ConnTestResult,
  ConflictRecord,
  DeviceRecord,
  DeviceRegisterReport,
  FolderDto,
  FolderStats,
  ImageFetchedDto,
  ImportEmlFile,
  ImportResult,
  MessageView,
  MoveBatchResult,
  WinMoveAccepted,
  WinMoveAsyncEvent,
  WinMoveBatchStatus,
  CrossAccountCopyResult,
  OutboxItemDto,
  PgpKeyImported,
  PgpKeyRecord,
  PgpKeypairGenerated,
  RuleInput,
  RuleRecord,
  SendReceiptDto,
  SyncEventDto,
  SyncReportDto,
  ThreadSummaryDto,
} from "./types";
export const api = {
  // 2026-12-13 父级边界收口（协调方 裁定）：父级只做能力探测——只读 proStatus / 有效账户上限。
  // 2026-12-14 项目负责人 例外通道授权直接改：设置→高级→VIP 卡片内恢复**激活码输入认证**
  // （入口=直接在卡片输入，不再要求走账户向导）。以下三个方法**只复用壳侧既有 command**
  // （commands.rs activate_pro_cmd / deactivate_pro_cmd / core FFI 离线验签），不新增协议面。
  verifyLicense: (code: string): Promise<LicenseVerifyResult> =>
    invoke("verify_license_cmd", { code }),
  activatePro: (code: string): Promise<LicenseVerifyResult> =>
    invoke("activate_pro_cmd", { code }),
  deactivatePro: (): Promise<void> => invoke("deactivate_pro_cmd"),
  proStatus: (): Promise<LicenseVerifyResult> => invoke("pro_status_cmd"),
  effectiveAccountLimit: (): Promise<number> => invoke("effective_account_limit_cmd"),

  // 匿名设备统计（相关改进 · 0.8.22）：设置页开关两原语（core stats 直通）
  statsEnabled: (): Promise<boolean> => invoke("stats_enabled_cmd"),
  statsSetEnabled: (enabled: boolean): Promise<void> =>
    invoke("stats_set_enabled_cmd", { enabled }),

  appInfo: (): Promise<AppInfo> => invoke("app_info"),
  listAccounts: (): Promise<AccountIndexEntry[]> => invoke("list_accounts"),
  testConnection: (input: ConnTestInput): Promise<ConnTestResult> =>
    invoke("test_connection", { input }),
  /** 开发阶段 相关改进①：删除账号（软删 purge=false 可恢复；返回模式与 blob 清理数） */
  deleteAccount: (accountId: number, purge: boolean): Promise<{ mode: string; blobFilesRemoved: number }> =>
    invoke("delete_account", { accountId, purge }),
  /** 开发阶段 相关改进①：重新授权（新凭据 test_connection 分探 → 成功覆盖 KeyStore） */
  updateAccountSecret: (accountId: number, newSecret: string): Promise<void> =>
    invoke("update_account_secret", { accountId, newSecret }),
  addAccount: (cfg: AccountConfigDto, secret: string): Promise<number> =>
    invoke("add_account", { cfg, secret }),
  syncAccount: (accountId: number): Promise<SyncReportDto> =>
    invoke("sync_account", { accountId }),
  listFolders: (accountId: number): Promise<FolderDto[]> => invoke("list_folders", { accountId }),
  /** 开发阶段①：各文件夹未读数投影（JSON 字符串直通；Sidebar 徽章数据面） */
  folderUnreadCounts: (accountId: number): Promise<string> =>
    invoke("folder_unread_counts", { accountId }),
  /** 开发阶段 相关改进：会话列表（folderId null = 账号全量；Some = 仅含该文件夹邮件的会话） */
  listThreads: (
    accountId: number,
    folderId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> =>
    invoke("list_threads", { accountId, folderId, offset, limit }),
  listMessages: (folderId: number, offset: number, limit: number) =>
    invoke("list_messages", { folderId, offset, limit }),
  getMessage: (messageId: number): Promise<MessageView> => invoke("get_message", { messageId }),
  setMessageFlags: (messageId: number, flags: number): Promise<void> =>
    invoke("set_message_flags", { messageId, flags }),
  uiConfigGet: (): Promise<string> => invoke("ui_config_get"),
  uiConfigSet: (json: string): Promise<void> => invoke("ui_config_set", { json }),
  /** 2026-12-17 项目负责人：关闭对话框选「最小化到托盘」——保存窗口状态后隐藏主窗 */
  minimizeMainToTray: (): Promise<void> => invoke("minimize_main_to_tray"),
  /** 2026-12-17 项目负责人：关闭对话框选「完全关闭」——复用托盘退出流程（app.exit(0)） */
  quitFromCloseDialog: (): Promise<void> => invoke("quit_from_close_dialog"),
  /** 2026-12-17 项目负责人：新邮件通知点击——聚焦主窗（show + unminimize + set_focus） */
  focusMainWindow: (): Promise<void> => invoke("focus_main_window"),
  // 开发阶段（相关改进）：网络 Tab 代理三按钮数据面（持久化 data\proxy.json 归门面）
  proxyConfigGet: (): Promise<string> => invoke("proxy_config_get"),
  proxyConfigSet: (
    mode: string,
    kind: string,
    host: string,
    port: number,
    username: string | null,
    password: string | null,
  ): Promise<string> =>
    invoke("proxy_config_set", { mode, kind, host, port, username, password }),
  proxyStatus: (): Promise<string> => invoke("proxy_status"),
  proxyConfigTest: (): Promise<string> => invoke("proxy_config_test"),
  searchThreads: (
    query: string,
    accountId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> =>
    invoke("search_threads", { query, accountId, offset, limit }),
  saveDraft: (compose: ComposeDto): Promise<number> => invoke("save_draft", { compose }),
  sendMail: (compose: ComposeDto): Promise<SendReceiptDto> => invoke("send_mail", { compose }),
  processOutbox: (accountId: number, maxItems: number): Promise<number> =>
    invoke("process_outbox", { accountId, maxItems }),
  openExternal: (url: string): Promise<void> => invoke("open_external", { url }),
  /** 相关改进：保存对话框（默认下载目录+文件名；取消 = null） */
  attachmentSavePath: (filename: string): Promise<string | null> =>
    invoke("attachment_save_path", { filename }),
  /** 相关改进：按需下载（blob 直读或联网 FETCH BODY[part]；返回落盘路径+SHA256） */
  downloadAttachment: (messageId: number, attachmentId: number, savePath: string) =>
    invoke<{ savedPath: string; size: number; sha256: string }>("download_attachment", {
      messageId,
      attachmentId,
      savePath,
    }),
  /** 相关改进：存量邮件附件清单懒式补提取（联网；离线明确报错） */
  refreshAttachments: (messageId: number): Promise<AttachmentDto[]> =>
    invoke("refresh_attachments", { messageId }),
  /** 开发阶段 相关改进：目录选择对话框（批量下载一次选目录；取消 = null） */
  pickDirectory: (): Promise<string | null> => invoke("directory_pick_path"),
  /** 开发阶段 相关改进：重名自动加序号（dir/filename → 唯一完整路径） */
  resolveUniquePath: (dir: string, filename: string): Promise<string> =>
    invoke("resolve_unique_path", { dir, filename }),
  /** 开发阶段 相关改进：会话总数（列表分页条「共 Z 条」；开发阶段 folder 过滤同步） */
  listThreadsCount: (accountId: number, folderId: number | null): Promise<number> =>
    invoke("list_threads_count", { accountId, folderId }),
  /** 开发阶段 相关改进：搜索命中会话数（搜索分页条） */
  searchThreadsCount: (query: string, accountId: number | null): Promise<number> =>
    invoke("search_threads_count", { query, accountId }),
  // 相关改进「会话聚合开关」off 态：逐封平铺（行身份 = message.id）
  listThreadsFlat: (
    accountId: number,
    folderId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> =>
    invoke("list_threads_flat", { accountId, folderId, offset, limit }),
  listThreadsFlatCount: (accountId: number, folderId: number | null): Promise<number> =>
    invoke("list_threads_flat_count", { accountId, folderId }),
  searchThreadsFlat: (
    query: string,
    accountId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> =>
    invoke("search_threads_flat", { query, accountId, offset, limit }),
  searchThreadsFlatCount: (query: string, accountId: number | null): Promise<number> =>
    invoke("search_threads_flat_count", { query, accountId }),
  /** 开发阶段 相关改进：新建文件夹（远端 CREATE → 本地落库） */
  createFolder: (accountId: number, parentFolderId: number | null, displayName: string) =>
    invoke<FolderDto>("create_folder", { accountId, parentFolderId, displayName }),
  /** 开发阶段 相关改进：重命名（保护夹只改显示名；远端 RENAME） */
  renameFolder: (folderId: number, displayName: string): Promise<void> =>
    invoke("rename_folder", { folderId, displayName }),
  /** 开发阶段 相关改进：删除文件夹（远端 DELETE → 本地级联；返回删除子树 id） */
  deleteFolder: (folderId: number): Promise<number[]> => invoke("delete_folder", { folderId }),
  /** 开发阶段 相关改进：文件夹全部已读（本地批量 + sync_op；返回受影响行数） */
  markFolderRead: (folderId: number): Promise<number> => invoke("mark_folder_read", { folderId }),
  /** 开发阶段 相关改进：邮件统计（账号聚合 + 文件夹表格） */
  folderStats: (accountId: number): Promise<FolderStats> => invoke("folder_stats", { accountId }),
  /** 开发阶段 相关改进：导入 .eml（INBOX 入库；返回 {imported, failed[]}） */
  importEmls: (accountId: number, files: ImportEmlFile[]): Promise<ImportResult> =>
    invoke("import_emls", { accountId, files }),
  /** 开发阶段 相关改进：special_use 映射编辑（None = 清除绑定；开发阶段 相关改进 displayName 联动中文落库） */
  setFolderMapping: (folderId: number, specialUse: string | null, displayName?: string): Promise<void> =>
    invoke("set_folder_mapping", { folderId, specialUse, displayName }),
  /** 开发阶段 相关改进：.eml 文件多选对话框（壳侧读取+base64；取消 = []） */
  pickEmlFiles: (): Promise<{ name: string; rawB64: string }[]> =>
    invoke("pick_eml_files"),
  /** 开发阶段 相关改进：撰写附件多选对话框（任意文件；壳侧读取+base64；取消 = []） */
  pickAttachmentFiles: (): Promise<{ name: string; rawB64: string }[]> =>
    invoke("pick_attachment_files"),
  /** 开发阶段 相关改进③：读原邮件附件字节（回复/转发「带原邮件附件」；b64 返回） */
  getAttachmentBytes: (messageId: number, attachmentId: number): Promise<string> =>
    invoke("get_attachment_bytes", { messageId, attachmentId }),
  /** 开发阶段 相关改进⑤：文件夹全部未读（下级自定义夹右键项；返回受影响行数） */
  markFolderUnread: (folderId: number): Promise<number> =>
    invoke("mark_folder_unread", { folderId }),
  /** 开发阶段 相关改进：收取全部/单账号顺序编排（进度子窗 + sync-all-state 事件流） */
  syncAllSequential: (accountIds: number[]): Promise<void> =>
    invoke("sync_all_sequential", { accountIds }),
  /** 开发阶段 相关改进：取消当前账号同步（安全终止，保留已拉取数据） */
  cancelSync: (accountId: number): Promise<boolean> =>
    invoke("cancel_sync_cmd", { accountId }),
  /** 开发阶段 相关改进：隐藏进度子窗（后台编排继续） */
  hideSyncWindow: (): Promise<void> => invoke("hide_sync_window"),
  /** 开发阶段 相关改进：主窗就绪上报（关 splash + show 主窗） */
  mainWindowReady: (): Promise<void> => invoke("main_window_ready"),
  /** 开发阶段 相关改进：检查更新（latest.json 拉取 + guard 语义比较；无新版 = null）。
   * 开发阶段 设计决策：新增 forced/minVersion——forced=true 低于强更线，升级动线不可关闭。 */
  checkUpdate: (): Promise<
    { version: string; notes: string; url: string; forced: boolean; minVersion: string } | null
  > => invoke("check_update"),
  /** 开发阶段 设计决策：完整升级动线（验签→下载→校验→rename-swap→重启）。
   * 进度/结果走 update-progress / update-result 事件；Promise 拒绝 = "PHASE|message"。 */
  performUpdate: (): Promise<void> => invoke("perform_update"),
  /** 开发阶段 开发阶段#3：发件队列总数（outbox 页分页条「共 Z 条」） */
  listOutboxCount: (accountId: number): Promise<number> =>
    invoke("list_outbox_count", { accountId }),
  /** 开发阶段 开发阶段#3：outbox 分页列表 */
  listOutbox: (accountId: number, offset: number, limit: number): Promise<OutboxItemDto[]> =>
    invoke("list_outbox", { accountId, offset, limit }),
  /** 开发阶段 开发阶段#3：单条重试（queued/retrying → 立即 attempt 一轮） */
  retryOutboxItem: (outboxId: number): Promise<SendReceiptDto> =>
    invoke("retry_outbox_item", { outboxId }),
  /** 开发阶段 开发阶段#3：单条取消（queued/retrying → failed 用户取消） */
  cancelOutboxItem: (outboxId: number): Promise<void> =>
    invoke("cancel_outbox_item", { outboxId }),
  /** 开发阶段 开发阶段#2：当前凭据模式（windows-dpapi / portable-master-password / ephemeral） */
  masterPasswordMode: (): Promise<string> => invoke("master_password_mode"),
  /** 开发阶段 开发阶段#2：设置便携主密码（DPAPI → portable；重启后解锁窗生效） */
  masterPasswordSet: (newPassword: string): Promise<void> =>
    invoke("master_password_set", { newPassword }),
  /** 开发阶段 开发阶段#2：修改便携主密码（旧密码验证 → 重包装） */
  masterPasswordChange: (oldPassword: string, newPassword: string): Promise<void> =>
    invoke("master_password_change", { oldPassword, newPassword }),
  /** 开发阶段 开发阶段#2：切回安装模式（portable → DPAPI；重启生效） */
  masterPasswordRemove: (password: string): Promise<void> =>
    invoke("master_password_remove", { password }),
  /** 开发阶段 开发阶段#4：远程图片代理拉取（无 cookie/10MB/15s；落 img-cache 后返回 hash） */
  fetchRemoteImage: (url: string): Promise<ImageFetchedDto> =>
    invoke("fetch_remote_image", { url }),
  /** 开发阶段 相关改进：转移邮件（远端 COPY+\Deleted+CLOSE → 本地迁移）
   *  2026-12-27：保留旧命令兼容；前端同账号移动统一走 moveMessagesLocalFirst。 */
  moveMessage: (messageId: number, targetFolderId: number): Promise<void> =>
    invoke("move_message", { messageId, targetFolderId }),
  /** Windows 0.8.21（相关改进）：批量转移邮件（单次 IPC；已同步目标夹共享一次 IMAP 会话）
   *  2026-12-27：保留旧命令兼容；前端同账号移动统一走 moveMessagesLocalFirst。 */
  moveMessages: (messageIds: number[], targetFolderId: number): Promise<MoveBatchResult> =>
    invoke("move_messages", { messageIds, targetFolderId }),
  /** 2026-12-27 相关改进：本地先行移动（本地事务先提交并立即返回；后台 IMAP 失败发事件并回滚） */
  moveMessagesLocalFirst: (input: {
    messageIds: number[];
    targetFolderId: number;
    requestId?: string;
  }): Promise<WinMoveAccepted> => invoke("move_messages_local_first", input),
  /** 2026-12-27 相关改进：异步移动批次状态查询（审计/日志/重试） */
  moveMessagesLocalFirstStatus: (batchId: string): Promise<WinMoveBatchStatus | null> =>
    invoke("move_messages_local_first_status", { batchId }),
  /** 2026-12-27 相关改进：跨账号复制（IMAP APPEND；源账号零改动） */
  copyMessagesToAccount: (input: {
    messageIds: number[];
    targetFolderId: number;
  }): Promise<CrossAccountCopyResult> => invoke("copy_messages_to_account", input),
  /** 开发阶段 相关改进：复制邮件到目标文件夹（远端 COPY 不删源 + 本地目标夹副本） */
  copyMessage: (messageId: number, targetFolderId: number): Promise<void> =>
    invoke("copy_message", { messageId, targetFolderId }),

  // ── 开发阶段 接线（相关改进 P1①）：定时发送 ─────────────────────────────────────
  /** 定时发送显式用例（等价 sendMail + scheduledAt；到点由 process_outbox 投递） */
  scheduleSend: (compose: ComposeDto, scheduledAt: number): Promise<SendReceiptDto> =>
    invoke("schedule_send", { compose, scheduledAt }),

  // ── 开发阶段 接线（相关改进 P1②）：过滤规则 CRUD（core 门面五用例）───────────────
  /** accountId null = 全局规则 + 各账号规则 */
  rulesList: (accountId: number | null): Promise<RuleRecord[]> =>
    invoke("rules_list", { accountId }),
  rulesCreate: (input: RuleInput): Promise<RuleRecord> =>
    invoke("rules_create", { input }),
  rulesUpdate: (ruleId: number, input: RuleInput): Promise<RuleRecord> =>
    invoke("rules_update", { ruleId, input }),
  rulesDelete: (ruleId: number): Promise<void> => invoke("rules_delete", { ruleId }),
  rulesToggle: (ruleId: number, enabled: boolean): Promise<void> =>
    invoke("rules_toggle", { ruleId, enabled }),

  // ── 开发阶段 接线（相关改进 P3⑦）：OpenPGP 管理 ─────────────────────────────────
  /** 生成密钥对（同步 CPU 密集；secretArmored 仅本次返回，UI 提示导出备份） */
  pgpGenerateKeypair: (
    email: string,
    displayName: string,
    passphrase: string,
  ): Promise<PgpKeypairGenerated> =>
    invoke("pgp_generate_keypair", { email, displayName, passphrase }),
  pgpImportPublicKey: (
    email: string,
    armored: string,
    source: "manual" | "autocrypt",
  ): Promise<PgpKeyImported> => invoke("pgp_import_public_key", { email, armored, source }),
  pgpExportPublicKey: (email: string): Promise<PgpKeyRecord> =>
    invoke("pgp_export_public_key", { email }),
  pgpListKeys: (): Promise<PgpKeyRecord[]> => invoke("pgp_list_keys"),
  pgpDeleteKey: (email: string): Promise<void> => invoke("pgp_delete_key", { email }),

  // ── 开发阶段 接线（相关改进 P3⑨）：Pro 设备绑定 ─────────────────────────────────
  registerDevice: (
    accountId: number,
    deviceId: string,
    deviceName: string,
  ): Promise<DeviceRegisterReport> =>
    invoke("register_device", { accountId, deviceId, deviceName }),
  listDevices: (accountId: number): Promise<DeviceRecord[]> =>
    invoke("list_devices", { accountId }),
  deactivateDevice: (deviceId: string): Promise<void> =>
    invoke("deactivate_device", { deviceId }),

  // ── 开发阶段 接线（相关改进 P3⑧）：Windows Hello ────────────────────────────────
  /** 可用性探测（布尔；WinRT UserConsentVerifier 通道） */
  helloProbe: (): Promise<boolean> => invoke("hello_probe"),
  /** 认证调用 → 通过后由壳侧完成解锁链 */
  helloUnlock: (): Promise<void> => invoke("hello_unlock"),

  // ── 开发阶段：armor 文本文件读写（PGP 公钥/私钥导入导出）─────────────────────
  writeTextFile: (path: string, content: string): Promise<void> =>
    invoke("write_text_file", { path, content }),
  readTextFile: (path: string): Promise<string> => invoke("read_text_file", { path }),

  // ── 开发阶段 任务1：托盘菜单三语切换（Rust 侧原地重建托盘菜单）────────────────
  /** lang = 前端语言值原样透传（"zh" | "zh-TW" | "en"，壳侧归一化） */
  setTrayLanguage: (lang: string): Promise<void> =>
    invoke("set_tray_language", { lang }),

  // ── 2026-12-26：托盘未读态 + 新邮件浮动提醒（设计 §2 固定壳命令）────────────
  /** 只切托盘闪烁状态/tooltip（Rust 原地 set_icon/set_tooltip，不重建托盘） */
  setTrayUnreadState: (unread: boolean, tooltip: string): Promise<void> =>
    invoke("set_tray_unread_state", { unread, tooltip }),
  /** 相关改进：查看/打开/标已读 → 停止托盘闪烁并恢复静态普通图标 */
  trayBlinkAck: (): Promise<void> => invoke("tray_blink_ack"),
  /** 相关改进：新邮件到达 → 清除 paused；壳侧 unread>0 则起闪 */
  trayNotifyNewMail: (): Promise<void> => invoke("tray_notify_new_mail"),
  /** 显示浮动提醒窗（payload 字段 = Rust MailAlertPayload，camelCase） */
  showMailAlertWindow: (payload: MailAlertPayload): Promise<void> =>
    invoke("show_mail_alert_window", { payload }),
  /** 提醒窗加载完成；壳侧补发待显示 payload */
  mailAlertReady: (): Promise<void> => invoke("mail_alert_ready"),
  mailAlertHide: (): Promise<void> => invoke("mail_alert_hide"),
  /** 点击提醒 → 壳侧置前主窗 + emit `mail-alert-open` 到主窗 */
  mailAlertActivate: (target: MailAlertOpenPayload): Promise<void> =>
    invoke("mail_alert_activate", {
      accountId: target.accountId,
      folderId: target.folderId ?? null,
      threadId: target.threadId ?? null,
      messageId: target.messageId ?? null,
    }),
  /** 应用版本（tauri.conf version 单一来源；托盘普通态 tooltip = Jmail v{version}） */
  appVersion: (): Promise<string> => getVersion(),

  // ── 2026-12-13 §2.1-同步-冲突提示：多端同步冲突（列表 / 裁决）──────────────
  /** 冲突操作清单（OpState::Conflict；按 id 升序分页） */
  listConflicts: (offset = 0, limit = 100): Promise<ConflictRecord[]> =>
    invoke("list_conflicts", { offset, limit }),
  /** 冲突裁决：keepLocal=true 保本地（重推本地意图）/ false 保远端（丢弃本地意图） */
  resolveConflict: (opId: number, keepLocal: boolean): Promise<boolean> =>
    invoke("resolve_conflict", { opId, keepLocal }),
};

/** 订阅同步进度事件流（壳侧 EventBridge → `sync-event`） */
export function onSyncEvent(cb: (ev: SyncEventDto) => void): Promise<UnlistenFn> {
  return listen<SyncEventDto>("sync-event", (e) => cb(e.payload));
}

/** 主窗监听 `mail-alert-open`（壳侧 mail_alert_activate → 置前主窗并下发目标） */
export function onMailAlertOpen(cb: (ev: MailAlertOpenPayload) => void): Promise<UnlistenFn> {
  return listen<MailAlertOpenPayload>("mail-alert-open", (e) => cb(e.payload));
}

/** 提醒窗监听 `mail-alert-show`（壳侧 show_mail_alert_window / mail_alert_ready 补发） */
export function onMailAlertShow(cb: (ev: MailAlertPayload) => void): Promise<UnlistenFn> {
  return listen<MailAlertPayload>("mail-alert-show", (e) => cb(e.payload));
}

/** 主窗监听 `mail-alert-hidden`（壳侧 mail_alert_hide 完成后的回执；r6i-7 r5 RCA）：
 *  提醒队列据此事件驱动推进下一批，取代与 hide 竞态的 6300ms 定时推进（定时器保留兜底）。 */
export function onMailAlertHidden(cb: () => void): Promise<UnlistenFn> {
  return listen<null>("mail-alert-hidden", () => cb());
}

/** 2026-12-27 相关改进：后台异步移动失败事件（失败回滚/部分回滚；成功静默）。 */
export function onWinMoveAsyncResult(cb: (ev: WinMoveAsyncEvent) => void): Promise<UnlistenFn> {
  return listen<WinMoveAsyncEvent>("win-move-async-result", (e) => cb(e.payload));
}

/** 相关改进：壳侧导航兜底事件（on_navigation 拦截的外链 → 前端确认框） */
export function onExternalNavBlocked(cb: (url: string) => void): Promise<UnlistenFn> {
  return listen<string>("external-nav-blocked", (e) => cb(e.payload));
}

/** 开发阶段 设计决策：升级进度/终态事件 payload——单一形状定义在 updateLogic.ts（横幅
 * 共享 store 与行为断言脚本共用，避免桩形状失真），此处仅类型再导出。 */
export type { UpdateProgressPayload, UpdateResultPayload } from "../updateLogic";
import type { UpdateProgressPayload, UpdateResultPayload } from "../updateLogic";
export function onUpdateProgress(cb: (ev: UpdateProgressPayload) => void): Promise<UnlistenFn> {
  return listen<UpdateProgressPayload>("update-progress", (e) => cb(e.payload));
}

export function onUpdateResult(cb: (ev: UpdateResultPayload) => void): Promise<UnlistenFn> {
  return listen<UpdateResultPayload>("update-result", (e) => cb(e.payload));
}

/** 错误规整：Rust 侧 String 错误 → 用户可读文案 + 技术详情 */
export function fmtError(e: unknown): { user: string; tech: string } {
  const tech = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  const user = userReadable(tech);
  return { user, tech };
}

function userReadable(tech: string): string {
  const t = tech.toLowerCase();
  if (t.includes("登录失败") || t.includes("auth") || t.includes("535") || t.includes("no")) {
    if (t.includes("登录")) return "登录被服务器拒绝：请检查邮箱地址与授权码/密码是否正确。";
  }
  if (t.includes("超时") || t.includes("timeout")) return "连接超时：请检查服务器地址、端口与网络。";
  if (t.includes("连接") || t.includes("connect") || t.includes("refused"))
    return "无法连接服务器：请检查主机、端口与 SSL 设置。";
  if (t.includes("tls") || t.includes("证书") || t.includes("certificate"))
    return "TLS/证书校验失败（安全策略不可关闭）：确认服务器证书有效。";
  if (t.includes("not found") || t.includes("不存在")) return "目标不存在，可能已被移动或删除。";
  if (t.includes("locked") || t.includes("锁定")) return "凭据库已锁定，请重新解锁。";
  return "操作失败，请稍后重试。";
}
