//! UniFFI Record / 回调接口定义（绑定层契约，统一标识 口径）。

use jmail_model::{AuthType, FetchState, Provider, Security, SpecialUse};
use serde::{Deserialize, Serialize};

/// 添加账户入参（手动 IMAP/SMTP 配置；OAuth 填 auth_type=oauth2 + 占位 host 由 providers 表 开发阶段 接管）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountConfig {
    pub provider: Provider,
    pub auth_type: AuthType,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<i64>,
    pub imap_security: Option<Security>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i64>,
    pub smtp_security: Option<Security>,
    /// POP3 接收侧（schema v9，相关改进）：`provider = POP3` 时必填；
    /// 其余提供方留 `None`。与 imap/smtp 独立，避免端口混用。
    pub pop3_host: Option<String>,
    pub pop3_port: Option<i64>,
    pub pop3_security: Option<Security>,
    pub sync_window_days: i64,
}

/// 会话列表/搜索结果投影。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ThreadSummaryRecord {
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
    /// 开发阶段 相关改进：星标（flags & msg_flags::FLAGGED，IMAP \Flagged 对齐；
    /// 前端列表星标图标 / 右键菜单开关 / 「仅看星标」过滤直接消费）。
    pub starred: bool,
    /// 最新邮件附件标记（相关改进 曲别针）。
    pub has_attachments: bool,
    /// 相关改进：最新邮件总大小（解码后总字节 = 正文 + 附件；列表项展示）。
    pub total_size: i64,

}

/// 文件夹投影。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FolderRecord {
    pub id: i64,
    pub account_id: i64,
    pub remote_name: String,
    pub display_name: String,
    pub special_use: Option<SpecialUse>,
    pub uidvalidity: i64,
    pub last_uid: i64,
    pub is_synced: bool,
    /// 开发阶段 相关改进：父文件夹（嵌套树；None = 顶层）。
    pub parent_id: Option<i64>,
    /// 开发阶段 相关改进：默认五文件夹保护（不可删/不可改远端名）。
    pub is_protected: bool,
    /// 相关改进：LIST 分隔符（None = NIL 无层级）。
    pub delimiter: Option<String>,
    /// 相关改进：false = `\Noselect`/虚拟容器（不可 SELECT，仅作容器）。
    pub is_selectable: bool,
    /// 相关改进：`\Noinferiors`（不得再有子文件夹）。
    pub is_no_inferiors: bool,
}

/// 全端统一文件夹排序 rank（语义角色驱动，不看本地化名称）：
/// 收件箱 0 → 草稿箱 1 → 已发送 2 → 已删除 3 → 垃圾箱 4 → 其他 5。
///
/// 其余 special-use（Archive/All/Flagged/Important）与普通自定义夹同为 rank 5；
/// 同 rank 保持输入顺序（= store 的 `ORDER BY sort_order, id`，即服务器 LIST 原序）。
pub fn folder_sort_rank(special_use: Option<SpecialUse>) -> u8 {
    match special_use {
        Some(SpecialUse::Inbox) => 0,
        Some(SpecialUse::Drafts) => 1,
        Some(SpecialUse::Sent) => 2,
        Some(SpecialUse::Trash) => 3,
        Some(SpecialUse::Junk) => 4,
        Some(SpecialUse::Archive | SpecialUse::All | SpecialUse::Flagged | SpecialUse::Important) | None => 5,
    }
}

/// 共享稳定排序：按 [`folder_sort_rank`] 重排，同 rank 保持原相对顺序。
/// 仅调整 Vec 中元素位置，不改任何字段（id/remote_name/parent_id 等原样保留）。
pub fn sort_folder_records(folders: &mut [FolderRecord]) {
    folders.sort_by_key(|f| folder_sort_rank(f.special_use));
}

/// 附件投影（id = attachment 表 rowid，download_attachment 定位用）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AttachmentRecord {
    pub id: i64,
    pub filename: String,
    pub mime_type: String,
    pub size: i64,
    pub content_id: Option<String>,
    pub is_inline: bool,
}

/// 附件下载回执（相关改进）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AttachmentSaved {
    pub saved_path: String,
    pub size: i64,
    pub sha256: String,
}

/// store Attachment → UniFFI 投影（part_path/cte 为 core 内部下载依据，不出 FFI 面）。
pub fn attachment_record_from(a: jmail_model::Attachment) -> AttachmentRecord {
    AttachmentRecord {
        id: a.id,
        filename: a.filename,
        mime_type: a.mime_type,
        size: a.size,
        content_id: a.content_id,
        is_inline: a.is_inline,
    }
}

/// 账户摘要（list_accounts 门面投影；开发阶段 缺口 #1）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountSummaryRecord {
    pub id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub provider: Provider,
    pub auth_type: AuthType,
    pub is_enabled: bool,
}

/// 连接测试结果（test_connection 门面用例；IMAP/SMTP 分探 + 20s 超时，开发阶段 缺口 #2）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConnectionTestRecord {
    pub imap_ok: bool,
    pub smtp_ok: bool,
    pub imap_detail: String,
    pub smtp_detail: String,
}

