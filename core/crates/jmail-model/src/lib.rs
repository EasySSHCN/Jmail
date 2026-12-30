//! # jmail-model
//!
//! DTO / 枚举 / `schema_version` —— 三端唯一字段定义源（本地优先、统一标识）。
//! 绑定层（UniFFI/NAPI）由本 crate 类型推导生成，字段含义与 02 §5.1 十二张表一一对应。
//!
//! 存储规范（统一标识，全 crate 强制）：
//! - 时间统一 **UTC epoch ms**（`i64`）；
//! - ID = **INTEGER rowid**（FTS5 外部内容表主键）+ **ULID 唯一列**（跨端持久引用用字符串）；
//! - 枚举落库为 **TEXT**（`as_str` / `from_db` 往返）；
//! - 会话列表命名统一 `thread`，禁止 `sessions` 撞名。
//!
//! 开发阶段：12 表 DTO 全量补齐（account/identity/folder/message/attachment/thread/label/
//! message_label/rule/draft/outbox/sync_op），UniFFI derive 直出（blanket-tag，jmail-api
//! `uniffi_reexport_scaffolding!()` 后同一绑定文件可见）。

use serde::{Deserialize, Serialize};

/// 数据库 schema 版本（三端同库：三端同一 `schema_version`，迁移以本值为准）。
pub const SCHEMA_VERSION: i64 = 1;

/// 当前 UTC 时间，epoch 毫秒（统一标识 时间规范；所有落库时间只允许本函数口径）。
pub fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 新生成 ULID 字符串（`uuid` 唯一列）。
pub fn new_ulid() -> String {
    ulid::Ulid::new().to_string()
}

/// 邮件位标志（`message.flags` INTEGER 位掩码；IMAP 系统标志映射）。
pub mod msg_flags {
    pub const SEEN: i64 = 1 << 0;
    pub const ANSWERED: i64 = 1 << 1;
    pub const FLAGGED: i64 = 1 << 2;
    pub const DELETED: i64 = 1 << 3;
    pub const DRAFT: i64 = 1 << 4;
    pub const FORWARDED: i64 = 1 << 5;

    /// IMAP FLAGS 字符串 → 位掩码。
    pub fn from_imap(flags: &[String]) -> i64 {
        let mut bits = 0i64;
        for f in flags {
            match f.to_ascii_uppercase().as_str() {
                "\\SEEN" => bits |= SEEN,
                "\\ANSWERED" => bits |= ANSWERED,
                "\\FLAGGED" => bits |= FLAGGED,
                "\\DELETED" => bits |= DELETED,
                "\\DRAFT" => bits |= DRAFT,
                "$FORWARDED" | "FORWARDED" => bits |= FORWARDED,
                _ => {}
            }
        }
        bits
    }

    /// 位掩码 → IMAP FLAGS 串（开发阶段 sync_op 回放上行用；`FLAGS.SILENT (...)`
    /// 绝对替换语义的载荷生成端——本地全量位集为客户端权威态）。
    pub fn to_imap(bits: i64) -> String {
        let mut out: Vec<&str> = Vec::new();
        if bits & SEEN != 0 {
            out.push("\\Seen");
        }
        if bits & ANSWERED != 0 {
            out.push("\\Answered");
        }
        if bits & FLAGGED != 0 {
            out.push("\\Flagged");
        }
        if bits & DELETED != 0 {
            out.push("\\Deleted");
        }
        if bits & DRAFT != 0 {
            out.push("\\Draft");
        }
        if bits & FORWARDED != 0 {
            out.push("$Forwarded");
        }
        out.join(" ")
    }
}

/// 地址（`*_json` 列的 JSON 载荷元素：`[{"name":..,"email":..}]`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct Address {
    pub name: Option<String>,
    pub email: String,
}

impl Address {
    /// 列表/阅读页展示形：`Name <a@b>` / `a@b`。
    pub fn to_display(&self) -> String {
        match &self.name {
            Some(n) if !n.trim().is_empty() => format!("{n} <{}>", self.email),
            _ => self.email.clone(),
        }
    }
}

/// 文件夹同步进度载荷（`folder.sync_state` TEXT JSON 列）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSyncState {
    /// 上次全量首同步完成时间（epoch ms）。
    #[serde(default)]
    pub last_full_sync_at: Option<i64>,
    /// 上次增量同步完成时间（epoch ms）。
    #[serde(default)]
    pub last_incremental_at: Option<i64>,
    /// 退避冻结期限（限频降级/断线重试，epoch ms）。
    #[serde(default)]
    pub backoff_until: Option<i64>,
    /// 账户级能力缓存 JSON（CONDSTORE/QRESYNC/IDLE/…，07 §3.1）。
    #[serde(default)]
    pub capabilities: Option<String>,
    /// P0 R2 热修（2026-12-22）：本地待重同步标记——move 远端已成功但本地 uid
    /// 回写撞 UNIQUE(folder_id,uid,uidvalidity) 降级为无 uid 迁移时置位；同步
    /// 引擎/诊断可读此标记强制收敛该夹（行已落位，uid 由同步按 message_id 归位）。
    #[serde(default)]
    pub needs_resync: Option<bool>,
}

