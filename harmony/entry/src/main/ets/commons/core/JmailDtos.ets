/**
 * Jmail 核心 DTO（与 harmony/rust/jmail-core-ohos/src/dto.rs camelCase JSON 一一对应）。
 * ID 全部 number（同源 SQLite rowid，设计决策）；epoch ms 时间由 UI 格式化。
 */

export interface AccountDto {
  id: number;
  email: string;
  displayName: string | null;
  color: string | null;
  provider: string; // imap | pop3 | gmail | jmap
  authType: string; // password | app_password | oauth2
  isEnabled: boolean;
}

export interface FolderDto {
  id: number;
  accountId: number;
  remoteName: string;
  displayName: string;
  specialUse: string | null; // inbox | sent | drafts | trash | junk | archive
  uidvalidity: number;
  lastUid: number;
  isSynced: boolean;
  parentId: number | null;
  isProtected: boolean;
}

/**
 * 抽屉按账户分组的文件夹状态（UI 层聚合，非 core DTO）。
 * folders 与 error 分离：某账户加载失败只影响该账户分组，不清空其他账户。
 */
export interface AccountFolders {
  accountId: number;
  folders: FolderDto[];
  error: string;
}

export interface ThreadDto {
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
  starred: boolean;
  hasAttachments: boolean;
  totalSize: number;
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
  fetchState: string; // header_only | full
  sentAt: number | null;
  receivedAt: number;
  orphaned: boolean;
  /** 净化后 HTML（ammonia 白名单；禁 JS Web 组件渲染，docs/10 §7-1） */
  safeHtml: string | null;
  riskFlags: number;
  totalSize: number;
  attachments: AttachmentDto[];
  isEncrypted: boolean;
  pgpBodyText: string | null;
  pgpSignatureState: string | null;
  pgpSignerFingerprint: string | null;
  pgpLocked: boolean;
}

export interface AttachmentDto {
  id: number;
  filename: string;
  mimeType: string;
  size: number;
  contentId: string | null;
  isInline: boolean;
}

export interface ConnectionTestDto {
  imapOk: boolean;
  smtpOk: boolean;
  imapDetail: string;
  smtpDetail: string;
}

export interface SendReceiptDto {
  outboxId: number;
  state: string; // sent | retrying | failed | queued
  messageRowId: number;
  detail: string;
}

export interface SyncEventDto {
  accountId: number;
  kind: string; // Started | FolderSynced | MessageFetched | Completed | Failed
  folder: string | null;
  detail: string;
}

export interface SyncReportDto {
  pulledNew: number;
  flagsUpdated: number;
  orphaned: number;
}

export interface MarkFolderReadDto {
  affected: number;
  remoteSynced: boolean;
}

/** 账户向导入参（serde camelCase 反序列化侧契约，AccountConfigJson） */
export interface AccountConfigInput {
  provider: string;
  authType: string;
  email: string;
  displayName?: string;
  color?: string;
  imapHost?: string;
  imapPort?: number;
  imapSecurity?: string;
  smtpHost?: string;
  smtpPort?: number;
  smtpSecurity?: string;
  syncWindowDays: number;
}

/** 撰写入参（ComposeInputJson） */
export interface ComposeInput {
  accountId: number;
  identityId?: number;
  to: string[];
  cc?: string[];
  bcc?: string[];
  subject?: string;
  bodyText: string;
  /** UTC epoch ms；缺省 = 立即发送 */
  scheduledAt?: number;
  encrypt?: boolean;
}

// ── core-cap 新增记录（jmail-api records.rs camelCase 投影）────────────────────

/** 外发附件载荷（MailAttachmentJson：filename / mimeType / dataB64）。 */
export interface MailAttachmentInput {
  filename: string;
  mimeType: string;
  dataB64: string;
}

/** 标签（LabelRecord）。 */
export interface LabelDto {
  id: number;
  accountId: number;
  name: string;
  color: string | null;
}

/** 稍后处理项（SnoozeRecord；snoozedUntil = UTC epoch ms）。 */
export interface SnoozeDto {
  threadId: number;
  accountId: number;
  snoozedUntil: number;
  subject: string;
  fromText: string;
  messageCount: number;
  unreadCount: number;
}