/// 发件队列项投影（list_outbox / get_outbox_item，开发阶段 缺口 #6/#7）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OutboxRecord {
    pub id: i64,
    pub account_id: i64,
    pub state: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub next_retry_at: Option<i64>,
    pub scheduled_at: Option<i64>,
    pub sent_message_id: Option<i64>,
    pub recipients: Vec<String>,
}

/// 开发阶段 相关改进：邮件统计（账号级聚合 + 各文件夹表格行）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FolderStatRow {
    pub folder_id: i64,
    pub name: String,
    pub messages: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FolderStatsRecord {
    pub account_id: i64,
    /// 账号邮件总数（orphaned=0）。
    pub total_messages: i64,
    /// 库内占用字节（正文 UTF-8 字节 + 附件解码字节和；blobs 另存不在本轮口径）。
    pub total_bytes: i64,
    /// 各文件夹表格（folder 顺序）。
    pub folders: Vec<FolderStatRow>,
}

/// 开发阶段 相关改进：全部已读回执。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MarkFolderReadRecord {
    /// 本地批量置 SEEN 的行数。
    pub affected: i64,
    /// 是否已同步远端（本轮 = false，UID STORE 批量直发留 开发阶段 回放后切换）。
    pub remote_synced: bool,
}

/// 开发阶段 相关改进：导入 .eml 单文件载荷（文件名 + 原始字节）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportEmlFile {
    pub name: String,
    pub raw: Vec<u8>,
}

/// 开发阶段 相关改进：导入回执。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportEmlsRecord {
    /// 成功入库条数。
    pub imported: u32,
    /// 解析/入库失败的文件名列表。
    pub failed: Vec<String>,
}

/// 账户删除回执（delete_account；默认软删可恢复，purge=true 级联清理，开发阶段 缺口 #5）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountDeleteReport {
    /// soft_deleted | purged | not_found
    pub mode: String,
    /// purge 时实际删除的 blob 文件数（含 raw MIME/HTML part/附件）
    pub blob_files_removed: i64,
}

/// 邮件投影（列表为头部级投影；`get_message` 带正文与附件）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MessageRecord {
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
    pub fetch_state: FetchState,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub orphaned: bool,
    /// 净化后 HTML 正文（body_html_ref 读出经 ammonia 白名单净化；无 HTML part = None；
    /// 原始 HTML 不出 FFI 面，开发阶段 缺口 #8）
    pub safe_html: Option<String>,
    /// 反钓鱼风险位（相关改进：整封级风险标记随详情出 FFI，前端链接确认框警示）。
    pub risk_flags: i64,
    /// `Authentication-Results` 头原文（core-cap：反钓鱼判定依据出 FFI，前端「验证详情」可展示）。
    pub auth_results: Option<String>,
    /// 相关改进：邮件总大小（解码后总字节 = 正文 UTF-8 字节 + 附件解码字节和；
    /// message_record_from 投影为正文字节，get_message 叠加附件 size——阅读窗/
    /// 原文按钮左侧与附件区标题右侧展示口径）。
    pub total_size: i64,
    pub attachments: Vec<AttachmentRecord>,
    /// 端到端加密标记（开发阶段 v1.1；get_message 详情级检测 RFC 3156/inline PGP MESSAGE）。
    pub is_encrypted: bool,
    /// 自动解密正文（本账号私钥已在钥匙环且无口令时 get_message 即解；口令保护 = None，
    /// 前端提示输入口令后走 decrypt_message）。
    pub pgp_body_text: Option<String>,
    /// 签名徽章状态（verified=✓ / invalid=⚠ / unsigned=无 / unverified=有签名未验）。
    pub pgp_signature_state: Option<String>,
    /// 验签通过时的签名者指纹。
    pub pgp_signer_fingerprint: Option<String>,
    /// true = 加密且需口令（pgp_body_text 为空时前端弹解锁框走 decrypt_message）。
    pub pgp_locked: bool,
}

/// 撰写/发送入参。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ComposeInput {
    pub account_id: i64,
    pub identity_id: Option<i64>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: Option<String>,
    pub body_text: String,
    /// **HTML 正文（相关改进）**：`Some` 且非空白 → 发送走 `multipart/alternative`
    /// （text/plain = `body_text` 兜底，text/html = 本字段）；`None`/空白 = 纯文本
    /// 发送（原字节口径不变）。草稿同存（draft.body_html_ref → blobs）。
    /// 注：撰写页切 HTML 模式时 `body_text` 仍必须给（去标签兜底），core 不做反向填充。
    pub body_html: Option<String>,
    /// 定时发送（相关改进 P1①）：UTC epoch ms；None = 立即发送（原语义）。
    /// Some(t) 时 send_mail 只入队不投递（process_outbox 到点才发）。
    pub scheduled_at: Option<i64>,
    /// 端到端加密（开发阶段 v1.1）：true = 逐收件人匹配联系人/钥匙环公钥（contact.pgp_pubkey
    /// 优先，pgp_key.key_armored 兜底）→ RFC 3156 multipart/encrypted 发送；
    /// 有收件人无公钥时按 pgp 缺钥策略（默认明文发送，可设 reject 拒绝）。
    pub encrypt: bool,
}