/// 账户协议提供方（`account.provider` TEXT，02 §5.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum Provider {
    /// 标准 IMAP（含 QQ/163/126 等授权码账户）。
    Imap,
    /// POP3。
    Pop3,
    /// Gmail API（REST，公测主通道，协议栈）。
    Gmail,
    /// JMAP（RFC 8620/8621，feature gate 预留，协议栈）。
    Jmap,
}

impl Provider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Provider::Imap => "imap",
            Provider::Pop3 => "pop3",
            Provider::Gmail => "gmail",
            Provider::Jmap => "jmap",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "imap" => Some(Provider::Imap),
            "pop3" => Some(Provider::Pop3),
            "gmail" => Some(Provider::Gmail),
            "jmap" => Some(Provider::Jmap),
            _ => None,
        }
    }
}

impl Default for Provider {
    fn default() -> Self {
        Provider::Imap
    }
}

/// 认证方式（`account.auth_type` TEXT）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum AuthType {
    /// 服务登录口令。
    Password,
    /// 授权码（QQ/163/126 走此通道，07 §6.3）。
    AppPassword,
    /// OAuth2（Gmail/Outlook，07 §6.1/6.2）。
    OAuth2,
}

impl AuthType {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthType::Password => "password",
            AuthType::AppPassword => "app_password",
            AuthType::OAuth2 => "oauth2",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "password" => Some(AuthType::Password),
            "app_password" => Some(AuthType::AppPassword),
            "oauth2" => Some(AuthType::OAuth2),
            _ => None,
        }
    }
}

impl Default for AuthType {
    fn default() -> Self {
        AuthType::Password
    }
}

/// TLS 安全策略（`imap_security` / `smtp_security` TEXT；`none` 明文仅用户显式开启，传输安全）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum Security {
    /// 直连 TLS（993/465 隐含端口）。
    Tls,
    /// STARTTLS 升级（143/110 强制，07 §8.3）。
    Starttls,
    /// 明文（危险，UI 红色警示；仅测试/显式开启场景）。
    None,
}

impl Security {
    pub fn as_str(&self) -> &'static str {
        match self {
            Security::Tls => "tls",
            Security::Starttls => "starttls",
            Security::None => "none",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "tls" => Some(Security::Tls),
            "starttls" => Some(Security::Starttls),
            "none" => Some(Security::None),
            _ => None,
        }
    }
}

/// 文件夹特殊用途（`folder.special_use` TEXT，NULL 允许）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SpecialUse {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Junk,
    Archive,
    /// RFC 6154 `\All`：全部邮件。
    All,
    /// RFC 6154 `\Flagged`：已星标/已标记。
    Flagged,
    /// RFC 6154 `\Important`：重要邮件。
    Important,
}

impl SpecialUse {
    pub fn as_str(&self) -> &'static str {
        match self {
            SpecialUse::Inbox => "inbox",
            SpecialUse::Sent => "sent",
            SpecialUse::Drafts => "drafts",
            SpecialUse::Trash => "trash",
            SpecialUse::Junk => "junk",
            SpecialUse::Archive => "archive",
            SpecialUse::All => "all",
            SpecialUse::Flagged => "flagged",
            SpecialUse::Important => "important",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        // 角色归一化：兼容历史/服务商写入的 `\Sent` 前缀与大小写差异
        // （排序与映射只认语义角色，不认本地化展示名）。
        let normalized = v.trim().trim_start_matches('\\').to_ascii_lowercase();
        match normalized.as_str() {
            "inbox" => Some(SpecialUse::Inbox),
            "sent" => Some(SpecialUse::Sent),
            "drafts" => Some(SpecialUse::Drafts),
            "trash" => Some(SpecialUse::Trash),
            "junk" => Some(SpecialUse::Junk),
            "archive" => Some(SpecialUse::Archive),
            "all" => Some(SpecialUse::All),
            "flagged" => Some(SpecialUse::Flagged),
            "important" => Some(SpecialUse::Important),
            _ => None,
        }
    }
    /// 从 IMAP LIST 属性推断（RFC 6154 `\Sent`/`\Drafts`/`\Trash`/`\Junk`/
    /// `\Archive`/`\All`/`\Flagged`/`\Important`；`\Inbox` 为兼容扩展）。
    /// 可多属性并存：按固定优先级稳定取一（不随服务器属性顺序漂移）。
    pub fn from_imap_attrs(attrs: &[String]) -> Option<Self> {
        let mut found = [false; 9];
        for a in attrs {
            match a.trim().to_ascii_uppercase().as_str() {
                "\\INBOX" | "INBOX" => found[0] = true,
                "\\SENT" => found[1] = true,
                "\\DRAFTS" => found[2] = true,
                "\\TRASH" => found[3] = true,
                "\\JUNK" => found[4] = true,
                "\\ARCHIVE" => found[5] = true,
                "\\ALL" => found[6] = true,
                "\\FLAGGED" => found[7] = true,
                "\\IMPORTANT" => found[8] = true,
                _ => {}
            }
        }
        const ORDER: [SpecialUse; 9] = [
            SpecialUse::Inbox,
            SpecialUse::Sent,
            SpecialUse::Drafts,
            SpecialUse::Trash,
            SpecialUse::Junk,
            SpecialUse::Archive,
            SpecialUse::All,
            SpecialUse::Flagged,
            SpecialUse::Important,
        ];
        ORDER
            .iter()
            .enumerate()
            .find(|(i, _)| found[*i])
            .map(|(_, su)| *su)
    }

