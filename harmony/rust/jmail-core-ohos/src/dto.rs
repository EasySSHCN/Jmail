//! DTO JSON 投影层：门面记录（jmail-api records，UniFFI Record 无 serde derive）
//! ↔ camelCase JSON 字符串跨界（brief 口径：DTO 以 JSON 跨界，ArkTS 侧 JSON.parse）。
//!
//! 枚举（Provider/AuthType/Security/SpecialUse/FetchState）走 jmail_model 的
//! as_str/from_db 字符串口径（与 DB TEXT 列同源，02 §5.1）。

use jmail_api::{
    AccountConfig, AccountSummaryRecord, AttachmentRecord, ComposeInput, ConnectionTestRecord,
    FolderRecord, MailAttachment, MarkFolderReadRecord, MessageRecord, SendReceipt, SyncEventRecord,
    SyncReport, ThreadSummaryRecord,
};
use jmail_model::{AuthType, FetchState, Provider, Security, SpecialUse};
use serde::{Deserialize, Serialize};

// ── 枚举字符串映射 ──

fn provider_str(p: Provider) -> &'static str {
    p.as_str()
}
fn provider_from(s: &str) -> Result<Provider, String> {
    Provider::from_db(s).ok_or_else(|| format!("provider 非法: {s}（允许 imap/pop3/gmail/jmap）"))
}
fn auth_str(a: AuthType) -> &'static str {
    a.as_str()
}
fn auth_from(s: &str) -> Result<AuthType, String> {
    AuthType::from_db(s).ok_or_else(|| format!("authType 非法: {s}（允许 password/app_password/oauth2）"))
}
fn security_str(s: Security) -> &'static str {
    s.as_str()
}
fn security_from(s: &str) -> Result<Security, String> {
    Security::from_db(s).ok_or_else(|| format!("security 非法: {s}（允许 tls/starttls/none）"))
}
fn special_use_str(s: Option<SpecialUse>) -> Option<&'static str> {
    s.map(|x| x.as_str())
}
fn fetch_state_str(f: FetchState) -> &'static str {
    f.as_str()
}

// ── 出参投影（Serialize, camelCase）──

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadDto {
    pub thread_id: i64,
    pub account_id: i64,
    pub last_message_id: i64,
    pub subject: Option<String>,
    pub from_text: String,
    pub snippet: String,
    pub last_at: i64,
    pub unread_count: i64,
    pub message_count: i64,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub flags: i64,
    pub starred: bool,
    pub has_attachments: bool,
    pub total_size: i64,
}

pub fn thread_dto(t: &ThreadSummaryRecord) -> ThreadDto {
    ThreadDto {
        thread_id: t.thread_id,
        account_id: t.account_id,
        last_message_id: t.last_message_id,
        subject: t.subject.clone(),
        from_text: t.from_text.clone(),
        snippet: t.snippet.clone(),
        last_at: t.last_at,
        unread_count: t.unread_count,
        message_count: t.message_count,
        is_pinned: t.is_pinned,
        is_muted: t.is_muted,
        flags: t.flags,
        starred: t.starred,
        has_attachments: t.has_attachments,
        total_size: t.total_size,
    }
}

