// 门面 Record 镜像类型（与 src-tauri/src/commands.rs DTO 一一对应，camelCase）。
// 数据契约唯一上游 = jmail-api records.rs；本文件不得引入 UI 专属字段语义。

export type Security = "tls" | "starttls" | "none";
export type SpecialUse =
  | "inbox"
  | "sent"
  | "drafts"
  | "trash"
  | "junk"
  | "archive"
  | "all"
  | "flagged"
  | "important";
export type AuthTypeStr = "password" | "app_password" | "oauth2";
export type ProviderStr = "imap" | "pop3" | "gmail" | "jmap";

export interface AccountConfigDto {
  provider: ProviderStr;
  authType: AuthTypeStr;
  email: string;
  displayName: string | null;
  color: string | null;
  imapHost: string | null;
  imapPort: number | null;
  imapSecurity: Security | null;
  smtpHost: string | null;
  smtpPort: number | null;
  smtpSecurity: Security | null;
  syncWindowDays: number;
}

export interface AccountIndexEntry {
  id: number;
  email: string;
  displayName: string | null;
  color: string | null;
  provider: string;
}

export interface ThreadSummaryDto {
  threadId: number;
  accountId: number;
  lastMessageId: number;
  subject: string | null;
  fromText: string;
  snippet: string;
  lastAt: number;
  unreadCount: number;
  messageCount: number;
  isPinned: boolean;
  isMuted: boolean;
  flags: number;
  /** 最新邮件附件标记（相关改进 曲别针） */
  hasAttachments: boolean;
  /** 相关改进：最新邮件总大小（解码后总字节 = 正文 + 附件；列表项时间下一行展示） */
  totalSize: number;
}

export interface FolderDto {
  id: number;
  accountId: number;
  remoteName: string;
  displayName: string;
  specialUse: SpecialUse | null;
  uidvalidity: number;
  lastUid: number;
  isSynced: boolean;
  /** 开发阶段 相关改进：父文件夹（嵌套树；null = 顶层） */
  parentId: number | null;
  /** 开发阶段 相关改进：默认五文件夹保护（不可删/不可改远端名） */
  isProtected: boolean;
  /** 相关改进：LIST 分隔符（null = NIL 无层级） */
  delimiter: string | null;
  /** 相关改进：false = \Noselect/虚拟容器（不可选，仅作容器） */
  isSelectable: boolean;
  /** 相关改进：\Noinferiors（不得再有子文件夹） */
  isNoInferiors: boolean;
}

/** 开发阶段 相关改进：邮件统计行（各文件夹） */
export interface FolderStatRow {
  folderId: number;
  name: string;
  messages: number;
  bytes: number;
}

export interface FolderStats {
  accountId: number;
  totalMessages: number;
  totalBytes: number;
  folders: FolderStatRow[];
}

export interface ImportEmlFile {
  name: string;
  /** 原始字节 base64（FileReader → b64） */
  rawB64: string;
}

export interface ImportResult {
  imported: number;
  failed: string[];
}

export interface AttachmentDto {
  /** attachment 表 rowid（download_attachment 定位用） */
  id: number;
  filename: string;
  mimeType: string;
  size: number;
  contentId: string | null;
  isInline: boolean;
}

/** 反钓鱼风险位（core jmail_mail::risk 镜像——位值唯一上游：
 *  core/crates/jmail-mail/src/lib.rs:16 `pub mod risk`；禁自造/改位值）。 */
export const RiskFlags = {
  /** 显示名/域名仿冒（Punycode、同形字、编辑距离） */
  SPOOFED_DISPLAY: 1 << 0,
  /** Reply-To 与 From 域不一致 */
  REPLYTO_MISMATCH: 1 << 1,
  /** Authentication-Results 存在失败（SPF/DKIM/DMARC） */
  AUTH_RESULTS_FAIL: 1 << 2,
  /** 链接文本与 URL 不一致 */
  LINK_TEXT_MISMATCH: 1 << 3,
  /** 危险附件类型 */
  DANGEROUS_ATTACHMENT: 1 << 4,
} as const;