    /// 相关改进：标准文件夹识别（attrs 优先，名称回退）。
    ///
    /// - LIST 属性已声明特殊用途时直接采用（attrs 声明不被名字覆盖）；
    /// - 属性缺省（未声明特殊用途，含只有 `\HasNoChildren` 等）时，将
    ///   remote_name 按 RFC 3501 modified UTF-7 解码 → trim → ASCII 大小写
    ///   不敏感**精确匹配**标准别名；
    /// - INBOX 仅精确匹配 `INBOX`；`INBOX.*` 前缀一律不做标准识别（企业
    ///   自定义夹如实作为普通文件夹列出）；
    /// - 未命中返回 None（保留既有 special_use=NULL 语义）。
    pub fn resolve_special_use(attrs: &[String], remote_name: &str) -> Option<Self> {
        if let Some(su) = Self::from_imap_attrs(attrs) {
            return Some(su);
        }
        let decoded = decode_modified_utf7_name(remote_name);
        let name = decoded.trim();
        // (别名, 用途)；比较用 eq_ignore_ascii_case（中文别名逐字节精确）。
        // 全名精确匹配：INBOX.* 的叶名不参与特殊用途回退。
        const ALIASES: &[(&str, SpecialUse)] = &[
            ("INBOX", SpecialUse::Inbox),
            ("Sent", SpecialUse::Sent),
            ("Sent Messages", SpecialUse::Sent),
            ("Sent Items", SpecialUse::Sent),
            ("已发送", SpecialUse::Sent),
            // Foxmail 实测别名：已发 / 发件
            ("已发", SpecialUse::Sent),
            ("发件", SpecialUse::Sent),
            ("Drafts", SpecialUse::Drafts),
            ("Draft", SpecialUse::Drafts),
            ("草稿", SpecialUse::Drafts),
            ("草稿箱", SpecialUse::Drafts),
            ("Trash", SpecialUse::Trash),
            ("Deleted", SpecialUse::Trash),
            ("Deleted Messages", SpecialUse::Trash),
            ("Deleted Items", SpecialUse::Trash),
            ("已删除", SpecialUse::Trash),
            ("废件", SpecialUse::Trash),
            ("已删", SpecialUse::Trash),
            ("Junk", SpecialUse::Junk),
            ("Junk E-mail", SpecialUse::Junk),
            ("Spam", SpecialUse::Junk),
            ("垃圾", SpecialUse::Junk),
            ("垃圾邮件", SpecialUse::Junk),
            ("Archive", SpecialUse::Archive),
            ("Archives", SpecialUse::Archive),
            ("归档", SpecialUse::Archive),
            ("All Mail", SpecialUse::All),
            ("All", SpecialUse::All),
            ("所有邮件", SpecialUse::All),
            ("Starred", SpecialUse::Flagged),
            ("Flagged", SpecialUse::Flagged),
            ("已加星标", SpecialUse::Flagged),
            ("Important", SpecialUse::Important),
            ("重要", SpecialUse::Important),
        ];
        ALIASES
            .iter()
            .find(|(alias, _)| name.eq_ignore_ascii_case(alias))
            .map(|(_, su)| *su)
    }
}

/// 相关改进：仅用于标准夹名称匹配的 modified UTF-7 解码。
///
/// 依赖方向为 jmail-mail → jmail-model，故模型层保留一份最小解码实现
/// （与 `jmail_mail::decode_modified_utf7` 同口径：`&-` 字面 &、UTF-16BE、
/// 代理对重组、宽容接受段内 `+`/`&`、非法段原样保留）。
fn decode_modified_utf7_name(input: &str) -> String {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if b[i] != b'&' {
            let ch = input[i..].chars().next().expect("非空位置必有 char");
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let rest = &input[i + 1..];
        match rest.find('-') {
            Some(0) => {
                out.push('&');
                i += 2;
            }
            Some(end) => {
                let body = &rest[..end];
                let valid = body.len() % 4 != 1
                    && body
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ',' | '+' | '&'));
                if valid {
                    if let Some(s) = decode_mutf7_name_b64(body) {
                        out.push_str(&s);
                        i += end + 2;
                        continue;
                    }
                }
                out.push('&');
                i += 1;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

fn decode_mutf7_name_b64(body: &str) -> Option<String> {
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    let mut bytes: Vec<u8> = Vec::with_capacity(body.len() * 6 / 8 + 1);
    for c in body.chars() {
        let v: u32 = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '&' => 62,
            ',' | '/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | v;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            bytes.push((bits >> nbits) as u8);
            bits &= (1 << nbits) - 1;
        }
    }
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let mut s = String::new();
    let mut k = 0;
    while k < units.len() {
        let u = units[k];
        let ch = if (0xD800..0xDC00).contains(&u) {
            let lo = *units.get(k + 1)?;
            if !(0xDC00..0xE000).contains(&lo) {
                return None;
            }
            k += 2;
            char::from_u32(0x10000 + ((u as u32 - 0xD800) << 10) + (lo as u32 - 0xDC00))?
        } else {
            k += 1;
            char::from_u32(u as u32)?
        };
        s.push(ch);
    }
    Some(s)
}

/// 抓取状态（`message.fetch_state` TEXT；先头后体按需，02 §5.2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum FetchState {
    HeaderOnly,
    Full,
}