pub fn threads_json(v: &[ThreadSummaryRecord]) -> String {
    let dtos: Vec<ThreadDto> = v.iter().map(thread_dto).collect();
    serde_json::to_string(&dtos).unwrap_or_else(|_| "[]".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: i64,
    pub account_id: i64,
    pub remote_name: String,
    pub display_name: String,
    pub special_use: Option<&'static str>,
    pub uidvalidity: i64,
    pub last_uid: i64,
    pub is_synced: bool,
    pub parent_id: Option<i64>,
    pub is_protected: bool,
}

pub fn folders_json(v: &[FolderRecord]) -> String {
    let dtos: Vec<FolderDto> = v
        .iter()
        .map(|f| FolderDto {
            id: f.id,
            account_id: f.account_id,
            remote_name: f.remote_name.clone(),
            display_name: f.display_name.clone(),
            special_use: special_use_str(f.special_use),
            uidvalidity: f.uidvalidity,
            last_uid: f.last_uid,
            is_synced: f.is_synced,
            parent_id: f.parent_id,
            is_protected: f.is_protected,
        })
        .collect();
    serde_json::to_string(&dtos).unwrap_or_else(|_| "[]".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    pub id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub provider: &'static str,
    pub auth_type: &'static str,
    pub is_enabled: bool,
}

pub fn accounts_json(v: &[AccountSummaryRecord]) -> String {
    let dtos: Vec<AccountDto> = v
        .iter()
        .map(|a| AccountDto {
            id: a.id,
            email: a.email.clone(),
            display_name: a.display_name.clone(),
            color: a.color.clone(),
            provider: provider_str(a.provider),
            auth_type: auth_str(a.auth_type),
            is_enabled: a.is_enabled,
        })
        .collect();
    serde_json::to_string(&dtos).unwrap_or_else(|_| "[]".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentDto {
    pub id: i64,
    pub filename: String,
    pub mime_type: String,
    pub size: i64,
    pub content_id: Option<String>,
    pub is_inline: bool,
}

pub fn attachment_dto(a: &AttachmentRecord) -> AttachmentDto {
    AttachmentDto {
        id: a.id,
        filename: a.filename.clone(),
        mime_type: a.mime_type.clone(),
        size: a.size,
        content_id: a.content_id.clone(),
        is_inline: a.is_inline,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: i64,
    pub account_id: i64,
    pub folder_id: i64,
    pub uid: i64,
    pub message_id_header: String,
    pub subject: Option<String>,
    pub from_text: String,
    pub recipients: String,
    pub snippet: String,
    pub body_text: String,
    pub flags: i64,
    pub has_attachments: bool,
    pub fetch_state: &'static str,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub orphaned: bool,
    /// 净化后 HTML（ammonia 白名单；无 HTML part = null；禁 JS Web 组件渲染，docs/10 §7-1）
    pub safe_html: Option<String>,
    pub risk_flags: i64,
    pub total_size: i64,
    pub attachments: Vec<AttachmentDto>,
    pub is_encrypted: bool,
    pub pgp_body_text: Option<String>,
    pub pgp_signature_state: Option<String>,
    pub pgp_signer_fingerprint: Option<String>,
    pub pgp_locked: bool,
}

pub fn message_dto(m: &MessageRecord) -> MessageDto {
    MessageDto {
        id: m.id,
        account_id: m.account_id,
        folder_id: m.folder_id,
        uid: m.uid,
        message_id_header: m.message_id_header.clone(),
        subject: m.subject.clone(),
        from_text: m.from_text.clone(),
        recipients: m.recipients.clone(),
        snippet: m.snippet.clone(),
        body_text: m.body_text.clone(),
        flags: m.flags,
        has_attachments: m.has_attachments,
        fetch_state: fetch_state_str(m.fetch_state),
        sent_at: m.sent_at,
        received_at: m.received_at,
        orphaned: m.orphaned,
        safe_html: m.safe_html.clone(),
        risk_flags: m.risk_flags,
        total_size: m.total_size,
        attachments: m.attachments.iter().map(attachment_dto).collect(),
        is_encrypted: m.is_encrypted,
        pgp_body_text: m.pgp_body_text.clone(),
        pgp_signature_state: m.pgp_signature_state.clone(),
        pgp_signer_fingerprint: m.pgp_signer_fingerprint.clone(),
        pgp_locked: m.pgp_locked,
    }
}

pub fn message_json(m: &MessageRecord) -> String {
    serde_json::to_string(&message_dto(m)).unwrap_or_else(|_| "{}".into())
}

pub fn messages_json(v: &[MessageRecord]) -> String {
    let dtos: Vec<MessageDto> = v.iter().map(message_dto).collect();
    serde_json::to_string(&dtos).unwrap_or_else(|_| "[]".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestDto {
    pub imap_ok: bool,
    pub smtp_ok: bool,
    pub imap_detail: String,
    pub smtp_detail: String,
}

pub fn connection_test_json(c: &ConnectionTestRecord) -> String {
    let dto = ConnectionTestDto {
        imap_ok: c.imap_ok,
        smtp_ok: c.smtp_ok,
        imap_detail: c.imap_detail.clone(),
        smtp_detail: c.smtp_detail.clone(),
    };
    serde_json::to_string(&dto).unwrap_or_else(|_| "{}".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendReceiptDto {
    pub outbox_id: i64,
    pub state: String,
    pub message_row_id: i64,
    pub detail: String,
}

pub fn send_receipt_json(r: &SendReceipt) -> String {
    let dto = SendReceiptDto {
        outbox_id: r.outbox_id,
        state: r.state.clone(),
        message_row_id: r.message_row_id,
        detail: r.detail.clone(),
    };
    serde_json::to_string(&dto).unwrap_or_else(|_| "{}".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReportDto {
    pub pulled_new: i64,
    pub flags_updated: i64,
    pub orphaned: i64,
}

pub fn sync_report_json(r: &SyncReport) -> String {
    let dto = SyncReportDto {
        pulled_new: r.pulled_new,
        flags_updated: r.flags_updated,
        orphaned: r.orphaned,
    };
    serde_json::to_string(&dto).unwrap_or_else(|_| "{}".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkFolderReadDto {
    pub affected: i64,
    pub remote_synced: bool,
}

pub fn mark_folder_read_json(r: &MarkFolderReadRecord) -> String {
    let dto = MarkFolderReadDto { affected: r.affected, remote_synced: r.remote_synced };
    serde_json::to_string(&dto).unwrap_or_else(|_| "{}".into())
}

// ── 入参解析（Deserialize, camelCase）──

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountConfigJson {
    pub provider: String,
    pub auth_type: String,
    pub email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub imap_host: Option<String>,
    #[serde(default)]
    pub imap_port: Option<i64>,
    #[serde(default)]
    pub imap_security: Option<String>,
    #[serde(default)]
    pub smtp_host: Option<String>,
    #[serde(default)]
    pub smtp_port: Option<i64>,
    #[serde(default)]
    pub smtp_security: Option<String>,
    /// R-20261211-026 schema v9：POP3 接收侧（非 POP3 账户为 None）
    #[serde(default)]
    pub pop3_host: Option<String>,
    #[serde(default)]
    pub pop3_port: Option<i64>,
    #[serde(default)]
    pub pop3_security: Option<String>,
    #[serde(default = "default_sync_window")]
    pub sync_window_days: i64,
}

fn default_sync_window() -> i64 {
    30
}

impl AccountConfigJson {
    pub fn into_record(self) -> Result<AccountConfig, String> {
        let sec = |s: &Option<String>| -> Result<Option<Security>, String> {
            match s.as_deref() {
                None | Some("") => Ok(None),
                Some(v) => Ok(Some(security_from(v)?)),
            }
        };
        Ok(AccountConfig {
            provider: provider_from(&self.provider)?,
            auth_type: auth_from(&self.auth_type)?,
            email: self.email,
            display_name: self.display_name,
            color: self.color,
            imap_host: self.imap_host,
            imap_port: self.imap_port,
            imap_security: sec(&self.imap_security)?,
            smtp_host: self.smtp_host,
            smtp_port: self.smtp_port,
            smtp_security: sec(&self.smtp_security)?,
            pop3_host: self.pop3_host,
            pop3_port: self.pop3_port,
            pop3_security: sec(&self.pop3_security)?,
            sync_window_days: self.sync_window_days,
        })
    }
}

pub fn parse_account_config(json: &str) -> Result<AccountConfig, String> {
    let j: AccountConfigJson = serde_json::from_str(json)
        .map_err(|e| format!("accountConfig JSON 解析失败: {e}"))?;
    j.into_record()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeInputJson {
    pub account_id: i64,
    #[serde(default)]
    pub identity_id: Option<i64>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub bcc: Vec<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub body_text: String,
    /// R-034：HTML 正文（Some 且非空白 → core multipart/alternative 发送）
    #[serde(default)]
    pub body_html: Option<String>,
    /// UTC epoch ms；None = 立即发送（R-052 P1① 定时发送）
    #[serde(default)]
    pub scheduled_at: Option<i64>,
    #[serde(default)]
    pub encrypt: bool,
}

impl ComposeInputJson {
    pub fn into_record(self) -> ComposeInput {
        ComposeInput {
            account_id: self.account_id,
            identity_id: self.identity_id,
            to: self.to,
            cc: self.cc,
            bcc: self.bcc,
            subject: self.subject,
            body_text: self.body_text,
            body_html: self.body_html,
            scheduled_at: self.scheduled_at,
            encrypt: self.encrypt,
        }
    }
}

pub fn parse_compose(json: &str) -> Result<ComposeInput, String> {
    let j: ComposeInputJson =
        serde_json::from_str(json).map_err(|e| format!("compose JSON 解析失败: {e}"))?;
    Ok(j.into_record())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailAttachmentJson {
    pub filename: String,
    pub mime_type: String,
    pub data_b64: String,
}

pub fn parse_attachments(json: &str) -> Result<Vec<MailAttachment>, String> {
    let v: Vec<MailAttachmentJson> =
        serde_json::from_str(json).map_err(|e| format!("attachments JSON 解析失败: {e}"))?;
    Ok(v.into_iter()
        .map(|a| MailAttachment { filename: a.filename, mime_type: a.mime_type, data_b64: a.data_b64 })
        .collect())
}

// ── core-cap 新增 Record 的 JSON 跨界（Record 自身 derive Serialize/Deserialize）──

/// 单个 Record → JSON 字符串（失败回落 `null`，由 ArkTS 侧判空）。
pub fn json_of<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// Record 列表 → JSON 数组字符串。
pub fn json_list<T: Serialize>(v: &[T]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

/// `getMessageBody` 的 Option 语义：None → JSON `null`（ArkTS `JSON.parse("null") === null`）。
pub fn optional_json<T: Serialize>(v: &Option<T>) -> String {
    match v {
        Some(x) => json_of(x),
        None => "null".into(),
    }
}

/// 身份入参 JSON → IdentityInput（camelCase 键）。
pub fn parse_identity_input(json: &str) -> Result<jmail_api::IdentityInput, String> {
    serde_json::from_str(json).map_err(|e| format!("identityInput JSON 解析失败: {e}"))
}

/// i64 数组 JSON（`[1,2,3]`）→ Vec<i64>（setMessageLabels / exportEml 入参）。
pub fn parse_i64_list(json: &str) -> Result<Vec<i64>, String> {
    serde_json::from_str(json).map_err(|e| format!("id 列表 JSON 解析失败: {e}"))
}

/// 规则入参 JSON → RuleInput（camelCase；conditions/actions 内层同 camelCase）。
pub fn parse_rule_input(json: &str) -> Result<jmail_api::RuleInput, String> {
    serde_json::from_str(json).map_err(|e| format!("ruleJson 解析失败: {e}"))
}