/// 发送回执（outbox 状态机当前态）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SendReceipt {
    pub outbox_id: i64,
    /// sent | retrying | failed（queuing 由调用方轮询 process_outbox）
    pub state: String,
    /// 本地 Sent 副本 rowid（无副本 = -1）
    pub message_row_id: i64,
    pub detail: String,
}

/// 外发附件（相关改进）：base64 编码字节随门面入参传递（Windows 壳侧
/// rfd 读文件后 b64；解码在门面内完成）。**FFI 面新增 Record，不改既有
/// ComposeInput 签名**——既有方法 checksum 不变，Android 绑定（jmail_api.kt）
/// 待下波移动端波次重生成（本波 Windows 直链 Rust 零影响）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MailAttachment {
    pub filename: String,
    pub mime_type: String,
    pub data_b64: String,
}

/// 同步进度事件。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncEventRecord {
    pub account_id: i64,
    /// Started | FolderStarted | FolderSynced | MessageFetched | Completed | Failed
    pub kind: String,
    pub folder: Option<String>,
    pub detail: String,
}

/// 一轮同步报告。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncReport {
    pub pulled_new: i64,
    pub flags_updated: i64,
    pub orphaned: i64,
    /// 同步收尾时库内待处理的冲突操作总数（core-cap；`list_conflicts` 同口径，
    /// 前端「N 项冲突待处理」入口数据面）。
    pub conflict_count: i64,
}

/// 同步进度回调（Kotlin/ArkTS 侧实现注入；Rust 测试亦可实现）。
#[uniffi::export(callback_interface)]
pub trait SyncProgressCallback: Send + Sync {
    fn on_event(&self, event: SyncEventRecord);
}

// ── 相关改进（开发阶段）：规则 / PGP / 设备 DTO ────────────────────────────────

/// 规则条件（设置页入参；落库序列化为 conditions_json 数组）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct RuleConditionSpec {
    /// subject | from | to | has_attachment | risk_flags（jmail-rules::condition_fields）
    pub field: String,
    /// contains | equals | starts_with | is_set（condition_fields::OPS）
    pub op: String,
    pub value: Option<String>,
}

/// 规则动作（设置页入参；落库序列化为 actions_json 数组）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct RuleActionSpec {
    /// move_to_folder | mark_read | mark_starred | add_label | delete_local | notify
    /// （jmail-rules::action_kinds）
    pub kind: String,
    /// move_to_folder = 目标 folder rowid 字符串；add_label = label id；其余 None。
    pub param: Option<String>,
}

/// 规则新建/更新入参（create_rule / update_rule 共用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct RuleInput {
    /// None = 全局规则（rule.account_id NULL）。
    pub account_id: Option<i64>,
    pub name: String,
    /// 数值小者先执行。
    pub priority: i64,
    /// incoming | manual | both。
    pub trigger: String,
    /// 全部条件 AND。
    pub conditions: Vec<RuleConditionSpec>,
    /// 依序执行。
    pub actions: Vec<RuleActionSpec>,
    /// 命中后短路后续规则。
    pub stop_processing: bool,
}

/// 规则投影（list_rules / create_rule / update_rule / get_rule 返回）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct RuleRecord {
    pub id: i64,
    pub account_id: Option<i64>,
    pub name: String,
    pub priority: i64,
    pub enabled: bool,
    pub trigger: String,
    pub conditions: Vec<RuleConditionSpec>,
    pub actions: Vec<RuleActionSpec>,
    pub stop_processing: bool,
}

/// PGP 密钥对生成回执（pgp_generate_keypair；私钥仅本次返回，core 不落库）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpKeypairGenerated {
    pub email: String,
    /// 规范化 ASCII armor 公钥。
    pub public_armored: String,
    /// ASCII armor 私钥（用户自行导入/备份；core 不持久化）。
    pub secret_armored: String,
    /// 主键指纹 hex（40 位）。
    pub fingerprint: String,
}

/// PGP 公钥导入回执（pgp_import_public_key；upsert 语义）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpKeyImported {
    pub email: String,
    pub fingerprint: String,
    /// manual | autocrypt。
    pub source: String,
    /// true = 覆盖了已有公钥（TOFU 更新）；false = 新建。
    pub replaced: bool,
}

/// PGP 联系人公钥投影（pgp_list_keys / pgp_get_key 返回）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpKeyRecord {
    pub id: i64,
    pub email: String,
    pub key_armored: String,
    pub fingerprint: String,
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Autocrypt 头解析回执（pgp_parse_autocrypt）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AutocryptParsed {
    pub addr: String,
    /// keydata base64 原文（去折行空白）。
    pub keydata_base64: String,
    /// mutual | nopreference | ""（缺省）。
    pub prefer_encrypt: String,
    /// keydata 解析出的公钥指纹（畸形 keydata 直接报错，不返回半成品）。
    pub key_fingerprint: String,
}

/// PGP 解密回执（pgp_decrypt_text）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpDecrypted {
    pub content: String,
    /// verified | unsigned | unverified。
    pub signature_state: String,
    /// 验签通过时的签名者指纹。
    pub signer_fingerprint: Option<String>,
}

/// 设备投影（list_devices 返回）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeviceRecord {
    pub id: i64,
    pub account_id: i64,
    pub device_id: String,
    pub device_name: String,
    pub is_active: bool,
    pub first_seen: i64,
    pub last_seen: i64,
}