impl FetchState {
    pub fn as_str(&self) -> &'static str {
        match self {
            FetchState::HeaderOnly => "header_only",
            FetchState::Full => "full",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "header_only" => Some(FetchState::HeaderOnly),
            "full" => Some(FetchState::Full),
            _ => None,
        }
    }
}

impl Default for FetchState {
    fn default() -> Self {
        FetchState::HeaderOnly
    }
}

/// 待上推操作类型（`sync_op.op_type` TEXT，增量同步/冲突回放）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SyncOpType {
    Flags,
    Move,
    Delete,
    Append,
}

impl SyncOpType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SyncOpType::Flags => "flags",
            SyncOpType::Move => "move",
            SyncOpType::Delete => "delete",
            SyncOpType::Append => "append",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "flags" => Some(SyncOpType::Flags),
            "move" => Some(SyncOpType::Move),
            "delete" => Some(SyncOpType::Delete),
            "append" => Some(SyncOpType::Append),
            _ => None,
        }
    }
}

/// `sync_op` 状态机（`sync_op.state` TEXT）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum OpState {
    Pending,
    InFlight,
    Done,
    Failed,
    Conflict,
}

impl OpState {
    pub fn as_str(&self) -> &'static str {
        match self {
            OpState::Pending => "pending",
            OpState::InFlight => "in_flight",
            OpState::Done => "done",
            OpState::Failed => "failed",
            OpState::Conflict => "conflict",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "pending" => Some(OpState::Pending),
            "in_flight" => Some(OpState::InFlight),
            "done" => Some(OpState::Done),
            "failed" => Some(OpState::Failed),
            "conflict" => Some(OpState::Conflict),
            _ => None,
        }
    }
}

/// 发件队列状态（`outbox.state` TEXT，07 §5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum OutboxState {
    Draft,
    Queued,
    Sending,
    Sent,
    Failed,
    Retrying,
}

impl OutboxState {
    pub fn as_str(&self) -> &'static str {
        match self {
            OutboxState::Draft => "draft",
            OutboxState::Queued => "queued",
            OutboxState::Sending => "sending",
            OutboxState::Sent => "sent",
            OutboxState::Failed => "failed",
            OutboxState::Retrying => "retrying",
        }
    }
    pub fn from_db(v: &str) -> Option<Self> {
        match v {
            "draft" => Some(OutboxState::Draft),
            "queued" => Some(OutboxState::Queued),
            "sending" => Some(OutboxState::Sending),
            "sent" => Some(OutboxState::Sent),
            "failed" => Some(OutboxState::Failed),
            "retrying" => Some(OutboxState::Retrying),
            _ => None,
        }
    }
}

/// 账户（`account` 表，02 §5.1 全列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Account {
    pub id: i64,
    pub uuid: String,
    pub provider: Provider,
    pub auth_type: AuthType,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    /// OAuth 提供方（`gmail`/`outlook`…；协议栈，07 §6）。
    pub oauth_provider: Option<String>,
    /// OAuth subject（token sub 声明，防账号错配）。
    pub oauth_subject: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<i64>,
    pub imap_security: Option<Security>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i64>,
    pub smtp_security: Option<Security>,
    /// POP3 接收侧（相关改进 / schema v9）：`provider = POP3` 时使用；
    /// 非 POP3 账户为 NULL。与 imap/smtp 分离，避免把 POP3 端口写进 `imap_*`。
    pub pop3_host: Option<String>,
    pub pop3_port: Option<i64>,
    pub pop3_security: Option<Security>,
    /// KeyStore 键名（凭据保管：DB 只存 cred_ref，不存凭据材料）。
    pub cred_ref: String,
    pub sync_window_days: i64,
    pub is_enabled: bool,
    pub last_sync_at: Option<i64>,
    /// 扩展 JSON（capabilities 缓存/TOFU 指纹等，07 §3.1/§8.2）。
    pub extra: String,
}

/// 发件身份（`identity` 表全列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Identity {
    pub id: i64,
    pub account_id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub reply_to: Option<String>,
    pub signature_html: Option<String>,
    pub signature_text: Option<String>,
    pub is_default: bool,
}