/** 链接投影行（相关改进：url 真实地址 / text 锚文本 / risky 显示与实际不一致） */
export interface LinkItem {
  url: string;
  text: string;
  risky: boolean;
}

export interface MessageDto {
  id: number;
  accountId: number;
  folderId: number;
  uid: number;
  messageIdHeader: string;
  subject: string | null;
  fromText: string;
  recipients: string;
  snippet: string;
  bodyText: string;
  flags: number;
  hasAttachments: boolean;
  fetchState: string;
  sentAt: number | null;
  receivedAt: number;
  orphaned: boolean;
  riskFlags: number;
  /** 开发阶段 相关改进③：PGP 阅读三态（core 自动解密/签名核验投影） */
  isEncrypted: boolean;
  pgpSignatureState: string | null;
  pgpLocked: boolean;
  /** 相关改进：邮件总大小（解码后总字节 = 正文 + 附件；阅读窗原文按钮左侧/附件标题右侧口径） */
  totalSize: number;
  attachments: AttachmentDto[];
}

export interface MessageView {
  record: MessageDto;
  /** 纯文本形态安全 HTML（默认视图，相关改进 评审细化） */
  plainHtml: string;
  /** 净化 HTML（仅 HTML 邮件存在；确认「显示 HTML」后使用） */
  safeHtml: string | null;
  links: LinkItem[];
}

export interface SendReceiptDto {
  outboxId: number;
  /** queued = 已定时入队（开发阶段 相关改进 P1①；到点由 process_outbox 投递） */
  state: "queued" | "sent" | "retrying" | "failed";
  messageRowId: number;
  detail: string;
}

/** 开发阶段 开发阶段#3：发件队列项（core OutboxRecord 镜像；跨重启完整态） */
export interface OutboxItemDto {
  id: number;
  accountId: number;
  state: "queued" | "sending" | "sent" | "failed" | "retrying";
  attempts: number;
  lastError: string | null;
  nextRetryAt: number | null;
  scheduledAt: number | null;
  sentMessageId: number | null;
  recipients: string[];
}

/** 开发阶段 开发阶段#4：远程图片拉取回执（hash = sha256(url) hex；jmail-img:// 缓存键） */
export interface ImageFetchedDto {
  hash: string;
  size: number;
}

export interface SyncEventDto {
  accountId: number;
  kind: string;
  folder: string | null;
  detail: string;
}

export interface SyncReportDto {
  pulledNew: number;
  flagsUpdated: number;
  orphaned: number;
}

export interface ComposeDto {
  accountId: number;
  identityId: number | null;
  to: string[];
  cc: string[];
  bcc: string[];
  subject: string | null;
  bodyText: string;
  /** 开发阶段 相关改进 P1①：定时发送 UTC epoch ms；null/缺省 = 立即发送 */
  scheduledAt?: number | null;
  /** 开发阶段 相关改进：附件（缺省/空 = 原纯文本口径；非空 = multipart/mixed 编码发送） */
  attachments?: ComposeAttachment[];
}

/** 开发阶段 相关改进：外发附件（壳侧 rfd 读文件后 b64；core 解码编码 multipart part） */
export interface ComposeAttachment {
  filename: string;
  mimeType: string;
  dataB64: string;
}

export interface ConnTestInput {
  imapHost: string;
  imapPort: number;
  smtpHost: string;
  smtpPort: number;
  security: Security;
  email: string;
  secret: string;
  authType: AuthTypeStr;
}

export interface ConnTestResult {
  imapOk: boolean;
  smtpOk: boolean;
  imapDetail: string;
  smtpDetail: string;
}

/** 2026-12-12: Pro license verify result (mirrors core LicenseVerifyResult) */
export interface LicensePayloadDto {
  email: string;
  tier: string;
  issued_at: number;
  expires_at: number | null;
}