/** 同步冲突（ConflictRecord；payloadJson 为待回放 op 原文）。 */
export interface ConflictDto {
  opId: number;
  accountId: number;
  folderId: number | null;
  messageId: number | null;
  opType: string;
  payloadJson: string;
  attempts: number;
  createdAt: number;
}

/** 发件身份（IdentityRecord）。 */
export interface IdentityDto {
  id: number;
  accountId: number;
  email: string;
  displayName: string | null;
  replyTo: string | null;
  signatureHtml: string | null;
  signatureText: string | null;
  isDefault: boolean;
}

/** 身份写入口（IdentityInput；id 为空 = 新建）。 */
export interface IdentityInput {
  id?: number;
  accountId: number;
  email: string;
  displayName?: string;
  replyTo?: string;
  signatureText?: string;
  signatureHtml?: string;
  isDefault: boolean;
}

/**
 * 草稿（DraftRecord；相关改进）。
 * bodyText 已由核心自 blob 读回（草稿表只存 body_ref），to/cc/bcc 已反序列化。
 */
export interface DraftDto {
  id: number;
  accountId: number;
  identityId: number | null;
  subject: string | null;
  bodyText: string;
  to: string[];
  cc: string[];
  bcc: string[];
  updatedAt: number;
  createdAt: number;
}

/** 待投递定时项（ScheduledRecord；state = queued | retrying）。 */
export interface ScheduledDto {
  outboxId: number;
  accountId: number;
  subject: string | null;
  recipients: string[];
  scheduledAt: number;
  state: string;
  attempts: number;
}

/** 备份清单单表条目数（BackupItemCount）。 */
export interface BackupItemCountDto {
  table: string;
  count: number;
}

/** 备份清单（BackupManifest）。 */
export interface BackupManifestDto {
  schemaVersion: number;
  coreVersion: string;
  createdAt: number;
  counts: BackupItemCountDto[];
}

/** 恢复回执（RestoreReport；rolledBack = true 表示已回滚到恢复前）。 */
export interface RestoreReportDto {
  manifest: BackupManifestDto;
  blobsRestored: number;
  messages: number;
  rolledBack: boolean;
}

/** 附件字节载荷（getAttachment → `{ name, mime, size, base64 }`）。 */
export interface AttachmentPayloadDto {
  name: string;
  mime: string;
  size: number;
  base64: string;
}

/** 规则条件（RuleConditionSpec；field ∈ subject|from|to|has_attachment|risk_flags）。 */
export interface RuleConditionDto {
  field: string;
  op: string;
  value: string | null;
}

/** 规则动作（RuleActionSpec；kind 见 jmail-rules action_kinds）。 */
export interface RuleActionDto {
  kind: string;
  param: string | null;
}

/** 规则（RuleRecord）。 */
export interface RuleDto {
  id: number;
  accountId: number | null;
  name: string;
  priority: number;
  enabled: boolean;
  trigger: string; // incoming | manual | both
  conditions: RuleConditionDto[];
  actions: RuleActionDto[];
  stopProcessing: boolean;
}

/** 规则写入口（RuleInput；update 时 enabled 由 core 保留原值）。 */
export interface RuleInputDto {
  accountId: number | null;
  name: string;
  priority: number;
  trigger: string;
  conditions: RuleConditionDto[];
  actions: RuleActionDto[];
  stopProcessing: boolean;
}

/**
 * VIP 许可验签结果（方案 §9.4；NAPI **扁平对象**，不是 JSON 字符串）。
 *
 * 来源：core `LicenseVerifyResult` 由 Rust 绑定层展开（`api.rs::license_result_obj`），
 * 与本文件 `.d.ts` / `lib.rs` 三处字段名必须一致：valid / message / expired / email / expiresAt。
 * - `email`：授权邮箱；无 payload 时 null。
 * - `expiresAt`：**unix 秒**；null 有两义 —— 无 payload，或永久（`valid && expiresAt === null`）。
 * - `message`：core 原文（含人话到期日），UI 直接展示，不自造文案。
 */
export interface LicenseVerifyDto {
  valid: boolean;
  message: string;
  expired: boolean;
  email: string | null;
  expiresAt: number | null;
}