/// 设备注册回执（register_device；超出上限时挤最旧设备下线）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeviceRegisterReport {
    /// 本次注册的设备（upsert 后）。
    pub device: DeviceRecord,
    /// 本次实际执行后该账号的活跃设备数。
    pub active_count: i64,
    /// 被挤下线的设备 device_id（未超上限 = None）。
    pub revoked_device_id: Option<String>,
    /// true = 本次触发了挤下线。
    pub revoked_any: bool,
}

/// 通讯录联系人投影（开发阶段 v1.1：contact 表；前端通讯录 Tab / 联系人编辑）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContactRecord {
    pub id: i64,
    pub account_id: i64,
    pub email: String,
    pub display_name: Option<String>,
    /// true = 已录入公钥（列表徽章；可加密发送）。
    pub has_pgp_key: bool,
    /// 公钥指纹 hex（未录入 = None）。
    pub pgp_fingerprint: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 加密邮件解密回执（decrypt_message；口令保护邮件解锁通道）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpMessageDecrypted {
    pub message_id: i64,
    /// 解密后正文（内层 MIME 解出的纯文本）。
    pub body_text: String,
    /// 内层主题（RFC 3156 外层主题保留；内层若有主题一并返回）。
    pub subject: Option<String>,
    /// verified（✓）| invalid（⚠）| unsigned | unverified。
    pub signature_state: String,
    pub signer_fingerprint: Option<String>,
}

/// 收件人加密就绪检查（send_mail 前置预检，撰写窗提示「N/M 可加密」）。
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PgpRecipientCheck {
    /// 全部收件人都有公钥（可整封加密）。
    pub all_covered: bool,
    /// 有公钥的收件人地址。
    pub covered: Vec<String>,
    /// 无公钥的收件人地址（按缺钥策略决定明文/拒绝）。
    pub missing: Vec<String>,
}

// ── core-cap 新增：按需取正文 / 标签 / 稍后处理 / 冲突 / 身份 / 定时 / 备份 ──

/// 按需补拉后的正文投影（`get_message_body`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SanitizedBody {
    pub message_id: i64,
    /// 纯文本正文（已过存量源文修复 / CSS 残留清洗投影）。
    pub body_text: String,
    /// 净化后 HTML（ammonia 白名单；无 HTML part = None）。
    pub safe_html: Option<String>,
    /// 拉取后的抓取状态（full = 已补拉成功；header_only = 仅头部）。
    pub fetch_state: FetchState,
    /// 邮件总大小（正文字节 + 附件解码字节和，相关改进 同口径）。
    pub total_size: i64,
}

/// 标签投影（`list_labels` / `create_label`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LabelRecord {
    pub id: i64,
    pub account_id: i64,
    pub name: String,
    pub color: Option<String>,
}

/// 稍后处理记录（`list_snoozed`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SnoozeRecord {
    pub thread_id: i64,
    pub account_id: i64,
    /// 到期 UTC epoch ms（到期自动回归会话列表）。
    pub snoozed_until: i64,
    pub subject: String,
    pub from_text: String,
    pub message_count: i64,
    pub unread_count: i64,
}

/// 冲突操作投影（`list_conflicts`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ConflictRecord {
    /// sync_op rowid（`resolve_conflict(op_id, …)` 的键）。
    pub op_id: i64,
    pub account_id: i64,
    pub folder_id: Option<i64>,
    pub message_id: Option<i64>,
    /// flags | move | delete | append。
    pub op_type: String,
    /// 本地意图载荷（JSON 原文，前端展示「本地值 vs 远端值」依据）。
    pub payload_json: String,
    pub attempts: i64,
    pub created_at: i64,
}

/// 冲突裁决侧（本地 / 远端）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum KeepSide {
    /// 保本地：op 重置 pending，下次同步以本地意图重推。
    Local,
    /// 保远端：op 标记 done，丢弃本地意图（服务端状态为准）。
    Remote,
}

/// 发件身份投影（`list_identities` / `upsert_identity`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct IdentityRecord {
    pub id: i64,
    pub account_id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub reply_to: Option<String>,
    pub signature_html: Option<String>,
    pub signature_text: Option<String>,
    pub is_default: bool,
}

/// 身份新建/更新入参（`id = None` → 新建）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct IdentityInput {
    pub id: Option<i64>,
    pub account_id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub reply_to: Option<String>,
    pub signature_html: Option<String>,
    pub signature_text: Option<String>,
    /// true = 置为该账号默认身份（同账号其他身份自动降级）。
    pub is_default: bool,
}

/// 定时发送项投影（`list_scheduled`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledRecord {
    /// outbox rowid（`cancel_scheduled` 键）。
    pub outbox_id: i64,
    pub account_id: i64,
    /// 主题（从落盘 MIME 头段解析；解析不到 = None）。
    pub subject: Option<String>,
    pub recipients: Vec<String>,
    pub scheduled_at: i64,
    /// queued | retrying。
    pub state: String,
    pub attempts: i64,
}