/// 文件夹（`folder` 表全列；uidvalidity 变更 = 新 generation，增量同步）。
/// 开发阶段 相关改进：parent_id 支持自定义文件夹嵌套（建 INBOX 之下）；
/// is_protected = 默认五文件夹（INBOX/Drafts/Sent/Deleted/Spam）删除/改名保护。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Folder {
    pub id: i64,
    pub account_id: i64,
    pub remote_name: String,
    pub display_name: String,
    pub special_use: Option<SpecialUse>,
    pub uidvalidity: i64,
    pub last_uid: i64,
    pub highest_modseq: i64,
    /// JSON（`FolderSyncState`）。
    pub sync_state: String,
    pub is_synced: bool,
    pub sort_order: i64,
    /// 父文件夹（嵌套树；None = 顶层）。
    #[serde(default)]
    pub parent_id: Option<i64>,
    /// 默认五文件夹保护（不可删除/不可改远端名；special_use 映射仍可编辑）。
    #[serde(default)]
    pub is_protected: bool,
    /// RFC 3501 LIST 分隔符（逐账号；`None` = NIL 无层级）。
    #[serde(default)]
    pub delimiter: Option<String>,
    /// `\Noselect`/虚拟容器：不可 SELECT、不参与抓取。
    #[serde(default = "default_true")]
    pub is_selectable: bool,
    /// `\Noinferiors`：不得再有子文件夹。
    #[serde(default)]
    pub is_noinferiors: bool,
}

fn default_true() -> bool {
    true
}

/// 邮件（`message` 表全列；rowid 为 FTS5 外部内容表 content_rowid）。
///
/// `from_text` / `recipients` / `snippet_text` / `fts_tokens` 为 开发阶段 派生列：
/// 前三者是人读展示文本，`fts_tokens` 为入库前预分词 token 列（维护人 开发阶段 预决策，
/// ADR 登记由 维护人负责）；`snippet` 原列名按 ADR 改为 `snippet_text`。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Message {
    pub id: i64,
    pub uuid: String,
    pub account_id: i64,
    pub folder_id: i64,
    pub uid: i64,
    pub uidvalidity: i64,
    pub modseq: Option<i64>,
    pub message_id: String,
    pub in_reply_to: Option<String>,
    /// References 展开后的 JSON 数组（`refs` 列）。
    pub refs_json: Option<String>,
    pub subject: Option<String>,
    /// 派生展示文本：`Name <a@b>`。
    pub from_text: String,
    /// 派生展示文本：收件人+抄送拼接。
    pub recipients: String,
    /// 派生纯文本摘要（列表页 snippet 来源；FTS 第 5 列同名列，ADR 改名）。
    pub snippet_text: String,
    /// 预分词 token 列（jieba+bigram+ASCII，空格拼接；FTS 索引输入）。
    pub fts_tokens: String,
    pub body_text: String,
    pub from_json: Option<String>,
    pub to_json: Option<String>,
    pub cc_json: Option<String>,
    pub bcc_json: Option<String>,
    pub reply_to_json: Option<String>,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub size: i64,
    /// 位标志（见 `msg_flags`）。
    pub flags: i64,
    pub has_attachments: bool,
    pub body_html_ref: Option<String>,
    /// raw MIME 内容寻址引用：`blobs/<account>/<aa>/<bb>/<sha256>.zst`（本地存储）。
    pub raw_ref: Option<String>,
    pub thread_id: i64,
    pub fetch_state: FetchState,
    /// 反钓鱼风险位（07 §12）。
    pub risk_flags: i64,
    pub auth_results: Option<String>,
    pub flags_changed_at: Option<i64>,
    pub orphaned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 附件（`attachment` 表全列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Attachment {
    pub id: i64,
    pub message_id: i64,
    pub filename: String,
    pub mime_type: String,
    pub size: i64,
    pub content_id: Option<String>,
    pub is_inline: bool,
    pub blob_ref: String,
    /// IMAP BODY[part] 部件路径（相关改进：按需 FETCH 拉取依据；
    /// 空 = 顶层单部件附件，按 BODY[TEXT] 全段兜底；已落盘 blob 后无需再拉）。
    pub part_path: String,
    /// 部件传输编码（下载落地前按此解码 BODY[part] 编码态字节）。
    pub cte: String,
}

/// 会话（`thread` 表全列；list_threads 统一命名，统一标识）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Thread {
    pub id: i64,
    pub account_id: i64,
    pub root_message_id: Option<i64>,
    pub norm_subject: String,
    pub participants_hash: Option<String>,
    pub first_at: i64,
    pub last_at: i64,
    pub message_count: i64,
    pub unread_count: i64,
    pub is_muted: bool,
    pub is_pinned: bool,
}

/// 标签（`label` 表全列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Label {
    pub id: i64,
    pub account_id: i64,
    pub name: String,
    pub color: Option<String>,
}

/// 邮件↔标签关联（`message_label` 表复合主键）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct MessageLabel {
    pub message_id: i64,
    pub label_id: i64,
}

/// 规则（`rule` 表全列；account_id NULL = 全局）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Rule {
    pub id: i64,
    pub account_id: Option<i64>,
    pub name: String,
    pub priority: i64,
    pub enabled: bool,
    /// incoming | manual | both（`trigger` 列，SQL 侧加引号）。
    pub trigger: String,
    pub conditions_json: String,
    pub actions_json: String,
    pub stop_processing: bool,
}