export interface LicenseVerifyResult {
  valid: boolean;
  payload: LicensePayloadDto | null;
  message: string;
  expired: boolean;
}

export interface AppInfo {
  dataDir: string;
  portable: boolean;
  /** 数据根模式（相关改进）：portable | explicit | fallback */
  dataMode: string;
  /** %APPDATA% → 便携目录迁移来源（null = 未迁移） */
  migratedFrom: string | null;
  /** 判定/迁移附注（状态栏提示） */
  dataNote: string | null;
  keystoreKind: string;
  apiVersion: string;
  schemaVersion: number;
}

/** 工具栏配置（相关改进；持久化 data\ui-config.json，随数据根便携）
 *  开发阶段 相关改进：扩展 attPerPage（附件分页每页条数记忆，缺省 10）。 */
export interface ToolbarConfig {
  version: 1;
  /** 可见按钮的有序 id 列表（顺序即展示顺序） */
  buttons: string[];
  /** 附件分页每页条数（10/20/50；缺省 10，开发阶段 相关改进 记忆项） */
  attPerPage?: number;
}

/** 工具栏按钮池（id 固定；默认集见 DEFAULT_TOOLBAR） */
export const TOOLBAR_POOL = [
  "receive",
  "receiveAll",
  "compose",
  "reply",
  "replyAll",
  "forward",
  "delete",
  "junk",
  "searchFocus",
  "send",
  "print",
  "moveTo",
  "starred",
  "markRead",
  "markUnread",
] as const;

export const DEFAULT_TOOLBAR: string[] = [
  "receiveAll",
  "compose",
  "reply",
  "forward",
  "delete",
  "junk",
];

/** msg_flags 位标志（core jmail-model::msg_flags 镜像） */
export const MsgFlags = {
  SEEN: 1 << 0,
  ANSWERED: 1 << 1,
  FLAGGED: 1 << 2,
  DELETED: 1 << 3,
  DRAFT: 1 << 4,
} as const;

// ── 开发阶段 接线（相关改进）：过滤规则（core 门面 DTO 镜像——records.rs 一一对应）──
// 数据面 = jmail-api 门面五用例（rules_list/create/update/delete/toggle 壳命令），
// 开发阶段 的 ui-config mock 规则模型退役（MailRule → RuleRecord，引擎 = core jmail-rules）。

export type RuleCondField =
  | "subject"
  | "from"
  | "to"
  | "has_attachment"
  | "risk_flags";
export type RuleOp = "contains" | "equals" | "starts_with" | "is_set";
export type RuleActionKindStr =
  | "move_to_folder"
  | "mark_read"
  | "mark_starred"
  | "add_label"
  | "delete_local"
  | "notify";
export type RuleTrigger = "incoming" | "manual" | "both";

export interface RuleConditionSpec {
  field: RuleCondField;
  op: RuleOp;
  value: string | null;
}

export interface RuleActionSpec {
  kind: RuleActionKindStr;
  /** move_to_folder = 目标 folder rowid 字符串；add_label = label id；其余 null */
  param: string | null;
}

export interface RuleInput {
  accountId: number | null;
  name: string;
  priority: number;
  trigger: RuleTrigger;
  conditions: RuleConditionSpec[];
  actions: RuleActionSpec[];
  stopProcessing: boolean;
}

export interface RuleRecord {
  id: number;
  accountId: number | null;
  name: string;
  priority: number;
  enabled: boolean;
  trigger: string;
  conditions: RuleConditionSpec[];
  actions: RuleActionSpec[];
  stopProcessing: boolean;
}

// ── 开发阶段 接线（相关改进 P3⑦）：OpenPGP 门面 DTO 镜像 ────────────────────────────

export interface PgpKeypairGenerated {
  email: string;
  publicArmored: string;
  secretArmored: string;
  /** 主键指纹 40 hex */
  fingerprint: string;
}

export interface PgpKeyImported {
  email: string;
  fingerprint: string;
  source: "manual" | "autocrypt";
  replaced: boolean;
}