/// 草稿投影（`list_drafts`，相关改进 core 侧）。
///
/// draft 表只存 `body_ref`（正文在 blobs，逐文件 AEAD，分级加密）与
/// `recipients_json`/`cc_json`/`bcc_json`（地址数组的 JSON 串）——没有正文字段。
/// 因此本投影由门面组装：`body_text` 从 blob 读回（与 `get_message` 的
/// `body_html_ref` 读法同源）、收件人三态从 JSON 反序列化（与 `save_draft` /
/// `update_draft` 写入口径严格对称）。UI 侧不再需要二次读 blob。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct DraftRecord {
    pub id: i64,
    pub account_id: i64,
    /// 发件身份（None = 账号默认身份）。
    pub identity_id: Option<i64>,
    pub subject: Option<String>,
    /// 纯文本正文（body_ref → blobs 读出；无正文或 blob 缺失/损坏 = 空串）。
    pub body_text: String,
    /// HTML 正文（相关改进；draft.body_html_ref → blobs 读出；None = 纯文本草稿）。
    #[serde(default)]
    pub body_html: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    /// 最后编辑时间（UTC epoch ms；列表按此倒序）。
    pub updated_at: i64,
    pub created_at: i64,
}

/// 备份清单里的单表条目数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct BackupItemCount {
    pub table: String,
    pub count: i64,
}

/// 备份清单（manifest.json 的 FFI 投影）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    /// 生成备份时的 schema 版本（restore 时严格比对）。
    pub schema_version: i64,
    /// 生成备份时的 core 版本（`env!("CARGO_PKG_VERSION")`）。
    pub core_version: String,
    /// 生成时间（UTC epoch ms）。
    pub created_at: i64,
    /// 各表条目数（item counts）。
    pub counts: Vec<BackupItemCount>,
}

/// 恢复回执（`restore`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    /// 备份清单（恢复来源）。
    pub manifest: BackupManifest,
    /// 恢复的 blob 文件数。
    pub blobs_restored: i64,
    /// 恢复后库内邮件行数（校验用）。
    pub messages: i64,
    /// true = 中途失败已回滚到恢复前状态（此时其余字段为回滚后的现状）。
    /// 注意：**仅当 `rollback_errors` 为空**时回滚才算完整；回滚本身失败时
    /// `restore` 直接返回 Err（fatal），不会以 `rolled_back = true` 伪装成功。
    pub rolled_back: bool,
    /// 回滚过程中逐步收集的错误（P1-3：旧实现 `let _ =` 全吞）。空 = 干净回滚。
    pub rollback_errors: Vec<String>,
    /// 明确错误码（P1-5 折衷路径）：`cross_device_unsupported` = 备份包内的库
    /// 不是本机 db_key 加密的（疑似跨设备/跨平台备份）。None = 无此类错误。
    pub error_code: Option<String>,
    /// 错误码对应的人读文案（仅 `error_code` 非空时有值）。
    pub error_message: Option<String>,
}

// ── 转换 ────────────────────────────────────────────────

/// 存量数据读取兜底（相关改进 ③）：开发阶段 修复前入库的 encoded-word 原文
/// 在读取投影时二次解码（新数据已解码，decode 为幂等恒等变换之外仅在含
/// encoded-word 骨架时触发）。
fn maybe_decode_legacy(s: String) -> String {
    if jmail_mail::has_encoded_words(&s) {
        jmail_mail::decode_rfc2047(&s)
    } else {
        s
    }
}

/// 存量 MIME 源文 body_text 读取兜底（相关改进 开发阶段 返工）：
/// `looks_like_mime_body` 命中（TEXT 段原文 / 完整 RFC822 误存）→ 完整二次
/// 解析（剥外层头 + multipart 展平 + base64/QP + charset）。纯文本幂等原样。
/// 开发阶段 只在 get_message 单点兜底且探测窗口过窄（验收方 实测回归根因）——开发阶段 收敛到
/// `message_record_from` 单点，get_message/list_messages/list_thread_messages
/// 三条投影路径全覆盖。
fn maybe_reparse_body(body_text: String) -> String {
    if jmail_mail::looks_like_mime_body(&body_text) {
        jmail_mail::reparse_legacy_body(&body_text).text
    } else {
        body_text
    }
}

/// 存量 snippet 读取兜底（列表/搜索投影）：snippet 若仍是源文形态（开发阶段 入库
/// 派生），从解析后正文重截取——列表摘要绝不出现 boundary/CTE 头。
/// `fallback_body` 为已知已解析正文（可为空：snippet 自身即源文时直接二次解析）。
fn maybe_repair_snippet(snippet: String, fallback_body: &str) -> String {
    if !jmail_mail::looks_like_mime_body(&snippet) {
        return snippet;
    }
    let source = if !fallback_body.is_empty() && !jmail_mail::looks_like_mime_body(fallback_body) {
        fallback_body.to_string()
    } else {
        jmail_mail::reparse_legacy_body(&snippet).text
    };
    jmail_store::dao::derive_snippet(&source)
}

/// 文件夹 display_name 兜底（相关改进）：存量行 display_name 仍是
/// modified UTF-7 原编码（开发阶段 前入库）→ 读取时解码；remote_name 永不改动。
pub(crate) fn maybe_decode_folder_display(display_name: String) -> String {
    if jmail_mail::looks_like_modified_utf7(&display_name) {
        jmail_mail::decode_modified_utf7(&display_name)
    } else {
        display_name
    }
}