/// 草稿（`draft` 表全列；body_ref 指向 blobs/ 逐文件 AEAD 密文，分级加密）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Draft {
    pub id: i64,
    pub account_id: i64,
    pub identity_id: Option<i64>,
    pub subject: Option<String>,
    pub body_ref: Option<String>,
    pub recipients_json: Option<String>,
    pub updated_at: i64,
    pub created_at: i64,
}

/// 发件队列项（`outbox` 表全列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct OutboxItem {
    pub id: i64,
    pub account_id: i64,
    pub identity_id: Option<i64>,
    pub mime_ref: String,
    pub recipients_json: String,
    pub state: OutboxState,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub next_retry_at: Option<i64>,
    pub scheduled_at: Option<i64>,
    pub sent_message_id: Option<i64>,
}

/// 待上推同步操作（`sync_op` 表全列；先落队列再批量上推，增量同步/冲突回放）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SyncOp {
    pub id: i64,
    pub account_id: i64,
    pub folder_id: Option<i64>,
    pub message_id: Option<i64>,
    pub op_type: SyncOpType,
    pub payload_json: String,
    pub state: OpState,
    pub attempts: i64,
    pub created_at: i64,
    pub applied_at: Option<i64>,
}

/// PGP 联系人公钥（`pgp_key` 表全列，迁移 v4；v6 补 secret_armored 列）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct PgpKey {
    pub id: i64,
    /// 联系人邮箱（UNIQUE，小写规范化）。
    pub email: String,
    /// 规范化 ASCII armor 公钥。
    pub key_armored: String,
    /// 主键 SHA-1 指纹 hex（40 位）。
    pub fingerprint: String,
    /// manual | autocrypt。
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// 本账号私钥 armor（迁移 v6；仅自己账号的行有值，解密阅读通道）。
    #[serde(default)]
    pub secret_armored: Option<String>,
}

/// 通讯录联系人（`contact` 表全列，迁移 v6；相关改进 P3⑦ 完整链路）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Contact {
    pub id: i64,
    pub account_id: i64,
    /// 邮箱（账号内 UNIQUE，小写规范化）。
    pub email: String,
    pub display_name: Option<String>,
    /// 规范化 armor 公钥（NULL = 未录入）。
    pub pgp_pubkey: Option<String>,
    /// 主键指纹 hex（录入公钥时冗余，列表徽章直显）。
    pub pgp_fingerprint: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 绑定设备（`device` 表全列，迁移 v5；相关改进 P3⑨ Pro 设备绑定）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct DeviceInfo {
    pub id: i64,
    pub account_id: i64,
    /// 客户端稳定设备指纹（ULID）。
    pub device_id: String,
    pub device_name: String,
    /// false = 已被新设备挤下线（VIP ≤5 台挤最旧）。
    pub is_active: bool,
    pub first_seen: i64,
    pub last_seen: i64,
}