export interface PgpKeyRecord {
  id: number;
  email: string;
  keyArmored: string;
  fingerprint: string;
  source: string;
  createdAt: number;
  updatedAt: number;
}

// ── 开发阶段 接线（相关改进 P3⑨）：Pro 设备绑定门面 DTO 镜像 ───────────────────────

export interface DeviceRecord {
  id: number;
  accountId: number;
  deviceId: string;
  deviceName: string;
  isActive: boolean;
  firstSeen: number;
  lastSeen: number;
}

export interface DeviceRegisterReport {
  device: DeviceRecord;
  activeCount: number;
  revokedDeviceId: string | null;
  revokedAny: boolean;
}

/** Windows 0.8.21（相关改进）：批量移动单封失败项（core MoveBatchFailure 镜像）。 */
export interface MoveBatchFailure {
  messageId: number;
  error: string;
}

/** Windows 0.8.21（相关改进）：批量移动结果（core MoveBatchResult 镜像，camelCase）。 */
export interface MoveBatchResult {
  moved: number[];
  failed: MoveBatchFailure[];
  /** P0 R2 热修（2026-12-22）：uid 回写撞键降级为无 uid 迁移的项——远端已成功、
   *  行已落位，uid 由下次同步收敛（UI 据此提示「已移动，详情稍后同步」）。 */
  resynced?: number[];
}

/** 2026-12-27 相关改进：Windows 同账号本地先行移动受理回执（本地迁移已提交）。 */
export interface WinMoveAccepted {
  batchId: string;
  moved: number[];
  alreadyInTarget: number[];
}

/** 2026-12-27 相关改进：win-move-async-result 事件（仅后台失败时发送一次）。 */
export interface WinMoveAsyncEvent {
  batchId: string;
  accountId: number;
  targetFolderId: number;
  state: "failed_rolled_back" | "rollback_partial";
  failed: MoveBatchFailure[];
  rolledBack: number[];
  rollbackFailed: MoveBatchFailure[];
  movedCount: number;
  cleanupErrors: string[];
  message: string;
}

/** 2026-12-27 相关改进：move_messages_local_first_status 查询结果。 */
export interface WinMoveBatchStatus {
  batchId: string;
  state: "pending" | "succeeded" | "failed_rolled_back" | "rollback_partial" | string;
  moved: number[];
  failed: MoveBatchFailure[];
  rolledBack: number[];
  rollbackFailed?: MoveBatchFailure[];
  message?: string;
}

/** 2026-12-27 相关改进：跨账号复制结果（copied/skipped/failed 逐项）。 */
export interface CrossAccountCopyResult {
  targetAccountId: number;
  targetFolderId: number;
  copied: number[];
  skipped: number[];
  failed: MoveBatchFailure[];
}

/** 开发阶段：壳侧 sync-all-state 事件（智能通知精确计数 pulledNew 来源） */
export interface SyncAllStateDto {
  accountId: number;
  email: string;
  index: number;
  total: number;
  state: "running" | "done" | "cancelled" | "failed" | "all_done";
  pulledNew: number;
  detail: string;
  /** 相关改进：done 态携带本次到达 message rowid 集合（壳侧经既有
   *  SyncProgressCallback 事件流聚合；failed/cancelled 恒空数组） */
  newMailIds?: number[];
}

// ── 2026-12-13 §2.1-同步-冲突提示：多端同步冲突（jmail-api records.rs ConflictRecord 镜像）──

/** 冲突操作投影（`list_conflicts`；opId = `resolve_conflict` 的键）。 */
export interface ConflictRecord {
  opId: number;
  accountId: number;
  folderId: number | null;
  messageId: number | null;
  /** flags | move | delete | append */
  opType: string;
  /** 本地意图载荷（JSON 原文，供「本地值 vs 远端值」展示） */
  payloadJson: string;
  attempts: number;
  createdAt: number;
}