pub fn thread_record_from(t: jmail_store::ThreadSummary) -> ThreadSummaryRecord {
    ThreadSummaryRecord {
        thread_id: t.thread_id,
        account_id: t.account_id,
        last_message_id: t.last_message_id,
        subject: t.subject.map(|s| maybe_decode_legacy(s)),
        from_text: maybe_decode_legacy(t.from_text),
        // 开发阶段：源文 snippet 修复在 DAO 投影层完成（repair_legacy_snippets——
        // 折叠单行 snippet 无法直接解析，必须回原文恢复），此处直传。
        snippet: t.snippet,
        last_at: t.last_at,
        unread_count: t.unread_count,
        message_count: t.message_count,
        is_pinned: t.is_pinned,
        is_muted: t.is_muted,
        flags: t.flags,
        // 开发阶段 相关改进：星标投影（DAO 层已按 FLAGGED 位判好）
        starred: t.starred,
        // 相关改进：曲别针数据字段（列表投影补齐）
        has_attachments: t.has_attachments,
        // 相关改进：总大小（DAO 投影：正文解码字节 + 附件解码字节和）
        total_size: t.total_size,
    }
}

pub fn message_record_from(m: jmail_model::Message) -> MessageRecord {
    let body_text = maybe_reparse_body(m.body_text);
    // 相关改进：正文字节先算（move 前取 len）
    let body_bytes = body_text.len() as i64;
    MessageRecord {
        id: m.id,
        account_id: m.account_id,
        folder_id: m.folder_id,
        uid: m.uid,
        message_id_header: m.message_id,
        subject: m.subject.map(|s| maybe_decode_legacy(s)),
        from_text: maybe_decode_legacy(m.from_text),
        recipients: maybe_decode_legacy(m.recipients),
        snippet: maybe_repair_snippet(m.snippet_text, &body_text),
        body_text,
        flags: m.flags,
        has_attachments: m.has_attachments,
        fetch_state: m.fetch_state,
        sent_at: m.sent_at,
        received_at: m.received_at,
        orphaned: m.orphaned,
        safe_html: None,
        risk_flags: m.risk_flags,
        auth_results: m.auth_results,
        // 相关改进：列表级投影附件为空 → 此处为正文字节；get_message
        // 在填入 attachments 后叠加附件 size 得全量口径。
        total_size: body_bytes,
        attachments: Vec::new(),
        // 开发阶段 v1.1：列表投影不读 blob → 加密检测在 get_message 详情级覆写
        is_encrypted: false,
        pgp_body_text: None,
        pgp_signature_state: None,
        pgp_signer_fingerprint: None,
        pgp_locked: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 相关改进 ③：存量 encoded-word 原文读取投影解码（投影函数直测）。
    #[test]
    fn legacy_encoded_words_decoded_on_read_projection() {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode("腾讯成功助手".as_bytes());
        assert_eq!(maybe_decode_legacy(format!("=?utf-8?B?{b64}?=")), "腾讯成功助手");
        assert_eq!(
            maybe_decode_legacy("=?utf-8?B?VGVuY2VudA==?= <info8@example.test>".into()),
            "Tencent <info8@example.test>"
        );
        // 已解码数据幂等不变
        assert_eq!(maybe_decode_legacy("普通中文主题".into()), "普通中文主题");
    }

    /// 相关改进 ③：存量 MIME 源文 body 读取兜底展平。
    #[test]
    fn legacy_mime_source_body_reparsed_shape() {
        let src = "--B\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n正文A\r\n--B--\r\n";
        assert!(jmail_mail::looks_like_mime_body(src));
        assert_eq!(jmail_mail::text_from_body_section(src.as_bytes()), "正文A");
        assert!(!jmail_mail::looks_like_mime_body("普通正文，非 MIME"));
    }

    // ── 开发阶段（相关改进 返工 / 相关改进）────────────────────────────

    /// 开发阶段 ④：源文 body + 源文 snippet → message_record_from 投影后正文可读、
    /// snippet 无 boundary（验收方 实测回归锁定：列表 snippet 是 boundary 源文）。
    #[test]
    fn w6_message_record_reparses_body_and_repairs_snippet() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let section = format!(
            "--NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{0}\r\n\
             --NextPart_62ED1830_124192C8_3B325958--\r\n",
            b64("开发阶段 阅读窗正文：这是解析后的纯文本内容。")
        );
        let mut msg = jmail_model::Message::default();
        msg.id = 1;
        msg.body_text = section.clone();
        // 模拟 开发阶段 存量：snippet = 源文空白折叠截取（含 boundary）
        msg.snippet_text = section.split_whitespace().collect::<Vec<_>>().join(" ");
        let rec = message_record_from(msg);
        assert!(rec.body_text.contains("解析后的纯文本内容"), "body: {}", rec.body_text);
        assert!(!rec.body_text.contains("NextPart"), "body 无 boundary");
        assert!(!rec.snippet.contains("NextPart"), "snippet 无 boundary: {}", rec.snippet);
        assert!(!rec.snippet.contains("Content-Type"), "snippet 无 MIME 头");
        assert!(rec.snippet.contains("阅读窗正文"), "snippet 来自正文: {}", rec.snippet);
        // 干净数据幂等：正文/snippet 不变形
        let mut clean = jmail_model::Message::default();
        clean.id = 2;
        clean.body_text = "已是干净正文".into();
        clean.snippet_text = "已是干净正文".into();
        let rec2 = message_record_from(clean);
        assert_eq!(rec2.body_text, "已是干净正文");
        assert_eq!(rec2.snippet, "已是干净正文");
    }

    /// 开发阶段：thread 投影 snippet 兜底在 DAO 层（repair_legacy_snippets，
    /// 折叠单行 snippet 必须回原文恢复）——测试见 jmail-store
    /// `r006w6_list_threads_repairs_legacy_source_snippet`。
    #[test]
    fn w6_thread_record_repairs_snippet() {
        // DAO 修复后的干净 snippet 直传投影（契约锁定）
        let t = jmail_store::ThreadSummary {
            thread_id: 1,
            account_id: 1,
            last_message_id: 1,
            subject: Some("主题".into()),
            from_text: "a@b.c".into(),
            snippet: "会话摘要正文示例（已由 DAO 修复）".into(),
            last_at: 0,
            unread_count: 0,
            message_count: 1,
            is_pinned: false,
            is_muted: false,
            flags: 0,
            starred: false,
            has_attachments: true,
            total_size: 2048,
        };
        let rec = thread_record_from(t);
        assert!(rec.snippet.contains("会话摘要正文示例"));
        assert!(rec.has_attachments, "相关改进：列表投影透传附件标记");
        assert_eq!(rec.total_size, 2048, "相关改进：列表投影透传总大小");
    }

    /// 开发阶段 相关改进：starred 投影契约锁定（flags & FLAGGED 位 → 布尔
    /// 直传前端；两态 + 组合位）。
    #[test]
    fn w21_thread_record_starred_projection() {
        let base = |flags: i64, starred: bool| jmail_store::ThreadSummary {
            thread_id: 1,
            account_id: 1,
            last_message_id: 1,
            subject: Some("t".into()),
            from_text: "a@b.c".into(),
            snippet: String::new(),
            last_at: 0,
            unread_count: 0,
            message_count: 1,
            is_pinned: false,
            is_muted: false,
            flags,
            starred,
            has_attachments: false,
            total_size: 0,
        };
        let rec_on = thread_record_from(base(jmail_model::msg_flags::FLAGGED, true));
        assert!(rec_on.starred, "星标位 → starred=true");
        let rec_off = thread_record_from(base(jmail_model::msg_flags::SEEN, false));
        assert!(!rec_off.starred, "无 FLAGGED 位 → starred=false");
        let rec_mix = thread_record_from(base(
            jmail_model::msg_flags::SEEN | jmail_model::msg_flags::FLAGGED,
            true,
        ));
        assert!(rec_mix.starred, "组合位下 FLAGGED 命中");
    }

    /// 开发阶段（相关改进）：display_name modified UTF-7 兜底解码 + remote_name 不动。
    #[test]
    fn w6_folder_display_decoded_remote_untouched() {
        assert_eq!(
            maybe_decode_folder_display("&UXZO1mWHTvZZOQ-".into()),
            "其他文件夹",
            "验收方 截图同款乱码解码"
        );
        assert_eq!(maybe_decode_folder_display("Sent Messages".into()), "Sent Messages");
        assert_eq!(maybe_decode_folder_display("收件箱".into()), "收件箱");
    }
}