/// 12 表清单常量（迁移核对用，02 §5.1 顺序）。
pub const TABLES_V1: [&str; 12] = [
    "account",
    "identity",
    "folder",
    "message",
    "attachment",
    "thread",
    "label",
    "message_label",
    "rule",
    "draft",
    "outbox",
    "sync_op",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_version_is_positive() {
        assert!(SCHEMA_VERSION >= 1);
    }

    #[test]
    fn ulid_unique_and_parseable() {
        let a = new_ulid();
        let b = new_ulid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 26);
        assert!(ulid::Ulid::from_string(&a).is_ok());
    }

    #[test]
    fn enums_roundtrip_via_text() {
        for (p, s) in [
            (Provider::Imap, "imap"),
            (Provider::Pop3, "pop3"),
            (Provider::Gmail, "gmail"),
            (Provider::Jmap, "jmap"),
        ] {
            assert_eq!(p.as_str(), s);
            assert_eq!(Provider::from_db(s), Some(p));
        }
        assert_eq!(AuthType::from_db("oauth2"), Some(AuthType::OAuth2));
        assert_eq!(Security::from_db("starttls"), Some(Security::Starttls));
        assert_eq!(FetchState::from_db("full"), Some(FetchState::Full));
        assert_eq!(OutboxState::from_db("retrying"), Some(OutboxState::Retrying));
        assert_eq!(OpState::from_db("in_flight"), Some(OpState::InFlight));
        assert_eq!(SyncOpType::from_db("append"), Some(SyncOpType::Append));
        assert_eq!(SpecialUse::from_db("junk"), Some(SpecialUse::Junk));
        // 角色归一化：兼容 `\Sent` 前缀/大小写/空白（不依赖展示名）。
        assert_eq!(SpecialUse::from_db("\\Sent"), Some(SpecialUse::Sent));
        assert_eq!(SpecialUse::from_db("  DRAFTS "), Some(SpecialUse::Drafts));
        assert_eq!(SpecialUse::from_db("\\Inbox"), Some(SpecialUse::Inbox));
        assert_eq!(SpecialUse::from_db("\\\\Trash"), Some(SpecialUse::Trash));
        assert_eq!(Provider::from_db("bogus"), None);
    }

    #[test]
    fn imap_attrs_map_special_use() {
        assert_eq!(
            SpecialUse::from_imap_attrs(&["\\Sent".to_string()]),
            Some(SpecialUse::Sent)
        );
        assert_eq!(SpecialUse::from_imap_attrs(&[]), None);
    }

    /// 相关改进：attrs 缺失时按名称精确回退——INBOX 仅精确匹配。
    #[test]
    fn r004_resolve_special_use_inbox_exact() {
        let none: Vec<String> = Vec::new();
        for n in ["INBOX", "inbox", " InBox "] {
            assert_eq!(
                SpecialUse::resolve_special_use(&none, n),
                Some(SpecialUse::Inbox),
                "{n}"
            );
        }
        // INBOX.* 前缀一律不做标准识别（解码后同样不匹配）
        for n in [
            "INBOX.报表",
            "INBOX.通知",
            "INBOX.npm",
            "INBOX.GitHub",
            "INBOX.&YqWIaA-",
            "INBOX.&kBp35Q-",
            "INBOX.Sent",
            "INBOX.Trash",
        ] {
            assert_eq!(SpecialUse::resolve_special_use(&none, n), None, "{n}");
        }
        // 近义但不是精确别名
        for n in ["My INBOX", "INBOX2", "Inbox Archive", "Sent Mail", "Trash Bin"] {
            assert_eq!(SpecialUse::resolve_special_use(&none, n), None, "{n}");
        }
    }

    /// 相关改进：全部英文/中文别名（含 mUTF-7 编码形态）逐项断言。
    #[test]
    fn r004_resolve_special_use_aliases() {
        let none: Vec<String> = Vec::new();
        let cases: &[(&str, SpecialUse)] = &[
            ("Sent", SpecialUse::Sent),
            ("sent messages", SpecialUse::Sent),
            ("SENT ITEMS", SpecialUse::Sent),
            ("已发送", SpecialUse::Sent),
            ("Sent Messages", SpecialUse::Sent),
            ("Drafts", SpecialUse::Drafts),
            ("drafts", SpecialUse::Drafts),
            ("草稿箱", SpecialUse::Drafts),
            ("Trash", SpecialUse::Trash),
            ("Deleted Messages", SpecialUse::Trash),
            ("deleted items", SpecialUse::Trash),
            ("已删除", SpecialUse::Trash),
            ("Junk", SpecialUse::Junk),
            ("Junk E-mail", SpecialUse::Junk),
            ("spam", SpecialUse::Junk),
            ("垃圾邮件", SpecialUse::Junk),
            ("Archive", SpecialUse::Archive),
            ("Archives", SpecialUse::Archive),
            ("归档", SpecialUse::Archive),
            // mUTF-7 编码后解码再匹配（wire remote_name 形态）
            ("&XfJT0ZAB-", SpecialUse::Sent),        // 已发送
            ("&g0l6P3ux-", SpecialUse::Drafts),       // 草稿箱
            ("&XfJSIJZk-", SpecialUse::Trash),        // 已删除
            ("&V4NXPpCuTvY-", SpecialUse::Junk),      // 垃圾邮件
            ("&X1JoYw-", SpecialUse::Archive),        // 归档
        ];
        for (n, want) in cases {
            assert_eq!(
                SpecialUse::resolve_special_use(&none, n),
                Some(*want),
                "alias {n}"
            );
        }
        // trim 后匹配
        assert_eq!(
            SpecialUse::resolve_special_use(&none, "  Sent Messages  "),
            Some(SpecialUse::Sent)
        );
        assert_eq!(
            SpecialUse::resolve_special_use(&none, " 草稿箱 "),
            Some(SpecialUse::Drafts)
        );
    }

    /// 相关改进 层级文件夹补全：Foxmail 实测别名 + RFC 6154 `\All/\Flagged/\Important`。
    #[test]
    fn r20261216_special_use_foxmail_aliases_and_rfc6154_attrs() {
        let none: Vec<String> = Vec::new();
        let cases: &[(&str, SpecialUse)] = &[
            ("Draft", SpecialUse::Drafts),
            ("Deleted", SpecialUse::Trash),
            ("废件", SpecialUse::Trash),
            ("已删", SpecialUse::Trash),
            ("草稿", SpecialUse::Drafts),
            ("发件", SpecialUse::Sent),
            ("已发", SpecialUse::Sent),
            ("所有邮件", SpecialUse::All),
            ("重要", SpecialUse::Important),
            ("已加星标", SpecialUse::Flagged),
            ("All Mail", SpecialUse::All),
            ("Starred", SpecialUse::Flagged),
            ("Important", SpecialUse::Important),
            ("垃圾", SpecialUse::Junk),
            ("draft", SpecialUse::Drafts),
            ("DELETED", SpecialUse::Trash),
        ];
        for (n, want) in cases {
            assert_eq!(
                SpecialUse::resolve_special_use(&none, n),
                Some(*want),
                "alias {n}"
            );
        }
        // 属性 \All/\Flagged/\Important（大小写不敏感）与 \Drafts/\Trash 等
        let attr_cases: &[(&str, SpecialUse)] = &[
            ("\\All", SpecialUse::All),
            ("\\Flagged", SpecialUse::Flagged),
            ("\\Important", SpecialUse::Important),
            ("\\ALL", SpecialUse::All),
            ("\\important", SpecialUse::Important),
            ("\\Drafts", SpecialUse::Drafts),
            ("\\Trash", SpecialUse::Trash),
        ];
        for (a, want) in attr_cases {
            assert_eq!(
                SpecialUse::resolve_special_use(&[(*a).to_string()], "INBOX.普通子夹"),
                Some(*want),
                "attr {a} 优先于名称"
            );
        }
        // 多属性并存：固定优先级（Inbox > Sent > Drafts > Trash > Junk > Archive
        // > All > Flagged > Important），不随响应顺序漂移。
        let multi = vec!["\\Flagged".to_string(), "\\All".to_string()];
        assert_eq!(
            SpecialUse::from_imap_attrs(&multi),
            Some(SpecialUse::All)
        );
        let multi_rev = vec!["\\All".to_string(), "\\Flagged".to_string()];
        assert_eq!(
            SpecialUse::from_imap_attrs(&multi_rev),
            Some(SpecialUse::All)
        );
        // 非法/未知属性忽略，不阻断名称回退
        let junk_attr = vec!["\\NoSuchFlag".to_string(), "NOT-A-SPECIAL-USE".to_string()];
        assert_eq!(
            SpecialUse::resolve_special_use(&junk_attr, "已发"),
            Some(SpecialUse::Sent)
        );
        // INBOX.* 仍不做名称回退，即使叶名是别名
        for n in [
            "INBOX.All Mail",
            "INBOX.Flagged",
            "INBOX.Important",
            "INBOX.已加星标",
            "INBOX.废件",
            "其他/已发送",
        ] {
            assert_eq!(SpecialUse::resolve_special_use(&none, n), None, "{n}");
        }
        // 枚举新值经 DB 文本往返
        for su in [SpecialUse::All, SpecialUse::Flagged, SpecialUse::Important] {
            assert_eq!(SpecialUse::from_db(su.as_str()), Some(su));
        }
    }

    /// 相关改进：attrs 优先且不被名称覆盖；只有无关属性时仍走名称回退。
    #[test]
    fn r004_resolve_special_use_attrs_priority() {
        let sent = vec!["\\Sent".to_string()];
        assert_eq!(
            SpecialUse::resolve_special_use(&sent, "INBOX.自定义"),
            Some(SpecialUse::Sent)
        );
        assert_eq!(
            SpecialUse::resolve_special_use(&sent, "INBOX"),
            Some(SpecialUse::Sent),
            "attrs 声明不被名字覆盖"
        );
        let inbox = vec!["\\Inbox".to_string()];
        assert_eq!(
            SpecialUse::resolve_special_use(&inbox, "INBOX"),
            Some(SpecialUse::Inbox)
        );
        let archive = vec!["\\Archive".to_string()];
        assert_eq!(
            SpecialUse::resolve_special_use(&archive, "Trash"),
            Some(SpecialUse::Archive),
            "attrs 声明不被名字覆盖（Trash 别名不覆盖 \\Archive）"
        );
        // 无特殊用途声明的属性不阻断名称回退
        let plain = vec!["\\HasNoChildren".to_string()];
        assert_eq!(
            SpecialUse::resolve_special_use(&plain, "Drafts"),
            Some(SpecialUse::Drafts)
        );
        assert_eq!(SpecialUse::resolve_special_use(&plain, "INBOX.报表"), None);
    }

    #[test]
    fn imap_flags_map_to_bits() {
        let bits = msg_flags::from_imap(&["\\Seen".into(), "\\Flagged".into()]);
        assert_eq!(bits, msg_flags::SEEN | msg_flags::FLAGGED);
        assert_eq!(msg_flags::from_imap(&["$Forwarded".into()]), msg_flags::FORWARDED);
    }

    #[test]
    fn address_display_shapes() {
        let a = Address { name: Some("张三".into()), email: "z@x.com".into() };
        assert_eq!(a.to_display(), "张三 <z@x.com>");
        let b = Address { name: Some("  ".into()), email: "a@b".into() };
        assert_eq!(b.to_display(), "a@b");
    }

    #[test]
    fn folder_sync_state_json_roundtrip() {
        let s = FolderSyncState { last_full_sync_at: Some(1), ..Default::default() };
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<FolderSyncState>(&j).unwrap(), s);
        assert_eq!(serde_json::from_str::<FolderSyncState>("{}").unwrap(), FolderSyncState::default());
    }

    #[test]
    fn now_epoch_ms_is_reasonable() {
        let now = now_epoch_ms();
        // 2026-01-01 UTC 之后，2300 年之前（防时钟乱写，宽区间）
        assert!(now > 1_767_225_600_000 && now < 10_413_796_800_000);
    }

    #[test]
    fn tables_v1_lists_twelve() {
        assert_eq!(TABLES_V1.len(), 12);
    }
}

// UniFFI 脚手架（支撑 crate：jmail-api 通过 `uniffi_reexport_scaffolding!()` 合并进同一绑定产物）。
uniffi::setup_scaffolding!();
