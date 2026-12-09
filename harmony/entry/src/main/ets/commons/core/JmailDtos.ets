/**
 * Jmail 核心 DTO（与 harmony/rust/jmail-core-ohos/src/dto.rs camelCase JSON 一一对应）。
 * ID 全部 number（同源 SQLite rowid，D-24）；epoch ms 时间由 UI 格式化。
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