#[cfg(test)]
mod folder_sort_shared_tests {
    use super::*;

    fn f(id: i64, account_id: i64, remote_name: &str, su: Option<SpecialUse>) -> FolderRecord {
        FolderRecord {
            id,
            account_id,
            remote_name: remote_name.to_string(),
            display_name: remote_name.to_string(),
            special_use: su,
            uidvalidity: 1,
            last_uid: 0,
            is_synced: false,
            parent_id: None,
            is_protected: su.is_some(),
            delimiter: Some("/".into()),
            is_selectable: true,
            is_no_inferiors: false,
        }
    }

    fn names(v: &[FolderRecord]) -> Vec<&str> {
        v.iter().map(|x| x.remote_name.as_str()).collect()
    }

    /// 标准五顺序固定：收件箱 → 草稿箱 → 已发送 → 已删除 → 垃圾箱（语义角色驱动）。
    #[test]
    fn five_standards_fixed_order() {
        let mut v = vec![
            f(1, 1, "垃圾", Some(SpecialUse::Junk)),
            f(2, 1, "已删除", Some(SpecialUse::Trash)),
            f(3, 1, "已发送", Some(SpecialUse::Sent)),
            f(4, 1, "草稿箱", Some(SpecialUse::Drafts)),
            f(5, 1, "收件箱", Some(SpecialUse::Inbox)),
        ];
        sort_folder_records(&mut v);
        assert_eq!(
            v.iter().map(|x| x.special_use).collect::<Vec<_>>(),
            vec![
                Some(SpecialUse::Inbox),
                Some(SpecialUse::Drafts),
                Some(SpecialUse::Sent),
                Some(SpecialUse::Trash),
                Some(SpecialUse::Junk),
            ]
        );
    }

    /// 缺标准夹跳过、不补假项。
    #[test]
    fn missing_standards_skipped_no_fakes() {
        let mut v = vec![
            f(1, 1, "已发送", Some(SpecialUse::Sent)),
            f(2, 1, "收件箱", Some(SpecialUse::Inbox)),
            f(3, 1, "自定义", None),
        ];
        sort_folder_records(&mut v);
        assert_eq!(v.len(), 3, "条目数不变、不补假项");
        assert_eq!(
            names(&v),
            vec!["收件箱", "已发送", "自定义"],
            "缺草稿/已删除/垃圾箱时直接跳过"
        );
    }

    /// 额外 special-use（Archive/All/Flagged/Important）与自定义同处 rank 5，
    /// 按输入（服务器 LIST）原序，不额外前移、不按字母排。
    #[test]
    fn extra_special_use_stays_in_server_order_tail() {
        let mut v = vec![
            f(1, 1, "Archive", Some(SpecialUse::Archive)),
            f(2, 1, "Zeta", None),
            f(3, 1, "Alpha", None),
            f(4, 1, "All", Some(SpecialUse::All)),
            f(5, 1, "Important", Some(SpecialUse::Important)),
            f(6, 1, "Flagged", Some(SpecialUse::Flagged)),
            f(7, 1, "Junk", Some(SpecialUse::Junk)),
            f(8, 1, "INBOX", Some(SpecialUse::Inbox)),
        ];
        sort_folder_records(&mut v);
        assert_eq!(
            names(&v),
            vec![
                "INBOX", "Junk", "Archive", "Zeta", "Alpha", "All", "Important", "Flagged"
            ]
        );
    }

    /// 两账号各自保持自己的服务器原序，不跨账号套用。
    #[test]
    fn custom_order_is_per_account() {
        let mut a = vec![
            f(1, 1, "A-custom-1", None),
            f(2, 1, "INBOX", Some(SpecialUse::Inbox)),
            f(3, 1, "A-custom-2", None),
        ];
        let mut b = vec![
            f(4, 2, "B-custom-2", None),
            f(5, 2, "B-custom-1", None),
            f(6, 2, "INBOX", Some(SpecialUse::Inbox)),
        ];
        sort_folder_records(&mut a);
        sort_folder_records(&mut b);
        assert_eq!(names(&a), vec!["INBOX", "A-custom-1", "A-custom-2"]);
        assert_eq!(names(&b), vec!["INBOX", "B-custom-2", "B-custom-1"]);
        assert_ne!(names(&a)[1..], names(&b)[1..], "账号间自定义顺序互不影响");
    }

    /// 重复标准角色 / 未知角色（None）不丢行、不稳定破坏，同 rank 保持原序。
    #[test]
    fn duplicate_and_unknown_roles_stable_no_loss() {
        let mut v = vec![
            f(10, 1, "INBOX", Some(SpecialUse::Inbox)),
            f(11, 1, "INBOX-dup", Some(SpecialUse::Inbox)),
            f(12, 1, "?", None),
            f(13, 1, "Sent", Some(SpecialUse::Sent)),
            f(14, 1, "weird", None),
        ];
        let before: Vec<FolderRecord> = v.clone();
        sort_folder_records(&mut v);
        assert_eq!(v.len(), 5, "不丢行");
        assert_eq!(names(&v), vec!["INBOX", "INBOX-dup", "Sent", "?", "weird"]);
        // 同 rank 相对顺序保持
        let unknown_after: Vec<i64> = v
            .iter()
            .filter(|x| x.special_use.is_none())
            .map(|x| x.id)
            .collect();
        assert_eq!(unknown_after, vec![12, 14]);
        // 字段（id/remote_name/parent_id 等）逐个不变，仅位置变化
        for orig in &before {
            let now = v.iter().find(|x| x.id == orig.id).expect("id 保留");
            assert_eq!(now, orig, "绝不改动文件夹字段");
        }
    }

    /// 稳定排序：rank 5 内部相对顺序严格不变（含 id/remote_name 不变）。
    #[test]
    fn stable_within_rank_and_fields_unchanged() {
        let mut v = vec![
            f(21, 1, "b", None),
            f(22, 1, "Junk", Some(SpecialUse::Junk)),
            f(23, 1, "a", None),
            f(24, 1, "Trash", Some(SpecialUse::Trash)),
            f(25, 1, "c", None),
            f(26, 1, "Inbox", Some(SpecialUse::Inbox)),
        ];
        let snapshot: Vec<(i64, String, Option<i64>)> = v
            .iter()
            .map(|x| (x.id, x.remote_name.clone(), x.parent_id))
            .collect();
        sort_folder_records(&mut v);
        assert_eq!(names(&v), vec!["Inbox", "Trash", "Junk", "b", "a", "c"]);
        let after: Vec<(i64, String, Option<i64>)> = v
            .iter()
            .map(|x| (x.id, x.remote_name.clone(), x.parent_id))
            .collect();
        assert_eq!(after.len(), snapshot.len());
        for item in &snapshot {
            assert!(after.contains(item), "id/remote_name/parent_id 不变");
        }
    }
}
