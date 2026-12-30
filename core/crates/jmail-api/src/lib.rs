//! # jmail-api
//!
//! 三端唯一门面（本地优先/分层架构）：账户/同步/会话/邮件/搜索/撰写发送 的用例入口，
//! async 用例（UniFFI `async_runtime = "tokio"` → Kotlin suspend）+ 同步进度事件流
//! （tokio mpsc → 回调接口）。UI 层禁止直连 IMAP/SMTP/SQL（架构规范），只经本门面。
//!
//! 绑定通道：
//! - Windows：staticlib 同进程直链（04 §2.1，零 FFI）；
//! - Android：UniFFI → Kotlin（05 §3.1；生成物提交 `core/bindings/android/`，CI 校验同步）；
//! - 鸿蒙：NAPI .so（`aarch64-unknown-linux-ohos` cdylib，06 §4）。
//!
//! ID 口径（统一标识）：UniFFI 侧 i64 rowid；跨端持久引用才用 ULID 字符串；list_threads 命名。

pub mod oauth2;
pub mod ota;
pub mod records;
pub mod stats;
pub mod vip;
/// 兼容别名（2026-12-13 Pro→VIP 改名）：历史路径 `jmail_api::pro::*` 继续可用。
pub use vip as pro;
mod zipstore;
// 相关改进：Windows 专用传输后端（非 UniFFI 面；本地先行异步移动 + 跨账号复制）
mod win_transfer;
pub use win_transfer::{
    CrossAccountCopyFailure, CrossAccountCopyResult, WinMoveAccepted, WinMoveAsyncEvent,
    WinMoveEventCallback,
};

pub use records::{
    AccountConfig, AccountDeleteReport, AccountSummaryRecord, AttachmentRecord, AttachmentSaved,
    AutocryptParsed, BackupItemCount, BackupManifest, ComposeInput, ConflictRecord,
    ConnectionTestRecord, ContactRecord, DeviceRecord,
    DeviceRegisterReport,
    FolderRecord, FolderStatRow, FolderStatsRecord, IdentityInput, IdentityRecord, ImportEmlFile,
    ImportEmlsRecord, KeepSide, LabelRecord,
    MailAttachment,
    MarkFolderReadRecord, MessageRecord, OutboxRecord, PgpDecrypted, PgpKeyImported,
    PgpKeyRecord, PgpKeypairGenerated, PgpMessageDecrypted, PgpRecipientCheck, RestoreReport,
    RuleActionSpec,
    RuleConditionSpec, RuleInput, RuleRecord, SanitizedBody, ScheduledRecord,
    SendReceipt, SnoozeRecord,
    SyncEventRecord, SyncProgressCallback, SyncReport, ThreadSummaryRecord,
};

use jmail_crypto::keystore::{CredentialStore, PortableStore};
#[allow(unused_imports)] // 非 Windows 构建的"不保存凭据"档使用
use jmail_crypto::keystore::EphemeralStore;
use jmail_crypto::{generate_db_key, MasterPasswordParams, SecretVec};
use jmail_model::{AuthType, FetchState, FolderSyncState, OutboxState, SpecialUse, SyncOpType};
#[cfg(windows)]
use jmail_crypto::keystore::DpapiStore;
#[cfg(windows)]
use jmail_crypto::SecretsFile;
#[cfg(windows)]
use jmail_platform::dpapi::{DpapiProvider, WindowsDpapiProvider};
use jmail_platform::{ProxyConfig, ProxyKind, ProxyMode, ProxyProvider, ProxyTarget, WindowsProxyProvider};
use jmail_protocol::imap::{ImapClient, ImapConfig};
use jmail_protocol::{smtp::SmtpClient, MailProvider};
use jmail_store::{BlobStore, InsertOutcome, NewAccountInput, NewMessage, Store, StoreError};
use records::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// 免费档账户数上限（01 §2.1「免费账户数 5」权威校验入 core，开发阶段 缺口 #10）。
pub const FREE_ACCOUNT_LIMIT: i64 = 5;
/// Pro 设备绑定上限（相关改进 P3⑨：VIP 账号 ≤5 台；超出时最旧活跃设备失效。
/// 开发阶段 Pro 侧若分档，改由账号等级查询提供上限，常量退化为默认档）。
pub const VIP_DEVICE_LIMIT: i64 = 5;
/// PGP 缺钥策略 meta 键（开发阶段 v1.1：encrypt 发送遇无公钥收件人时）。
/// "allow_plaintext"（默认，缺钥收件人整封明文发送）| "reject"（直接拒绝发送）。
pub const PGP_MISSING_KEY_POLICY_META: &str = "pgp.missing_key_policy";
/// 连接测试单协议超时（开发阶段 壳侧口径上移：IMAP/SMTP 各 20s）。
pub const CONNECTION_TEST_TIMEOUT: Duration = Duration::from_secs(20);

/// 相关改进⑤：删除文件夹错误友好化——FK 残留兜底文案（级联修复后理论上
/// 不再出现；保留兜底防新增引用表漂移），其余错误原样透传。
fn friendly_delete_err(e: JmailError) -> JmailError {
    match &e {
        JmailError::Store(s) if s.contains("FOREIGN KEY") => JmailError::Config(
            "删除文件夹失败：存在未清理的关联数据（级联清理后仍失败，请反馈）".into(),
        ),
        _ => e,
    }
}

/// 相关改进：业务校验错误「原文上浮」——`db_call` 把 StoreError 统一折进
/// `JmailError::Store(StoreError::to_string())`（展示成「存储层: config: 中文原因」，
/// 双层前缀）。归属/存在性这类用户可理解的拒绝走本函数：剥掉 StoreError 的
/// 分类前缀，中文原文直挂到语义对应的门面变体上，前端 toast 可读。
/// 其余错误原样透传（不掩盖 SQL/IO 故障）。
fn friendly_store_err(e: JmailError) -> JmailError {
    match e {
        JmailError::Store(s) => {
            if let Some(t) = s.strip_prefix("config: ") {
                JmailError::Config(t.to_string())
            } else if let Some(t) = s.strip_prefix("not found: ") {
                JmailError::NotFound(t.to_string())
            } else {
                JmailError::Store(s)
            }
        }
        other => other,
    }
}

/// 门面错误（UniFFI Error 直出）。
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum JmailError {
    #[error("存储层: {0}")]
    Store(String),
    #[error("密钥层: {0}")]
    Crypto(String),
    #[error("协议层: {0}")]
    Protocol(String),
    #[error("配置缺失或非法: {0}")]
    Config(String),
    #[error("目标不存在: {0}")]
    NotFound(String),
    #[error("凭据库锁定: {0}")]
    Locked(String),
}

/// 批量移动：单封失败项（message_id + 可读 error；Windows 0.8.21，非 UniFFI 面）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveBatchFailure {
    pub message_id: i64,
    pub error: String,
}

/// 批量移动结果（Windows 0.8.21；非 UniFFI 面——Android/Harmony 绑定零变化）。
/// `moved` 与 `failed` 互斥并覆盖去重后的全部输入 message_id。
/// R2 热修（P0-20261222）：`resynced` = 远端已 COPY 成功但本地 uid 回写撞
/// UNIQUE 降级为无 uid 迁移的目标夹待重同步集合（行已迁移，uid 由下次同步收敛）。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveBatchResult {
    pub moved: Vec<i64>,
    pub failed: Vec<MoveBatchFailure>,
    /// R2 热修：降级为 needs_resync 的 message_id（仍计入 moved；UI 据此提示
    /// 「已移动，详情稍后同步」）。serde 默认空集——旧调用面零破坏。
    #[serde(default)]
    pub resynced: Vec<i64>,
}

impl From<StoreError> for JmailError {
    fn from(e: StoreError) -> Self {
        JmailError::Store(e.to_string())
    }
}

impl From<jmail_crypto::CryptoError> for JmailError {
    fn from(e: jmail_crypto::CryptoError) -> Self {
        JmailError::Crypto(e.to_string())
    }
}

impl From<jmail_protocol::ProtocolError> for JmailError {
    fn from(e: jmail_protocol::ProtocolError) -> Self {
        JmailError::Protocol(e.to_string())
    }
}

impl From<jmail_sync::SyncError> for JmailError {
    fn from(e: jmail_sync::SyncError) -> Self {
        match e {
            jmail_sync::SyncError::Protocol(p) => JmailError::Protocol(p.to_string()),
            jmail_sync::SyncError::Store(s) => JmailError::Store(s.to_string()),
            other => JmailError::Config(other.to_string()),
        }
    }
}

/// 核心版本号（与 workspace `version` 一致；随 so/绑定一同分发，用于防错配校验，05 §3.1）。
#[uniffi::export]
pub fn api_version() -> String {
    format!(
        "jmail-core {} (schema v{})",
        env!("CARGO_PKG_VERSION"),
        jmail_model::SCHEMA_VERSION
    )
}

/// 三端同一 schema_version（三端同库；启动时与 UI 侧校验，不匹配 fail-fast）。
#[uniffi::export]
pub fn schema_version() -> i64 {
    jmail_model::SCHEMA_VERSION
}

/// 移动端 OTA 清单 raw Ed25519 验签（`docs/ota-mobile-manifest.md`）——Rust 侧纯函数入口。
///
/// Harmony NAPI 桥（`harmony/rust/jmail-core-ohos`）与单测直接调用本函数；
/// Android 的 UniFFI 导出见下方 `impl JmailCore::verify_ota_signature`（生成
/// `JmailCore.verifyOtaSignature(data: ByteArray, sig: ByteArray, pubkey: ByteArray): Boolean`）。
///
/// - `data`：`manifest.json` 的**精确响应字节**（不解析、不归一）；
/// - `sig`：64 字节 raw Ed25519 签名（`.sig` 文件原文；来自 minisign legacy `-S -l` 的 64B 签名）；
/// - `pubkey`：32 字节 raw Ed25519 公钥（App 内置生产公钥见 [`ota_mobile_public_key`]）；
/// - 返回 `true` 仅当长度恰为 64/32、非弱公钥且验签通过；其余一律 `false`（fail-closed）。
pub fn verify_ota_signature(data: Vec<u8>, sig: Vec<u8>, pubkey: Vec<u8>) -> bool {
    crate::ota::verify_ota_signature(&data, &sig, &pubkey)
}

/// 移动端 OTA 清单验签内置公钥（32 字节 raw Ed25519，生产 minisign 公钥的 raw 部分）。
pub fn ota_mobile_public_key() -> Vec<u8> {
    crate::ota::ota_mobile_public_key()
}

#[uniffi::export]
impl JmailCore {
    /// 移动端 OTA 清单 raw Ed25519 验签（`docs/ota-mobile-manifest.md`）。
    ///
    /// - `data`：`manifest.json` 的**精确响应字节**（不解析、不归一）；
    /// - `sig`：64 字节 raw Ed25519 签名（`.sig` 文件原文）；
    /// - `pubkey`：32 字节 raw Ed25519 公钥（生产调用传 `ota_mobile_public_key()` / App 内置常量）；
    /// - 长度不符 / 弱公钥 / 验签失败 → `false`（fail-closed）；纯 CPU、不联网、无副作用。
    ///
    /// Kotlin：`JmailCore.verifyOtaSignature(data: ByteArray, sig: ByteArray, pubkey: ByteArray): Boolean`。
    pub fn verify_ota_signature(&self, data: Vec<u8>, sig: Vec<u8>, pubkey: Vec<u8>) -> bool {
        crate::ota::verify_ota_signature(&data, &sig, &pubkey)
    }

    /// 移动端 OTA 清单验签内置公钥（32 字节 raw Ed25519；Android Kotlin：
    /// `JmailCore.otaMobilePublicKey(): ByteArray`）。
    pub fn ota_mobile_public_key(&self) -> Vec<u8> {
        crate::ota::ota_mobile_public_key()
    }

    /// ── 匿名设备统计上报原语（相关改进 · stats.rs）────────────────
    /// fail-silent：以下方法绝不抛错、绝不 panic；失败静默并计入退避。

    /// 统计开关当前状态（默认见 `stats::STATS_DEFAULT_ENABLED`）。
    pub fn stats_enabled(&self) -> bool {
        self.stats_reporter().enabled()
    }

    /// 开关统计上报：关 ⇒ 立即清空离线队列并停止一切外发。
    pub fn stats_set_enabled(&self, enabled: bool) {
        self.stats_reporter().set_enabled(enabled);
    }

    /// 本机匿名设备 ID（随机 32 hex，仅存本地 stats.json，与账户数据零关联）。
    pub fn stats_anon_id(&self) -> String {
        self.stats_reporter().anon_id()
    }

    /// 记录一次统计事件（field_pairs 为交替 k,v 对；仅白名单字段见 stats.rs）。
    /// 12h 最小间隔去抖；返回是否入队待发。不联网。
    pub fn stats_report_event(&self, field_pairs: Vec<String>) -> bool {
        let mut pairs = Vec::new();
        let mut it = field_pairs.into_iter();
        while let (Some(k), Some(v)) = (it.next(), it.next()) {
            pairs.push((k, v));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.stats_reporter().record_event(pairs, now)
    }

    /// 刷新离线队列：GET envkey 取公开信封密钥 → 逐条加密 → POST report 端点。
    /// 退避窗口内不尝试；返回本轮成功发送条数（-1 = 开关关闭）。全程 fail-silent。
    pub async fn stats_flush(&self) -> i64 {
        let rep = self.stats_reporter();
        if !rep.enabled() {
            return -1;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if !rep.attempt_allowed(now) {
            return 0;
        }
        // envkey：GET 公开信封密钥（与官网反馈表单同源，设计上公开）
        // Android 无 Rust tokio reactor（UniFFI Kotlin dispatcher 驱动 poll）——
        // 裸 .await 网络即 `there is no reactor running`（panic=abort 进程死）；
        // 网络段必须包 self.rt.spawn（同 fetch_latest_update_json / Android P0 水印模式）。
        let envkey_endpoint = rep.envkey_endpoint.clone();
        let rt = self.rt.clone();
        let text = match rt
            .spawn(async move { jmail_protocol::https_get(&envkey_endpoint).await })
            .await
        {
            Ok(Ok(t)) => t,
            _ => return 0, // 网络失败 / join error：fail-silent，与既有 Err → 0 同口径
        };
        let master_b64 = match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) => match v["master"].as_str() {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => return 0,
            },
            Err(_) => return 0,
        };
        let master_raw = match base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            master_b64.trim(),
        ) {
            Ok(v) => v,
            Err(_) => return 0,
        };
        let mut sent = 0i64;
        loop {
            let fields = match rep.next_pending() {
                Some(f) => f,
                None => break,
            };
            let payload = crate::stats::build_payload(&rep.anon_id(), &fields);
            let env = match crate::stats::build_envelope(&master_raw, &payload, now) {
                Ok(e) => e,
                Err(_) => {
                    rep.mark_failed(now);
                    break;
                }
            };
            // 每条 POST 网络段同样包 rt.spawn（Android 无 Rust tokio reactor）。
            let endpoint = rep.endpoint.clone();
            let rt = self.rt.clone();
            let post = rt
                .spawn(async move { jmail_protocol::https_post_json(&endpoint, &env).await })
                .await;
            match post {
                Ok(Ok(_)) => {
                    rep.mark_sent(now);
                    sent += 1;
                }
                _ => {
                    // Err / join error 同口径计入退避并终止本轮（fail-silent）。
                    rep.mark_failed(now);
                    break;
                }
            }
        }
        sent
    }

}

/// 统计上报器（按需构建：状态从 `<data_dir>/stats.json` 装载）——
/// 非 FFI 面（uniffi 导出块内方法一律进绑定，私有辅助驻留独立 impl 块）。
impl JmailCore {
    fn stats_reporter(&self) -> crate::stats::StatsReporter {
        crate::stats::StatsReporter::new(&self.data_dir)
    }
}

/// 附件 base64 直出的字节上限（P1-10）：>10MB 直接拒绝并引导走导出功能。
/// base64 膨胀 ~1.37 倍 + JSON 封装，一封 200MB 附件会变成 ~270MB 字符串经 FFI
/// 送进 UI 进程（OOM/ANR）。10MB 是阅读页附件条的实际使用上限。
pub const ATTACHMENT_BASE64_MAX_BYTES: i64 = 10 * 1024 * 1024;

/// blob AEAD 密钥 = db_key 域分离派生（07 §10.1"与 db_key 同一密钥体系"）。
fn blob_kek_from_db_key(db_key: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(db_key)
        .chain_update(b"jmail-blob-v1")
        .finalize()
        .into()
}

/// 开发阶段（相关改进）：proxy.json 加载——无文件/损坏 JSON → 直连
/// （保守降级口径同壳侧 credMode；代理配置损坏不阻塞启动）。
fn load_proxy_config(data_dir: &Path) -> ProxyConfig {
    std::fs::read_to_string(data_dir.join("proxy.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<ProxyConfig>(&s).ok())
        .unwrap_or_else(ProxyConfig::none)
}

/// 开发阶段：proxy.json 原子写（tmp + rename，同 ui-config 壳侧套路）。
fn save_proxy_config(data_dir: &Path, cfg: &ProxyConfig) -> Result<(), String> {
    let dir = data_dir;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let path = dir.join("proxy.json");
    let tmp = dir.join("proxy.json.tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// 一次 SMTP 投递任务（attempt_send 的参数束）。
struct SendTask {
    outbox_id: i64,
    account_id: i64,
    smtp_cfg: jmail_protocol::smtp::SmtpConfig,
    from_email: String,
    secret: String,
    rcpts: Vec<String>,
    mime: Vec<u8>,
    message_id: String,
    subject: Option<String>,
    /// 开发阶段 v1.1：PGP 处理注记（加密/签名/缺钥明文），拼入发送回执 detail。
    pgp_note: String,
}

/// 三端唯一门面对象。
#[derive(uniffi::Object)]
pub struct JmailCore {
    rt: Arc<tokio::runtime::Runtime>,
    db: Arc<Mutex<Store>>,
    blob: Arc<BlobStore>,
    /// 开发阶段 开发阶段#2：凭据库可切换（主密码三选一）→ RwLock 包一层；读侧快照
    /// clone Arc（持有期不阻塞模式切换写侧）。
    keystore: std::sync::RwLock<Arc<dyn CredentialStore>>,
    keystore_kind: std::sync::RwLock<String>,
    /// 开发阶段：data 根（secrets.enc 重包装定位；主密码三选一切换用）。
    data_dir: PathBuf,
    /// core-cap：库文件绝对路径（备份/恢复的文件级快照依据；内存档 = None）。
    db_path: Option<PathBuf>,
    /// 开发阶段：db_key 内存驻留（模式重包装复用同一密钥 → jmail.db 永不重 key）。
    db_key: Vec<u8>,
    /// 开发阶段 相关改进：进行中同步的取消旗标（account_id → flag；sync_account 注册/
    /// 结束移除；cancel_sync 置位 → SyncEngine 安全终止并保留已拉取数据）。
    running_syncs: std::sync::Mutex<std::collections::HashMap<i64, Arc<std::sync::atomic::AtomicBool>>>,
    /// core-cap：IDLE 实时通道（account_id → 占位/运行槽；start/stop_idle）。
    idle_loops: std::sync::Mutex<std::collections::HashMap<i64, IdleSlot>>,
    /// 开发阶段（相关改进）：代理配置（网络 Tab 三按钮；proxy.json 持久化，
    /// RwLock 热更新——下次 IMAP/SMTP 连接即用新代理，无需重启）。
    proxy: std::sync::RwLock<ProxyConfig>,
}

/// IDLE 通道槽位（core-cap；P1-7 单飞行）：
/// `shutdown` 置位 → `run_idle_loop` 秒级退出；`task = None` = **已占位但任务尚未
/// 就绪**（配置校验 / spawn 窗口）。
///
/// 为什么需要"占位"：旧实现是「查（锁外）→ await 取配置 → spawn → insert」，
/// 两个并发 `start_idle` 都能通过查表判定 → 同一账号双起两条 IDLE 连接（同一
/// 邮箱双连接 = 双份增量拉取/重复入库）。占位把「查 + 占」压进同一把锁。
struct IdleSlot {
    shutdown: tokio::sync::watch::Sender<bool>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl IdleSlot {
    fn is_busy(&self) -> bool {
        self.task.as_ref().map(|t| !t.is_finished()).unwrap_or(true)
    }
}

// ── 相关改进⑤⑥：COPY 被拒 stale 复核决策（模块级纯函数，单测锚点）────
// 注意：不得驻留 #[uniffi::export] 块（uniffi 导出块内方法一律进 FFI 面）。
/// 「Mails not exist / already deleted or filtered」= QQ 反垃圾把源件服务端
/// 清理/过滤的判定文案（验收方实测三封真实退信全中）；入参任意大小写（内部归一）。
/// 注意排除目标夹缺失文案（`Folder not exist`，⑪ 分支语义）——两关键词
/// 「mails not exist / already deleted or filtered」天然不含 "folder not exist"。
fn is_stale_copy_reject(err_text: &str) -> bool {
    let low = err_text.to_ascii_lowercase();
    low.contains("mails not exist") || low.contains("already deleted or filtered")
}

/// stale 文案成立后的复核裁决：Message-ID 搜索命中 → 改真实 uid 重试 COPY
/// **一次**（取最后一个命中）；零命中 → 本地迁移收敛（服务端确已无原件）。
fn decide_stale_recovery(search_hits: &[u32]) -> Option<u32> {
    search_hits.last().copied()
}

impl JmailCore {
    /// 活动凭据库快照（读侧统一入口）。
    fn keystore(&self) -> Arc<dyn CredentialStore> {
        self.keystore
            .read()
            .map(|g| Arc::clone(&g))
            .expect("keystore lock")
    }

    fn kind(&self) -> String {
        self.keystore_kind.read().map(|g| g.clone()).expect("keystore_kind lock")
    }

    /// 全账户 cred_ref → 密文外凭据收集（含软删账户；模式迁移=全量搬运）。
    async fn collect_credentials(&self) -> Result<Vec<(String, Vec<u8>)>, JmailError> {
        let accounts = self.db_call(move |s| s.list_accounts()).await?;
        let ks = self.keystore();
        let mut pairs = Vec::with_capacity(accounts.len());
        for a in accounts {
            match ks.get(&a.cred_ref).await {
                Ok(sec) => pairs.push((a.cred_ref, sec.as_bytes().to_vec())),
                Err(jmail_crypto::CryptoError::NotFound(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(pairs)
    }

    fn db_key32(&self) -> Result<[u8; 32], JmailError> {
        self.db_key
            .as_slice()
            .try_into()
            .map_err(|_| JmailError::Crypto("db_key 长度异常（非 32 字节）".into()))
    }

    // ── P1-7：IDLE 单飞行辅助（非 FFI 面：本 impl 块不经 #[uniffi::export]）──

    /// 该账号 IDLE 槽是否被占用（运行中 **或** 占位中——占位也算占用，
    /// 否则并发 start 的窗口期仍会被放过）。
    fn idle_slot_busy(&self, account_id: i64) -> Result<bool, JmailError> {
        let guard = self
            .idle_loops
            .lock()
            .map_err(|e| JmailError::Config(format!("idle_loops poisoned: {e}")))?;
        Ok(guard.get(&account_id).map(IdleSlot::is_busy).unwrap_or(false))
    }

    /// 撤销**本次调用自己的**占位（只删 shutdown 同一通道的槽，避免误删别人的）。
    fn drop_own_idle_slot(&self, account_id: i64, shutdown: &tokio::sync::watch::Sender<bool>) {
        if let Ok(mut guard) = self.idle_loops.lock() {
            let ours = guard
                .get(&account_id)
                .map(|s| s.shutdown.same_channel(shutdown))
                .unwrap_or(false);
            if ours {
                guard.remove(&account_id);
            }
        }
    }

    /// 该账号是否有 full_sync 正在跑（P1-7③ 同步/IDLE 互斥）。
    fn sync_running(&self, account_id: i64) -> Result<bool, JmailError> {
        let guard = self
            .running_syncs
            .lock()
            .map_err(|e| JmailError::Config(format!("running_syncs poisoned: {e}")))?;
        Ok(guard.contains_key(&account_id))
    }

    /// blob 只读访问（集成测试/诊断；非 FFI 面——本 impl 块不经 #[uniffi::export]）。
    pub fn blob(&self) -> &BlobStore {
        &self.blob
    }

    /// Store 句柄（集成测试直写/诊断；非 FFI 面。调用方自行持锁）。
    pub fn db(&self) -> Arc<Mutex<Store>> {
        Arc::clone(&self.db)
    }

    // ── 开发阶段（相关改进）：代理内部助手（非 FFI 面；FFI 走下方扁平签名）──

    /// 系统代理 provider（Windows = WinINET 注册表默认实现；非 Windows = None——
    /// 分层架构：各端壳实现 ProxyProvider 注入；当前三端构造入口统一在此）。
    fn proxy_provider() -> Box<dyn ProxyProvider> {
        #[cfg(windows)]
        {
            Box::new(WindowsProxyProvider)
        }
        #[cfg(not(windows))]
        {
            Box::new(jmail_platform::NoProxyProvider)
        }
    }

    /// 当前代理配置快照（RwLock 读侧）。
    fn proxy_snapshot(&self) -> ProxyConfig {
        self.proxy.read().map(|g| g.clone()).unwrap_or_else(|_| ProxyConfig::none())
    }

    /// 解析当前配置 → 隧道目标（None = 直连；Err = 配置非法）。
    fn proxy_target(&self) -> Result<Option<ProxyTarget>, String> {
        self.proxy_snapshot().resolve(Self::proxy_provider().as_ref())
    }
}

// ── Windows 0.8.21（相关改进）：批量移动（非 UniFFI 导出块）──────────────
// 复用单封 `move_message` 语义（lib.rs 同文件）：
// - 目标夹未同步（本地先行）：逐封 push_sync_op(Move) + move_message_to_folder，不触网；
// - 目标夹已同步：按 (account_id, source_remote) 分组，每组**一次** connect/login/select，
//   逐封 COPY（保留 stale 复核 / 目标夹 CREATE 重试语义），成功项合并成一条
//   `UID STORE <uid-set> +FLAGS.SILENT (\Deleted)` + 一次 CLOSE(=EXPUNGE)；
// - 每封隔离成功/失败（单封失败不中断其他），成功项本地迁移同单封一致。
// 注意：不得驻留 `#[uniffi::export]` 块（不改 core/bindings 生成物）。

/// 单封批量移动定位项（私有）。
struct BatchMoveItem {
    message_id: i64,
    account_id: i64,
    uid: i64,
    source_remote: String,
    message_id_header: String,
}

/// 单封 COPY 尝试结果（私有）。
enum BatchCopyAttempt {
    Copied(Option<(u32, u32)>),
    Stale,
    Failed(String),
}

/// 批量网络段逐封结果（私有）。
enum BatchCopyOutcome {
    Copied { message_id: i64, new_uid: i64 },
    Stale { message_id: i64 },
    Failed { message_id: i64, error: String },
}

/// 单封 COPY（含 stale 复核 / CREATE 重试）——与单封 `move_message` 同语义（私有 helper）。
async fn batch_copy_one(
    c: &mut ImapClient,
    source_remote: &str,
    target_remote: &str,
    uid: u32,
    message_id_header: &str,
) -> BatchCopyAttempt {
    match c.copy_uid_with_copyuid(source_remote, uid, target_remote).await {
        Ok(cv) => BatchCopyAttempt::Copied(Some(cv)),
        Err(copy_err) => {
            let low = copy_err.to_string().to_ascii_lowercase();
            if is_stale_copy_reject(&low) {
                let hits = if message_id_header.is_empty() {
                    Vec::new()
                } else {
                    c.search_uid_message_id(source_remote, message_id_header)
                        .await
                        .unwrap_or_default()
                };
                match decide_stale_recovery(&hits) {
                    Some(real) => {
                        eprintln!(
                            "Jmail: BATCH MOVE 源 UID {uid} COPY 被拒但 Message-ID 复核命中 uid {real}（本地 uid 错位），重试 COPY 一次: {copy_err}"
                        );
                        match c.copy_uid_with_copyuid(source_remote, real, target_remote).await {
                            Ok(cv) => BatchCopyAttempt::Copied(Some(cv)),
                            Err(e2) => {
                                eprintln!(
                                    "Jmail: BATCH MOVE 真实 uid {real} 重试 COPY 仍被拒，转本地迁移收敛: {e2}"
                                );
                                BatchCopyAttempt::Stale
                            }
                        }
                    }
                    None => {
                        eprintln!(
                            "Jmail: BATCH MOVE 源 UID {uid} 已被服务端清理（复核零命中），本地迁移收敛: {copy_err}"
                        );
                        BatchCopyAttempt::Stale
                    }
                }
            } else if low.contains("nonexistent") || low.contains("not exist") {
                // 目标夹远端不存在（本地先行夹）→ CREATE 后重试 COPY（幂等同单封）
                match c.create_folder(target_remote).await {
                    Ok(()) => {}
                    Err(ce) => {
                        let cl = ce.to_string().to_ascii_lowercase();
                        if !(cl.contains("already") || cl.contains("exist")) {
                            return BatchCopyAttempt::Failed(copy_err.to_string());
                        }
                        eprintln!("Jmail: BATCH MOVE 目标夹 CREATE 提示已存在（幂等重试 COPY）: {ce}");
                    }
                }
                match c.copy_uid_with_copyuid(source_remote, uid, target_remote).await {
                    Ok(cv) => BatchCopyAttempt::Copied(Some(cv)),
                    Err(e) => BatchCopyAttempt::Failed(e.to_string()),
                }
            } else {
                BatchCopyAttempt::Failed(copy_err.to_string())
            }
        }
    }
}

/// 同一 (account, source_remote) 分组的一次连接批量 COPY + 一次清理（私有 helper）。
async fn batch_copy_group(
    icfg: ImapConfig,
    user: String,
    secret: String,
    source_remote: String,
    target_remote: String,
    items: Vec<BatchMoveItem>,
) -> Vec<BatchCopyOutcome> {
    use jmail_protocol::MailProvider as _;
    let fail_all = |err: &str| -> Vec<BatchCopyOutcome> {
        items
            .iter()
            .map(|it| BatchCopyOutcome::Failed { message_id: it.message_id, error: err.to_string() })
            .collect()
    };
    let mut c = ImapClient::new(icfg);
    if let Err(e) = c.connect().await {
        return fail_all(&e.to_string());
    }
    if let Err(e) = c.login(&user, &secret).await {
        let _ = c.logout().await;
        return fail_all(&e.to_string());
    }
    if let Err(e) = c.select(&source_remote).await {
        let _ = c.logout().await;
        return fail_all(&e.to_string());
    }
    let mut outcomes: Vec<BatchCopyOutcome> = Vec::with_capacity(items.len());
    let mut copied_uids: Vec<u32> = Vec::new();
    let mut aborted: Option<String> = None;
    for (idx, it) in items.iter().enumerate() {
        if let Some(err) = &aborted {
            outcomes.push(BatchCopyOutcome::Failed { message_id: it.message_id, error: err.clone() });
            continue;
        }
        let uid = it.uid as u32;
        match batch_copy_one(&mut c, &source_remote, &target_remote, uid, &it.message_id_header).await
        {
            BatchCopyAttempt::Failed(err) => {
                outcomes.push(BatchCopyOutcome::Failed { message_id: it.message_id, error: err });
            }
            BatchCopyAttempt::Stale => {
                outcomes.push(BatchCopyOutcome::Stale { message_id: it.message_id });
            }
            BatchCopyAttempt::Copied(cv) => {
                let mut new_uid: i64 = 0;
                if let Some((_, cu)) = cv {
                    if cu > 0 {
                        new_uid = cu as i64;
                    }
                }
                if new_uid == 0 {
                    // R2 热修（P0-20261222）：无 COPYUID → 先对目标夹 SELECT +
                    // Message-ID UID SEARCH 精确锁定 new_uid（同单封；UIDNEXT-1
                    // 盲推定遇并发/语义偏差 → 本地撞键静默回滚）。SEARCH 不可用
                    // 再回退 UIDNEXT-1（撞键由本地 needs_resync 降级兜底）。
                    if !it.message_id_header.is_empty() {
                        match c.select(&target_remote).await {
                            Ok(_) => match c
                                .search_uid_message_id(&target_remote, &it.message_id_header)
                                .await
                            {
                                Ok(hits) if !hits.is_empty() => {
                                    new_uid = *hits.last().expect("nonempty hits") as i64;
                                }
                                Ok(_) => {}
                                Err(_) => {}
                            },
                            Err(_) => {}
                        }
                    }
                    if new_uid == 0 {
                        // 老服务器无 COPYUID：SELECT 目标夹取 UIDNEXT-1 推定（同单封回退路径）
                        match c.select(&target_remote).await {
                            Ok(sel) if sel.uidnext > 1 => new_uid = sel.uidnext as i64 - 1,
                            Ok(_) => {}
                            Err(e) => eprintln!("Jmail: BATCH MOVE 后目标夹 UIDNEXT 探测失败（跳过 uid 回写）: {e}"),
                        }
                    }
                    // 目标夹探测切换了选中夹：为后续 COPY 与清理重选源夹
                    if let Err(e) = c.select(&source_remote).await {
                        let msg = format!("select 源夹失败: {e}");
                        if idx + 1 < items.len() {
                            aborted = Some(msg);
                        } else {
                            eprintln!("Jmail: BATCH MOVE 清理前重选源夹失败（忽略）: {e}");
                        }
                    }
                }
                copied_uids.push(uid);
                outcomes.push(BatchCopyOutcome::Copied { message_id: it.message_id, new_uid });
            }
        }
    }
    // 清理步骤（源夹删旧副本）：尽力而为——失败不反转转移结果（同单封语义）
    if !copied_uids.is_empty() {
        let uid_set = copied_uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        if let Err(e) =
            c.store_flags(&source_remote, &uid_set, "+FLAGS.SILENT (\\Deleted)").await
        {
            eprintln!("Jmail: BATCH MOVE 后源夹 \\Deleted 标记失败（转移已生效，忽略）: {e}");
        }
        if let Err(e) = c.expunge_folder(&source_remote).await {
            eprintln!("Jmail: BATCH MOVE 后源夹 EXPUNGE 失败（转移已生效，忽略）: {e}");
        }
    }
    let _ = c.logout().await;
    outcomes
}

impl JmailCore {
    /// Windows 0.8.21（相关改进）：批量移动邮件到目标文件夹（**非 UniFFI 导出**）。
    ///
    /// - 空集 → 空结果（不触网）；输入先按出现顺序去重（无重复 op / 无重复本地迁移）；
    /// - 目标夹不存在 → `Err(NotFound)`（调用级参数错误，整批不执行）；
    /// - 单封不存在 / 源夹缺失 / 跨账号 → 该封入 `failed`，不中断其他；
    /// - 目标夹未同步（本地先行）：逐封 `push_sync_op(Move)` 后 `move_message_to_folder`
    ///   （先入队后迁移，载荷形状与单封 `move_message` 完全一致，sync 回放零变化）；
    /// - 目标夹已同步：按 `(account_id, source_remote)` 分组，每组一次连接（connect/login/
    ///   select）→ 逐封 COPY（stale 复核 / CREATE 重试同单封）→ 一次合并 `\Deleted` +
    ///   一次 EXPUNGE；连接级失败时该组剩余全部入 `failed`（本地不迁移）；
    /// - 成功项本地迁移同单封（远端成功本地失败仅 stderr 记录、仍计 moved；由同步收敛）。
    pub async fn move_messages_batch(
        &self,
        message_ids: Vec<i64>,
        target_folder_id: i64,
    ) -> Result<MoveBatchResult, JmailError> {
        let mut result = MoveBatchResult::default();
        if message_ids.is_empty() {
            return Ok(result);
        }
        // 去重（保序）：同一 message_id 重复出现只处理一次
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<i64> = message_ids.into_iter().filter(|id| seen.insert(*id)).collect();

        // 目标夹（不存在 = 调用级错误，整批不执行）
        let target = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            g.get_folder(target_folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {target_folder_id}")))?
        };
        let target_account_id = target.account_id;
        let target_remote = target.remote_name.clone();
        let target_synced = target.is_synced;

        // 定位每封（每封独立成败；跨账号 → 单封失败）
        let mut items: Vec<BatchMoveItem> = Vec::new();
        {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            for mid in ids {
                let located: Result<BatchMoveItem, JmailError> = (|| {
                    let m = g
                        .get_message(mid)?
                        .ok_or_else(|| JmailError::NotFound(format!("message {mid}")))?;
                    let f = g
                        .get_folder(m.folder_id)?
                        .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
                    Ok(BatchMoveItem {
                        message_id: mid,
                        account_id: m.account_id,
                        uid: m.uid,
                        source_remote: f.remote_name,
                        message_id_header: m.message_id,
                    })
                })();
                match located {
                    Ok(it) if it.account_id == target_account_id => items.push(it),
                    Ok(_) => result.failed.push(MoveBatchFailure {
                        message_id: mid,
                        error: "目标文件夹跨账号".into(),
                    }),
                    Err(e) => result.failed.push(MoveBatchFailure {
                        message_id: mid,
                        error: e.to_string(),
                    }),
                }
            }
        }

        // 目标夹未同步 → 本地先行（不触网）：先入队后迁移（同单封）
        if !target_synced {
            for it in &items {
                let payload = serde_json::json!({
                    "op": "move_message",
                    "message_id": it.message_id,
                    "target_folder_id": target_folder_id,
                    "source_remote": it.source_remote,
                    "target_remote": target_remote,
                    "uid": it.uid,
                })
                .to_string();
                let account_id = it.account_id;
                let mid = it.message_id;
                let enqueue_and_move =
                    move |s: &jmail_store::Store| -> Result<(), jmail_store::StoreError> {
                        s.push_sync_op(
                            account_id,
                            Some(target_folder_id),
                            Some(mid),
                            jmail_model::SyncOpType::Move,
                            &payload,
                        )?;
                        s.move_message_to_folder(mid, target_folder_id)
                    };
                match self.db_call(enqueue_and_move).await {
                    Ok(()) => result.moved.push(mid),
                    Err(e) => result.failed.push(MoveBatchFailure {
                        message_id: mid,
                        error: e.to_string(),
                    }),
                }
            }
            return Ok(result);
        }

        // 目标夹已同步 → 远端先行：按 (account_id, source_remote) 分组（保序）
        let mut groups: Vec<((i64, String), Vec<BatchMoveItem>)> = Vec::new();
        for it in items {
            let key = (it.account_id, it.source_remote.clone());
            if let Some(g) = groups.iter_mut().find(|(k, _)| *k == key) {
                g.1.push(it);
            } else {
                groups.push((key, vec![it]));
            }
        }
        for ((account_id, source_remote), group_items) in groups {
            let (icfg, user, secret, is_oauth) = match self.imap_params(account_id).await {
                Ok(v) => v,
                Err(e) => {
                    for it in group_items {
                        result.failed.push(MoveBatchFailure {
                            message_id: it.message_id,
                            error: e.to_string(),
                        });
                    }
                    continue;
                }
            };
            if is_oauth {
                for it in group_items {
                    result.failed.push(MoveBatchFailure {
                        message_id: it.message_id,
                        error: "OAuth 账户远端操作暂未支持（本轮）".into(),
                    });
                }
                continue;
            }
            let group_ids: Vec<i64> =
                group_items.iter().map(|it| it.message_id).collect();
            let rt = self.rt.clone();
            let target_remote_for_group = target_remote.clone();
            let fut = rt.spawn(async move {
                batch_copy_group(
                    icfg,
                    user,
                    secret,
                    source_remote,
                    target_remote_for_group,
                    group_items,
                )
                .await
            });
            let outcomes = match fut.await {
                Ok(v) => v,
                Err(e) => {
                    // spawn 失联（panic/cancel）：无法得知逐封结果——该组全部入 failed，本地不迁移
                    for mid in group_ids {
                        result.failed.push(MoveBatchFailure {
                            message_id: mid,
                            error: format!("批量移动任务失败: {e}"),
                        });
                    }
                    continue;
                }
            };
            for outcome in outcomes {
                match outcome {
                    BatchCopyOutcome::Copied { message_id, new_uid } => {
                        // 远端已成功：本地迁移失败不反转远端结果，仍计 moved。
                        // 带 uid 回写迁移失败：R2 热修——撞 UNIQUE（推定 new_uid 与
                        // 目标夹既有行冲突）→ 降级为无 uid 迁移 + 目标夹 needs_resync
                        // 标记（行仍落位、resynced 上报 UI 提示）；其它失败退化为
                        // 无 uid 迁移；最终仍失败 → 入 failed 用户可见（不再 eprintln
                        // 静默）。远端 COPY 已成功不回滚，一致性由同步收敛。
                        let mut migrated = false;
                        if new_uid > 0 {
                            let uid_write = move |s: &jmail_store::Store| -> Result<(), jmail_store::StoreError> {
                                s.move_message_to_folder_and_uid(
                                    message_id,
                                    target_folder_id,
                                    new_uid,
                                )
                            };
                            match self.db_call(uid_write).await {
                                Ok(()) => migrated = true,
                                Err(e) => {
                                    let collided =
                                        e.to_string().to_ascii_lowercase().contains("unique");
                                    if collided {
                                        match self
                                            .db_call(move |s| {
                                                s.move_message_to_folder(message_id, target_folder_id)?;
                                                s.mark_folder_resync(target_folder_id)
                                            })
                                            .await
                                        {
                                            Ok(()) => {
                                                result.resynced.push(message_id);
                                                migrated = true;
                                            }
                                            Err(e2) => eprintln!(
                                                "Jmail: BATCH MOVE uid 撞键降级迁移仍失败 message {message_id}: {e2}"
                                            ),
                                        }
                                    }
                                    if !migrated {
                                        eprintln!(
                                            "Jmail: BATCH MOVE 远端已成功、uid 回写迁移失败，改走无 uid 迁移（同步收敛） message {message_id}: {e}"
                                        );
                                    }
                                }
                            }
                        }
                        if !migrated {
                            match self
                                .db_call(move |s| {
                                    s.move_message_to_folder(message_id, target_folder_id)
                                })
                                .await
                            {
                                Ok(()) => {}
                                // R2 热修：本地迁移最终失败 → 用户可见（入 failed），
                                // 不再 eprintln 静默；远端已成功不回滚。
                                Err(e) => {
                                    result.failed.push(MoveBatchFailure {
                                        message_id,
                                        error: format!("远端已转移成功，本地迁移失败: {e}"),
                                    });
                                    continue;
                                }
                            }
                        }
                        result.moved.push(message_id);
                    }
                    BatchCopyOutcome::Stale { message_id } => {
                        match self
                            .db_call(move |s| {
                                s.move_message_to_folder(message_id, target_folder_id)
                            })
                            .await
                        {
                            Ok(()) => {}
                            // R2 热修：stale 收敛项本地迁移失败 → 用户可见（入 failed）。
                            Err(e) => {
                                result.failed.push(MoveBatchFailure {
                                    message_id,
                                    error: format!("服务端已清理源件，本地迁移失败: {e}"),
                                });
                                continue;
                            }
                        }
                        result.moved.push(message_id);
                    }
                    BatchCopyOutcome::Failed { message_id, error } => {
                        result.failed.push(MoveBatchFailure { message_id, error });
                    }
                }
            }
        }
        Ok(result)
    }
}

#[uniffi::export]
impl JmailCore {
    /// 打开（或创建）核心：data_dir 下 `secrets.enc`（凭据/db_key 包装）+ `jmail.db`（SQLCipher）。
    ///
    /// 凭据库选择（凭据保管 / 04 §4.3 三选一）：
    /// - `master_password = Some` → 便携主密码模式（Argon2id + XChaCha20，任意平台）；
    /// - `None` + Windows → DPAPI 安装模式；
    /// - `None` + 非 Windows → 内存档"不保存凭据"（库走内存，重启即弃；开发/降级口径）。
    #[uniffi::constructor]
    pub fn new(
        db_path: String,
        data_dir: String,
        master_password: Option<String>,
    ) -> Result<JmailCore, JmailError> {
        let data = PathBuf::from(&data_dir);
        std::fs::create_dir_all(&data).map_err(|e| JmailError::Store(e.to_string()))?;
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| JmailError::Config(format!("tokio runtime: {e}")))?,
        );
        // runtime 生命周期 = 门面/进程生命周期：额外持有一次计数，避免 JmailCore 在
        // 外部 async 上下文中被 drop 时触发 "Cannot drop a runtime" panic（测试重开场景）。
        std::mem::forget(Arc::clone(&rt));

        let secrets_path = data.join("secrets.enc");
        let (keystore, keystore_kind, db_key, store): (
            Arc<dyn CredentialStore>,
            String,
            Vec<u8>,
            Store,
        ) = match master_password {
            Some(pw) => {
                let portable = if secrets_path.exists() {
                    PortableStore::unlock(&data, &pw).map_err(JmailError::from)?
                } else {
                    let fresh = generate_db_key();
                    PortableStore::create(&data, &pw, &fresh, MasterPasswordParams::standard())
                        .map_err(JmailError::from)?
                };
                let key = portable.db_key().map_err(JmailError::from)?;
                let store = Store::open(Path::new(&db_path), &hex::encode(&key))?;
                (Arc::new(portable), "portable-master-password".into(), key, store)
            }
            None => {
                #[cfg(windows)]
                {
                    // 开发阶段（分层架构 修正）：DPAPI 全部经 jmail_platform 注入的 provider，
                    // 门面内零平台 FFI；db_key 包装与凭据库共用同一 provider 实例。
                    let provider: Arc<dyn DpapiProvider> = Arc::new(WindowsDpapiProvider::new());
                    let (key, keystore) = if secrets_path.exists() {
                        let f = SecretsFile::load(&secrets_path).map_err(JmailError::from)?;
                        let protected = f.wrapped_db_key.clone();
                        let key = provider
                            .unprotect(&protected)
                            .map_err(|e| JmailError::Crypto(format!("dpapi: {e}")))?;
                        (
                            key,
                            Arc::new(DpapiStore::with_provider(&data, provider))
                                as Arc<dyn CredentialStore>,
                        )
                    } else {
                        let fresh = generate_db_key();
                        let protected = provider
                            .protect(&fresh, "Jmail db_key")
                            .map_err(|e| JmailError::Crypto(format!("dpapi: {e}")))?;
                        let f =
                            SecretsFile::create_dpapi(&fresh, protected, MasterPasswordParams::standard());
                        f.save_atomic(&secrets_path).map_err(JmailError::from)?;
                        (
                            fresh.to_vec(),
                            Arc::new(DpapiStore::with_provider(&data, provider))
                                as Arc<dyn CredentialStore>,
                        )
                    };
                    let store = Store::open(Path::new(&db_path), &hex::encode(&key))?;
                    (keystore, "windows-dpapi".into(), key, store)
                }
                #[cfg(not(windows))]
                {
                    let key = generate_db_key();
                    let store = Store::open_memory(&hex::encode(&key))?;
                    (
                        Arc::new(EphemeralStore::new()) as Arc<dyn CredentialStore>,
                        "ephemeral".into(),
                        key.to_vec(),
                        store,
                    )
                }
            }
        };

        let blob = Arc::new(BlobStore::new(data.join("blobs"), blob_kek_from_db_key(&db_key)));
        // 相关改进 ③ 存量迁移（首启一次性）：开发阶段 前入库的 TEXT 段源文
        // body_text 批量二次解析 + snippet/fts 重算（meta 幂等；失败不阻塞启动，
        // 读取投影兜底仍覆盖未迁移行）。
        let migrated = {
            let store = &store;
            store.migrate_legacy_bodies().unwrap_or(0)
        };
        if migrated > 0 {
            eprintln!("jmail: 存量 MIME 源文正文迁移完成 {migrated} 封");
        }
        // 开发阶段 相关改进：CSS 残留一次性清洗回写（三轮泄漏根治；meta 幂等）
        let css_cleaned = {
            let store = &store;
            store.migrate_css_residue().unwrap_or(0)
        };
        if css_cleaned > 0 {
            eprintln!("jmail: 存量 CSS 残留正文清洗完成 {css_cleaned} 封");
        }
        // 相关改进（项目负责人 0.8.17 现场）：存量裸 base64 正文离线自愈——修复只在
        // full_sync 收尾触发，升级后仅打开应用阅读旧邮件永不执行；启动迁移链
        // 直接做高置信本地解码（不依赖网络/不依赖用户点「收取」）。
        let b64_healed = {
            let store = &store;
            store.migrate_legacy_base64_bodies().unwrap_or(0)
        };
        if b64_healed > 0 {
            eprintln!("jmail: 存量 base64 正文离线修复 {b64_healed} 封");
        }
        Ok(JmailCore {
            rt,
            db: Arc::new(Mutex::new(store)),
            blob,
            keystore: std::sync::RwLock::new(keystore),
            keystore_kind: std::sync::RwLock::new(keystore_kind),
            data_dir: data.clone(),
            db_path: Some(PathBuf::from(&db_path)),
            db_key,
            running_syncs: std::sync::Mutex::new(std::collections::HashMap::new()),
            idle_loops: std::sync::Mutex::new(std::collections::HashMap::new()),
            proxy: std::sync::RwLock::new(load_proxy_config(&data)),
        })
    }

    /// 开发阶段 开发阶段#2：「不保存凭据」档构造（04 §4.3 三选一，全平台可用——
    /// Windows 亦可显式选择）。凭据内存档 + 库**内存**（重启即弃）；blob 走
    /// `blobs-ephemeral` 独立根（运行期随机 db_key 派生 KEK，旧文件不可解，
    /// 与持久模式 blobs 互不污染）。
    #[uniffi::constructor]
    pub fn new_ephemeral(data_dir: String) -> Result<JmailCore, JmailError> {
        let data = PathBuf::from(&data_dir);
        std::fs::create_dir_all(&data).map_err(|e| JmailError::Store(e.to_string()))?;
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| JmailError::Config(format!("tokio runtime: {e}")))?,
        );
        std::mem::forget(Arc::clone(&rt));
        let key = generate_db_key();
        let store = Store::open_memory(&hex::encode(&key))?;
        Ok(JmailCore {
            rt,
            db: Arc::new(Mutex::new(store)),
            blob: Arc::new(BlobStore::new(data.join("blobs-ephemeral"), blob_kek_from_db_key(&key))),
            keystore: std::sync::RwLock::new(Arc::new(EphemeralStore::new())),
            keystore_kind: std::sync::RwLock::new("ephemeral".into()),
            data_dir: data.clone(),
            db_path: None,
            db_key: key.to_vec(),
            running_syncs: std::sync::Mutex::new(std::collections::HashMap::new()),
            idle_loops: std::sync::Mutex::new(std::collections::HashMap::new()),
            proxy: std::sync::RwLock::new(load_proxy_config(&data)),
        })
    }

    /// 开发阶段 相关改进：请求取消进行中的同步（安全终止：已拉取数据一致落库）。
    /// 返回是否确实有进行中的同步被置位（无则 false——未在跑/已完成）。
    pub fn cancel_sync(&self, account_id: i64) -> bool {
        let Ok(guard) = self.running_syncs.lock() else {
            return false;
        };
        guard
            .get(&account_id)
            .map(|flag| flag.store(true, std::sync::atomic::Ordering::Relaxed))
            .is_some()
    }

    /// 开发阶段 相关改进：当前是否有该账号的同步在进行。
    pub fn is_syncing(&self, account_id: i64) -> bool {
        self.running_syncs
            .lock()
            .map(|g| g.contains_key(&account_id))
            .unwrap_or(false)
    }

    /// 开发阶段 相关改进：升级清单拉取（https GET latest.json 原文；
    /// 解析与版本比较在壳侧——版本号来源 tauri package_info）。
    pub async fn fetch_latest_update_json(&self, url: &str) -> Result<String, JmailError> {
        // Android 无 Rust tokio reactor（UniFFI Kotlin dispatcher 驱动 poll）——
        // 网络段必须包 rt.spawn（签名零改动；join err → Store 分型，下同）。
        let url = url.to_string();
        let rt = self.rt.clone();
        let fut = rt.spawn(async move { jmail_protocol::https_get(&url).await });
        fut.await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?
            .map_err(JmailError::from)
    }

    /// debug 私网 TLS 例外（项目评审，debug 联测辅助开关）：与
    /// `fetch_latest_update_json` 同链路，仅多传 `allow_insecure_debug_tls`——
    /// true 且目标全部解析地址为私网/回环时跳过证书校验（jmail-protocol 内门控，
    /// 公网目标即使 true 也拒）。**release/既有调用恒传 false（或走旧方法），
    /// 字节语义零变化**；传输安全/v0.1k（rustls 锁 ring + webpki-roots only）不推翻。
    pub async fn fetch_latest_update_json_debug_tls(
        &self,
        url: &str,
        allow_insecure_debug_tls: bool,
    ) -> Result<String, JmailError> {
        let url = url.to_string();
        let rt = self.rt.clone();
        let fut = rt.spawn(async move {
            jmail_protocol::https_get_with_tls_policy(&url, allow_insecure_debug_tls).await
        });
        fut.await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?
            .map_err(JmailError::from)
    }

    /// 开发阶段 相关改进：转移邮件到目标文件夹（远端 UID COPY + 源 \Deleted 标记先行 →
    /// 本地 folder 迁移；目标须同账号。OAuth 账户远端操作暂未支持）。
    pub async fn move_message(
        &self,
        message_id: i64,
        target_folder_id: i64,
    ) -> Result<(), JmailError> {
        // 本地定位（uid/源 folder remote/账号；相关改进⑤⑥ 补取 Message-ID 头供
        // stale 复核 `UID SEARCH HEADER Message-ID` 寻真）
        let (account_id, uid, source_remote, message_id_header): (i64, i64, String, String) = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            let m = g
                .get_message(message_id)?
                .ok_or_else(|| JmailError::NotFound(format!("message {message_id}")))?;
            let f = g
                .get_folder(m.folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
            (m.account_id, m.uid, f.remote_name, m.message_id)
        };
        // 目标文件夹校验（同账号）
        // 相关改进⑪（开发阶段 追加）：补取 is_synced——目标夹未同步（本地先行
        // 新建夹，远端尚未落地/未确认）时直连远端 COPY 必撞
        // `[NONEXISTENT] Folder not exist!`（验收方副本实证）。
        let (target_remote, target_synced): (String, bool) = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            let f = g
                .get_folder(target_folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {target_folder_id}")))?;
            if f.account_id != account_id {
                return Err(JmailError::Config("目标文件夹跨账号".into()));
            }
            (f.remote_name, f.is_synced)
        };
        // ADR v0.2b 离线容错推广（开发阶段 追加）：目标夹未同步 → **本地先行，不触网**
        // ——本地立即迁移（用户可见成功）+ move 意图入 sync_op 队列（带源/目标
        // 远端名），待收取回放完成 CREATE 后自动执行 UID COPY（沿用 开发阶段 stale/
        // COPYUID 语义；回放器按 create 深度序先建目标夹再 COPY）。目标夹已
        // 同步时走下方远端先行原语义，行为零变化。
        if !target_synced {
            let payload = serde_json::json!({
                "op": "move_message",
                "message_id": message_id,
                "target_folder_id": target_folder_id,
                "source_remote": source_remote,
                "target_remote": target_remote,
                "uid": uid,
            });
            self.db_call(move |s| {
                // 先入队意图后迁移：若入队成功而迁移失败，回放器 COPY 成功后有
                // 本地落位兜底（engine move_op 回放）；反向顺序则可能出现「本地
                // 已迁、意图丢失」的静默半态（远端永不 COPY）。
                s.push_sync_op(
                    account_id,
                    Some(target_folder_id),
                    Some(message_id),
                    jmail_model::SyncOpType::Move,
                    &payload.to_string(),
                )?;
                s.move_message_to_folder(message_id, target_folder_id)
            })
            .await?;
            return Ok(());
        }
        // 远端先行（同 delete_folder 模式；失败即报错不落本地）
        // 相关改进⑦：COPY = 转移的**实质完成点**——COPY 成功后邮件已在
        // 目标夹，此后 \Deleted 标记/EXPUNGE 属清理步骤。验收方实测：MOVE 实际
        // 成功但弹报错（后续清理步骤失败被整报）→ 成功路径静默：清理步骤
        // 尽力而为（失败仅 stderr 记录，由下次同步收敛）；本地迁移同理
        // （远端已转移成功时本地库失败不再反转整个操作结果）。
        // ⑦追加：目标夹新 UID 回写——COPY 后邮件在目标夹获得新 UID，经
        // 目标夹 UIDNEXT-1 推定（select 目标夹即得）；不回写则后续远端操作
        // （取消垃圾等）按旧 uid 寻址 = QQ NONEXISTENT（验收方实测缺陷根因）。
        // 相关改进⑤⑥（开发阶段，验收方真实库复现）：QQ 反垃圾会把 INBOX/垃圾夹
        // 原件**服务端直接清理或过滤走**，本地行 stale——COPY 被拒
        // `[NONEXISTENT] Mails not exist, maybe already deleted or filtered`
        // （验收方实测三封真实退信全中）。语义上服务端已无此件 → 本地迁移收敛
        // **不报错**（邮件视图中入目标夹，服务端一致性由同步收敛）。
        // 相关改进⑪（开发阶段，验收方副本复现 COPY 被拒 `[NONEXISTENT] Folder
        // not exist!`）：目标夹为本地先行新建（ADR v0.2b）远端尚未落地——
        // CREATE 目标夹后重试 COPY 一次（幂等：已存在类拒绝同样重试）。
        let (stale_source, new_uid): (bool, i64) = {
            use jmail_protocol::MailProvider as _;
            // Android P0（UniFFI Kotlin dispatcher 驱动 poll，无 Rust tokio
            // reactor）：imap_params（db+解密）闭包外先行，网络段整体包
            // rt.spawn——裸 .await TcpStream 即 `there is no reactor running`
            // （panic=abort 进程死）；join err → Store 分型。
            let (icfg, user, secret, is_oauth) = self.imap_params(account_id).await?;
            if is_oauth {
                return Err(JmailError::Config("OAuth 账户远端操作暂未支持（本轮）".into()));
            }
            let rt = self.rt.clone();
            let fut = rt.spawn(async move {
                let mut stale_source = false;
                let mut c = ImapClient::new(icfg);
                c.connect().await?;
                c.login(&user, &secret).await?;
                c.select(&source_remote).await?;
                // 相关改进⑤⑥：COPYUID 捕获（固有方法，RFC 4315）——成功路径真实
                // (uidvalidity, uid)；(0,0) = 老服务器无 UIDPLUS → 回退 UIDNEXT-1 推定。
                let mut copied: Option<(u32, u32)> = None;
                match c
                    .copy_uid_with_copyuid(&source_remote, uid as u32, &target_remote)
                    .await
                {
                    Ok(cv) => copied = Some(cv),
                    Err(copy_err) => {
                        let low = copy_err.to_string().to_ascii_lowercase();
                        if is_stale_copy_reject(&low) {
                            // ⑤⑥ 复核（唯一允许的 stale 收敛入口）：源夹按 Message-ID
                            // 找真实 uid——命中 = 服务端仍有原件（本地 uid 错位），改
                            // 真实 uid 重试 COPY **一次**；零命中 = 服务端确已清理/
                            // 过滤 → 本地迁移收敛，零报错
                            let hits = if message_id_header.is_empty() {
                                Vec::new()
                            } else {
                                c.search_uid_message_id(&source_remote, &message_id_header)
                                    .await
                                    .unwrap_or_default()
                            };
                            match decide_stale_recovery(&hits) {
                                Some(real) => {
                                    eprintln!(
                                        "Jmail: MOVE 源 UID {uid} COPY 被拒但 Message-ID 复核命中 uid {real}（本地 uid 错位），重试 COPY 一次: {copy_err}"
                                    );
                                    copied = c
                                        .copy_uid_with_copyuid(&source_remote, real, &target_remote)
                                        .await
                                        .ok();
                                    if copied.is_none() {
                                        eprintln!("Jmail: MOVE 真实 uid {real} 重试 COPY 仍被拒，转本地迁移收敛");
                                        stale_source = true;
                                    }
                                }
                                None => {
                                    eprintln!(
                                        "Jmail: MOVE 源 UID {uid} 已被服务端清理（复核零命中），本地迁移收敛: {copy_err}"
                                    );
                                    stale_source = true;
                                }
                            }
                        } else if low.contains("nonexistent") || low.contains("not exist") {
                            // ⑪：目标夹远端不存在（本地先行夹）→ CREATE 后重试 COPY
                            match c.create_folder(&target_remote).await {
                                Ok(()) => {}
                                Err(ce) => {
                                    let cl = ce.to_string().to_ascii_lowercase();
                                    if !(cl.contains("already") || cl.contains("exist")) {
                                        let _ = c.logout().await;
                                        return Err(copy_err.into());
                                    }
                                    eprintln!("Jmail: MOVE 目标夹 CREATE 提示已存在（幂等重试 COPY）: {ce}");
                                }
                            }
                            copied = Some(
                                c.copy_uid_with_copyuid(&source_remote, uid as u32, &target_remote)
                                    .await?,
                            );
                        } else {
                            let _ = c.logout().await;
                            return Err(copy_err.into());
                        }
                    }
                }
                if stale_source {
                    let _ = c.logout().await;
                    // 本地迁移在 spawn 外补做（db_call 安全；此处只回报收敛标志）
                    return Ok((true, 0i64));
                }
                // ⑥：COPYUID 真实新 uid 优先（cv = 目标夹 uidvalidity 本轮不落库：
                // 行投影沿用源值，一致性由同步收敛）；缺失（cu=0）才回退推定
                let mut new_uid: i64 = 0;
                if let Some((_, cu)) = copied {
                    if cu > 0 {
                        new_uid = cu as i64;
                    }
                }
                if new_uid == 0 {
                    // R2 热修（P0-20261222）：无 COPYUID 时不再盲推定 UIDNEXT-1——
                    // 目标夹有并发新邮件/服务器语义偏差时推定错 → 本地
                    // UNIQUE(folder_id,uid,uidvalidity) 撞键整体回滚 = 全静默失败。
                    // 先对目标夹 SELECT + 按 Message-ID UID SEARCH 精确锁定 new_uid；
                    // SEARCH 不可用/零命中再回退 UIDNEXT-1 推定（撞键由本地
                    // needs_resync 降级兜底，见下方迁移段）。
                    if !message_id_header.is_empty() {
                        match c.select(&target_remote).await {
                            Ok(_) => match c
                                .search_uid_message_id(&target_remote, &message_id_header)
                                .await
                            {
                                Ok(hits) if !hits.is_empty() => {
                                    new_uid = *hits.last().expect("nonempty hits") as i64;
                                }
                                Ok(_) => {
                                    eprintln!("Jmail: MOVE 目标夹 Message-ID SEARCH 零命中（回退 UIDNEXT 推定）");
                                }
                                Err(se) => eprintln!(
                                    "Jmail: MOVE 目标夹 UID SEARCH 失败（回退 UIDNEXT 推定）: {se}"
                                ),
                            },
                            Err(e) => eprintln!(
                                "Jmail: MOVE 后目标夹 SELECT 失败（跳过 uid 精确定位）: {e}"
                            ),
                        }
                    }
                    if new_uid == 0 {
                        // 目标夹 UIDNEXT → 新 UID 推定（SEARCH 不可用时的回退路径；
                        // 撞键由本地降级兜底，不再静默整体回滚）
                        match c.select(&target_remote).await {
                            Ok(sel) if sel.uidnext > 1 => new_uid = sel.uidnext as i64 - 1,
                            Ok(_) => {}
                            Err(e) => eprintln!("Jmail: MOVE 后目标夹 UIDNEXT 探测失败（跳过 uid 回写）: {e}"),
                        }
                    }
                    // R2 热修：目标夹探测切换了选中夹——清理步骤 store_flags/
                    // expunge_folder 走 selected_or_err（不自动重选），必须先重选
                    // 源夹，否则无 COPYUID 服务器上源夹旧副本永不删除（隐性缺陷）。
                    if let Err(e) = c.select(&source_remote).await {
                        eprintln!("Jmail: MOVE 清理前重选源夹失败（源夹 \\Deleted 清理将被跳过）: {e}");
                    }
                }
                // 清理步骤（源夹删旧副本）：尽力而为——失败不反转转移结果
                if let Err(e) = c
                    .store_flags(&source_remote, &uid.to_string(), "+FLAGS.SILENT (\\Deleted)")
                    .await
                {
                    eprintln!("Jmail: MOVE 后源夹 \\Deleted 标记失败（转移已生效，忽略）: {e}");
                }
                if let Err(e) = c.expunge_folder(&source_remote).await {
                    eprintln!("Jmail: MOVE 后源夹 EXPUNGE 失败（转移已生效，忽略）: {e}");
                }
                let _ = c.logout().await;
                // 显式锁定闭包 Output（From<ProtocolError> 多 impl 候选，防 E0283 歧义）
                Ok::<_, JmailError>((false, new_uid))
            });
            let (stale, uid_out) = fut
                .await
                .map_err(|e| JmailError::Store(format!("join: {e}")))??;
            if stale {
                // 本地迁移（无远端动作 → 无 UID 回写；sync 收敛孤儿化）
                // R2 热修：失败不再 eprintln 静默——结构化 Err 上抛（UI 可见）。
                if let Err(e) = self
                    .db_call(move |s| s.move_message_to_folder(message_id, target_folder_id))
                    .await
                {
                    return Err(JmailError::Store(format!(
                        "服务端已清理源件，本地迁移失败: {e}"
                    )));
                }
            }
            (stale, uid_out)
        };
        if stale_source {
            return Ok(());
        }
        // 本地迁移 + sync_op（回放幂等；STORE 回放 开发阶段 已上线）——
        // 相关改进⑦：远端已转移成功时本地失败仅记录，不弹错
        //（列表旧位残留由下次同步收敛）。
        // 相关改进⑥：迁移+uid 回写走同事务（move_message_to_folder_and_uid）——
        // UNIQUE(folder_id,uid,uidvalidity) 撞键整体回滚并上抛明确错误（不静默）。
        let uid_write = move |s: &jmail_store::Store| -> Result<(), jmail_store::StoreError> {
            if new_uid > 0 {
                s.move_message_to_folder_and_uid(message_id, target_folder_id, new_uid)
            } else {
                s.move_message_to_folder(message_id, target_folder_id)
            }
        };
        if let Err(e) = self.db_call(uid_write).await {
            // R2 热修（P0-20261222）：撞 UNIQUE（推定 new_uid 与目标夹既有行冲突）
            // → 降级为无 uid 本地迁移 + 目标夹 needs_resync 标记（sync_state JSON，
            // 无 schema 变更）——远端 COPY 已成功绝不回滚；本地行先落位，uid 与
            // 一致性由下次同步收敛。降级仍失败 → 结构化 Err 上抛（UI toast 透传）。
            let collided = e.to_string().to_ascii_lowercase().contains("unique");
            if collided && new_uid > 0 {
                match self
                    .db_call(move |s| {
                        s.move_message_to_folder(message_id, target_folder_id)?;
                        s.mark_folder_resync(target_folder_id)
                    })
                    .await
                {
                    Ok(()) => {
                        eprintln!(
                            "Jmail: MOVE 推定 new_uid 撞键 → 降级无 uid 迁移 + 目标夹 needs_resync（folder {target_folder_id}，远端已成功）"
                        );
                        return Ok(());
                    }
                    Err(e2) => {
                        return Err(JmailError::Store(format!(
                            "远端已转移成功，本地迁移失败（详情稍后同步收敛）: {e2}"
                        )));
                    }
                }
            }
            // R2 热修：本地迁移失败不再 eprintln 静默——结构化 Err 上抛，
            // UI 侧 folder.movePartialDetail/toast.movePartialDetail 透传细节。
            return Err(JmailError::Store(format!(
                "远端已转移成功，本地迁移失败（详情稍后同步收敛）: {e}"
            )));
        }
        Ok(())
    }

    /// 开发阶段 相关改进：复制邮件到目标文件夹（远端 UID COPY **不删源**——与 move 的
    /// 唯一差别 = 无 \Deleted/CLOSE；本地插入目标夹副本行（新 uid=max+1，原
    /// flags 保持）列表立即可见，后续同步按 message_id 去重收敛。最小侵入：
    /// protocol copy_uid 复用（相关改进 已有），零 protocol 改动。
    pub async fn copy_message(
        &self,
        message_id: i64,
        target_folder_id: i64,
    ) -> Result<(), JmailError> {
        // 本地定位 + 原消息字段快照（NewMessage 投影用）
        let (account_id, uid, source_remote, src): (i64, i64, String, jmail_model::Message) = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            let m = g
                .get_message(message_id)?
                .ok_or_else(|| JmailError::NotFound(format!("message {message_id}")))?;
            let f = g
                .get_folder(m.folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
            (m.account_id, m.uid, f.remote_name, m)
        };
        // 目标夹校验（同账号）+ 相关改进⑪ 追加：取 is_synced（未同步目标夹判定）
        let (target_remote, target_synced): (String, bool) = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            let f = g
                .get_folder(target_folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {target_folder_id}")))?;
            if f.account_id != account_id {
                return Err(JmailError::Config("目标文件夹跨账号".into()));
            }
            (f.remote_name, f.is_synced)
        };
        // ADR v0.2b 离线容错推广（开发阶段 追加）：目标夹未同步 → **本地先行，不触网**
        // ——本地立即插入副本行（max+1，原 flags 保持，列表立即可见）+ copy 意图
        // 入队；收取回放 CREATE 目标夹后自动 UID COPY。已同步目标夹走远端先行
        // 原语义（下方），零回归。
        if !target_synced {
            let payload = serde_json::json!({
                "op": "copy_message",
                "message_id": message_id,
                "target_folder_id": target_folder_id,
                "source_remote": source_remote,
                "target_remote": target_remote,
                "uid": uid,
            });
            self.db_call(move |s| {
                let new_uid: i64 = s.conn.query_row(
                    "SELECT COALESCE(MAX(uid), 0) + 1 FROM message WHERE folder_id = ?1",
                    [target_folder_id],
                    |r| r.get(0),
                )?;
                let new_msg = NewMessage {
                    uuid: jmail_model::new_ulid(),
                    account_id,
                    folder_id: target_folder_id,
                    uid: new_uid,
                    uidvalidity: src.uidvalidity,
                    message_id: src.message_id.clone(),
                    in_reply_to: src.in_reply_to.clone(),
                    refs_json: src.refs_json.clone(),
                    subject: src.subject.clone(),
                    from_text: src.from_text.clone(),
                    recipients: src.recipients.clone(),
                    body_text: src.body_text.clone(),
                    received_at: src.received_at,
                    size: src.size,
                    flags: src.flags,
                    fetch_state: src.fetch_state,
                    ..Default::default()
                };
                s.insert_message(&new_msg)?;
                s.push_sync_op(
                    account_id,
                    Some(target_folder_id),
                    Some(message_id),
                    jmail_model::SyncOpType::Append,
                    &payload.to_string(),
                )
                .map(|_| ())
            })
            .await?;
            return Ok(());
        }
        let stale_source: bool = {
            use jmail_protocol::MailProvider as _;
            // Android P0：imap_params（db+解密）闭包外先行，网络段包 rt.spawn
            //（无 Rust tokio reactor 场景裸 .await 即 panic）；join err → Store。
            let (icfg, user, secret, is_oauth) = self.imap_params(account_id).await?;
            if is_oauth {
                return Err(JmailError::Config("OAuth 账户远端操作暂未支持（本轮）".into()));
            }
            let rt = self.rt.clone();
            let fut = rt.spawn(async move {
                let mut stale_source = false;
                let mut c = ImapClient::new(icfg);
                c.connect().await?;
                c.login(&user, &secret).await?;
                c.select(&source_remote).await?;
                // 相关改进⑤⑥：固有 copy_uid_with_copyuid（解析 COPYUID；本地副本行
                // uid 仍走 相关改进 的 max+1 口径，COPYUID 不落库）
                if let Err(copy_err) = c
                    .copy_uid_with_copyuid(&source_remote, uid as u32, &target_remote)
                    .await
                {
                    let low = copy_err.to_string().to_ascii_lowercase();
                    if is_stale_copy_reject(&low) {
                        eprintln!("Jmail: COPY 源 UID {uid} 已被服务端清理，本地副本收敛: {copy_err}");
                        stale_source = true;
                    } else if low.contains("nonexistent") || low.contains("not exist") {
                        match c.create_folder(&target_remote).await {
                            Ok(()) => {}
                            Err(ce) => {
                                let cl = ce.to_string().to_ascii_lowercase();
                                if !(cl.contains("already") || cl.contains("exist")) {
                                    let _ = c.logout().await;
                                    return Err(copy_err.into());
                                }
                                eprintln!("Jmail: COPY 目标夹 CREATE 提示已存在（幂等重试 COPY）: {ce}");
                            }
                        }
                        c.copy_uid_with_copyuid(&source_remote, uid as u32, &target_remote).await?;
                    } else {
                        let _ = c.logout().await;
                        return Err(copy_err.into());
                    }
                }
                let _ = c.logout().await;
                Ok::<_, JmailError>(stale_source)
            });
            fut
                .await
                .map_err(|e| JmailError::Store(format!("join: {e}")))??
        };
        if stale_source {
            // ⑤⑥ 同口径：源件服务端已无 → 本地插入副本（内容本地已存）
            let new_uid = self
                .db_call(move |s| {
                    s.conn
                        .query_row(
                            "SELECT COALESCE(MAX(uid), 0) + 1 FROM message WHERE folder_id = ?1",
                            [target_folder_id],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(StoreError::from)
                })
                .await?;
            let new_msg = NewMessage {
                uuid: jmail_model::new_ulid(),
                account_id,
                folder_id: target_folder_id,
                uid: new_uid,
                uidvalidity: src.uidvalidity,
                message_id: src.message_id.clone(),
                in_reply_to: src.in_reply_to.clone(),
                refs_json: src.refs_json.clone(),
                subject: src.subject.clone(),
                from_text: src.from_text.clone(),
                recipients: src.recipients.clone(),
                body_text: src.body_text.clone(),
                received_at: src.received_at,
                size: src.size,
                flags: src.flags,
                fetch_state: src.fetch_state,
                ..Default::default()
            };
            self.db_call(move |s| match s.insert_message(&new_msg)? {
                _ => Ok(()),
            })
            .await?;
            return Ok(());
        }
        // 本地插入目标夹副本（insert_message 统一入口：thread_for/snippet/fts 全自动）
        let new_uid = self
            .db_call(move |s| {
                s.conn.query_row(
                    "SELECT COALESCE(MAX(uid), 0) + 1 FROM message WHERE folder_id = ?1",
                    [target_folder_id],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(StoreError::from)
            })
            .await?;
        let new_msg = NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id,
            folder_id: target_folder_id,
            uid: new_uid,
            uidvalidity: src.uidvalidity,
            message_id: src.message_id.clone(),
            in_reply_to: src.in_reply_to.clone(),
            refs_json: src.refs_json.clone(),
            subject: src.subject.clone(),
            from_text: src.from_text.clone(),
            recipients: src.recipients.clone(),
            body_text: src.body_text.clone(),
            received_at: src.received_at,
            size: src.size,
            flags: src.flags,
            fetch_state: src.fetch_state,
            ..Default::default()
        };
        self.db_call(move |s| match s.insert_message(&new_msg)? {
            _ => Ok(()),
        })
        .await?;
        Ok(())
    }
}

impl JmailCore {
    /// 库访问（spawn_blocking 包装，rusqlite 阻塞语义隔离出 async 线程池）。
    async fn db_call<T, F>(&self, f: F) -> Result<T, JmailError>
    where
        T: Send + 'static,
        F: FnOnce(&Store) -> Result<T, StoreError> + Send + 'static,
    {
        let db = self.db.clone();
        let rt = self.rt.clone();
        rt.spawn_blocking(move || {
            let g = db.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            f(&g).map_err(JmailError::from)
        })
        .await
        .map_err(|e| JmailError::Store(format!("join: {e}")))?
    }

    /// 账户的 IMAP 连接参数 + 凭据（KeyStore 解出，零落地）。
    async fn imap_params(
        &self,
        account_id: i64,
    ) -> Result<(ImapConfig, String, String, bool), JmailError> {
        let acc = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?;
        let host =
            acc.imap_host.clone().ok_or_else(|| JmailError::Config("账户缺 imap_host".into()))?;
        let port = acc.imap_port.ok_or_else(|| JmailError::Config("账户缺 imap_port".into()))? as u16;
        let security =
            acc.imap_security.ok_or_else(|| JmailError::Config("账户缺 imap_security".into()))?;
        let is_oauth = acc.auth_type == AuthType::OAuth2;
        if !jmail_protocol::plaintext_allowed(security, is_oauth) {
            return Err(JmailError::Config("OAuth 账户禁止明文 IMAP（安全策略 §8.3）".into()));
        }
        let secret = self.keystore().get(&acc.cred_ref).await.map_err(JmailError::from)?;
        let secret = String::from_utf8(secret.as_bytes().to_vec())
            .map_err(|_| JmailError::Crypto("凭据非 UTF-8".into()))?;
        // 相关改进：OAuth2 账户的 access token 由「浏览器授权 → code 换 token」
        // 流程写入 keystore；若用户只是选了 OAuth2 档却没走授权（凭据为空），必须给
        // **明确错误**，而不是把空串丢给服务器换取含糊的认证失败。
        // 这也是真机判据⑤「选 OAuth2 档应报 CLIENT_ID 类明确错误」的落点。
        if is_oauth && secret.trim().is_empty() {
            return Err(JmailError::Config(
                "OAuth2 账户尚未完成授权：缺少 access token（请先完成浏览器授权；若应用未配置 CLIENT_ID，该通道暂不可用）"
                    .into(),
            ));
        }
        // 开发阶段：代理注入（None=直连回归；配置非法 → Err 上抛，杜绝静默直连）
        let icfg = ImapConfig::new(host, port, security).with_proxy(self.proxy_target().map_err(JmailError::Config)?);
        Ok((icfg, acc.email.clone(), secret, is_oauth))
    }

    /// 账户的 SMTP 连接参数 + 发件地址 + 凭据。
    async fn smtp_params(
        &self,
        account_id: i64,
    ) -> Result<(jmail_protocol::smtp::SmtpConfig, String, String), JmailError> {
        let acc = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?;
        let host =
            acc.smtp_host.clone().ok_or_else(|| JmailError::Config("账户缺 smtp_host".into()))?;
        let port = acc.smtp_port.ok_or_else(|| JmailError::Config("账户缺 smtp_port".into()))? as u16;
        let security =
            acc.smtp_security.ok_or_else(|| JmailError::Config("账户缺 smtp_security".into()))?;
        let is_oauth = acc.auth_type == AuthType::OAuth2;
        if !jmail_protocol::plaintext_allowed(security, is_oauth) {
            return Err(JmailError::Config("OAuth 账户禁止明文 SMTP（安全策略 §5/§8.3）".into()));
        }
        let secret = self.keystore().get(&acc.cred_ref).await.map_err(JmailError::from)?;
        let secret = String::from_utf8(secret.as_bytes().to_vec())
            .map_err(|_| JmailError::Crypto("凭据非 UTF-8".into()))?;
        // 开发阶段：代理注入（同 imap_params 口径）
        let scfg = jmail_protocol::smtp::SmtpConfig::new(host, port, security)
            .with_proxy(self.proxy_target().map_err(JmailError::Config)?);
        Ok((scfg, acc.email, secret))
    }

    async fn store_sent_copy(&self, task: &SendTask) -> Result<Option<i64>, JmailError> {
        let sent = self
            .db_call({
                let account_id = task.account_id;
                move |s| {
                    Ok(s.list_folders(account_id)?
                        .into_iter()
                        .find(|f| f.special_use == Some(SpecialUse::Sent))
                        .map(|f| (f.id, f.uidvalidity)))
                }
            })
            .await?;
        let Some((folder_id, uidvalidity)) = sent else {
            return Ok(None);
        };
        let full_mime = String::from_utf8_lossy(&task.mime).into_owned();
        let body_text = jmail_mail::parse_text_body(&task.mime).unwrap_or_default();
        let recipients = task.rcpts.join(", ");
        let new_msg = NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id: task.account_id,
            folder_id,
            // 本地副本占位 UID（APPENDUID 回填 → 开发阶段；负 uidvalidity 标记未对账）
            uid: (jmail_model::now_epoch_ms() % 1_000_000_000) as i64,
            uidvalidity: -uidvalidity.max(1),
            message_id: task.message_id.clone(),
            subject: task.subject.clone(),
            from_text: task.from_email.clone(),
            recipients,
            body_text,
            raw_ref: Some(self.blob.write(task.account_id, &task.mime).map_err(JmailError::from)?),
            sent_at: Some(jmail_model::now_epoch_ms()),
            received_at: jmail_model::now_epoch_ms(),
            flags: jmail_model::msg_flags::SEEN,
            fetch_state: jmail_model::FetchState::Full,
            ..Default::default()
        };
        let _ = full_mime;
        let id = self.db_call(move |s| Ok(s.insert_message(&new_msg)?)).await?;
        Ok(match id {
            InsertOutcome::Inserted(i) | InsertOutcome::DedupFlagsUpdated(i) => Some(i),
        })
    }

    async fn attempt_send(&self, task: SendTask) -> Result<SendReceipt, JmailError> {
        let outbox_id = task.outbox_id;
        let attempts_before = self
            .db_call(move |s| Ok(s.get_outbox(outbox_id)?.map(|o| o.attempts).unwrap_or(0)))
            .await?;
        let attempts = attempts_before + 1;
        self.db_call(move |s| {
            s.update_outbox_state(outbox_id, OutboxState::Sending, attempts, None, None, None)
        })
        .await?;

        let rt = self.rt.clone();
        let from_email = task.from_email.clone();
        let secret = task.secret.clone();
        let rcpts = task.rcpts.clone();
        let mime = task.mime.clone();
        let smtp_cfg = task.smtp_cfg.clone();
        let send_result = rt
            .spawn(async move {
                let mut c = SmtpClient::new(smtp_cfg);
                c.connect().await?;
                // 相关改进：AUTH 机制协商（LOGIN 优先于 PLAIN；QQ 仅 LOGIN 可用）
                c.auth(&from_email, &secret).await?;
                let reply = c.send(&from_email, &rcpts, &mime).await?;
                c.quit().await?;
                Ok::<_, jmail_protocol::ProtocolError>(reply)
            })
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")));

        match send_result {
            Ok(Ok(_reply)) => {
                let sent_message_id = self.store_sent_copy(&task).await.unwrap_or(None);
                self.db_call({
                    let outbox_id = task.outbox_id;
                    move |s| {
                        s.update_outbox_state(
                            outbox_id,
                            OutboxState::Sent,
                            attempts,
                            None,
                            None,
                            sent_message_id,
                        )
                    }
                })
                .await?;
                Ok(SendReceipt {
                    outbox_id: task.outbox_id,
                    state: "sent".into(),
                    message_row_id: sent_message_id.unwrap_or(-1),
                    detail: task.pgp_note.clone(),
                })
            }
            Ok(Err(e)) => {
                self.mark_send_failure(task, attempts, e.to_string()).await?;
                Ok(self.receipt_after_failure(outbox_id, attempts, e.to_string()))
            }
            Err(e) => {
                let msg = e.to_string();
                self.mark_send_failure(task, attempts, msg.clone()).await?;
                Ok(self.receipt_after_failure(outbox_id, attempts, msg))
            }
        }
    }

    async fn mark_send_failure(
        &self,
        task: SendTask,
        attempts: i64,
        err: String,
    ) -> Result<(), JmailError> {
        let now = jmail_model::now_epoch_ms();
        if attempts < jmail_protocol::smtp::SMTP_MAX_ATTEMPTS {
            let next = now + jmail_protocol::smtp::smtp_retry_delay_ms(attempts);
            let outbox_id = task.outbox_id;
            self.db_call(move |s| {
                s.update_outbox_state(
                    outbox_id,
                    OutboxState::Retrying,
                    attempts,
                    Some(&err),
                    Some(next),
                    None,
                )
            })
            .await
            .map(|_| ())
        } else {
            let outbox_id = task.outbox_id;
            self.db_call(move |s| {
                s.update_outbox_state(outbox_id, OutboxState::Failed, attempts, Some(&err), None, None)
            })
            .await
            .map(|_| ())
        }
    }

    fn receipt_after_failure(&self, outbox_id: i64, attempts: i64, err: String) -> SendReceipt {
        if attempts < jmail_protocol::smtp::SMTP_MAX_ATTEMPTS {
            SendReceipt { outbox_id, state: "retrying".into(), message_row_id: -1, detail: err }
        } else {
            SendReceipt { outbox_id, state: "failed".into(), message_row_id: -1, detail: err }
        }
    }
}

/// 投影层补填 `safe_html`（`get_message` 与 `list_thread_messages` 共用）：
/// `body_html_ref` → blobs 读出 → ammonia 白名单净化 → 过滤存量 MIME 源文误存
/// （开发阶段）。非 HTML 消息（ref = None）保持 `safe_html = None`。只做同步 blob 读，
/// 不跨 await、不持 DB 锁。放 impl 外避免被 `#[uniffi::export]` 当 FFI 方法导出。
fn fill_safe_html(blob: &BlobStore, rec: &mut MessageRecord, body_html_ref: Option<&str>) {
    if let Some(r) = body_html_ref {
        let sanitized = blob
            .read(r)
            .ok()
            .map(|raw| jmail_mail::sanitize_html(&String::from_utf8_lossy(&raw)));
        // 存量兜底：blobs 里的 HTML 若仍是源文形态（开发阶段 误存）→ 丢弃，
        // 阅读窗回落 body_text（已二次解析），绝不渲染 MIME 源文。
        rec.safe_html = sanitized.filter(|h| !jmail_mail::looks_like_mime_body(h));
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl JmailCore {
    /// 添加账户（手动 IMAP/SMTP 配置 + 口令/授权码；凭据经 KeyStore 落盘）。返回 account_id。
    /// 免费档上限 5 账户在 core 权威校验（01 §2.1；开发阶段 缺口 #10 从 UI 上移）。
        /// 开发阶段 相关改进①：重新授权（密码重验证）——读库配置 + 新凭据 test_connection
    /// 复用（IMAP/SMTP 分探）→ **成功才**覆盖 KeyStore（失败旧凭据保留）。
    pub async fn update_account_secret(
        &self,
        account_id: i64,
        new_secret: String,
    ) -> Result<(), JmailError> {
        let acc = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?;
        let cfg = AccountConfig {
            provider: acc.provider,
            auth_type: acc.auth_type,
            email: acc.email.clone(),
            display_name: acc.display_name.clone(),
            color: acc.color.clone(),
            imap_host: acc.imap_host.clone(),
            imap_port: acc.imap_port,
            imap_security: acc.imap_security,
            smtp_host: acc.smtp_host.clone(),
            smtp_port: acc.smtp_port,
            smtp_security: acc.smtp_security,
            pop3_host: acc.pop3_host.clone(),
            pop3_port: acc.pop3_port,
            pop3_security: acc.pop3_security,
            sync_window_days: acc.sync_window_days,
        };
        // 先验证（复用既有分探；失败即报错，旧凭据不动）
        self.test_connection(cfg, new_secret.clone()).await?;
        // 成功 → 覆盖 KeyStore（cred_ref 不变）
        self.keystore()
            .put(&acc.cred_ref.clone(), SecretVec::new(new_secret.into_bytes()))
            .await
            .map_err(JmailError::from)?;
        Ok(())
    }
    pub async fn add_account(&self, cfg: AccountConfig, secret: String) -> Result<i64, JmailError> {
        // 相关改进（真机判据④挖出）：OAuth2 凭据必须是**授权流写入的访问令牌**，
        // 不接受手填密码。此前只在 imap_params 里判「secret 是否为空」——填个密码即绕过
        // （真机实录 addAccount id=2 provider=IMAP authType=O_AUTH2 竟保存成功，直到同步才报 DNS 错误）。
        // 现在在 add_account 阶段即拒绝，并给明确文案。约定：授权流写 keystore 时加 oauth2: 前缀。
        if cfg.auth_type == AuthType::OAuth2 && !secret.starts_with(OAUTH2_TOKEN_PREFIX) {
            return Err(JmailError::Config(
                "OAuth2 账户必须通过「授权登录」完成浏览器授权（凭据须为授权流写入的访问令牌，不接受手工填写的密码）；若本应用未配置 CLIENT_ID，该通道暂不可用"
                    .into(),
            ));
        }
        let enabled = self.db_call(|s| s.count_enabled_accounts()).await?;
        // 2026-12-12：上限感知 Pro——激活后不限（-1）
        let limit = self.effective_account_limit().await;
        if limit >= 0 && enabled >= limit {
            return Err(JmailError::Config(format!(
                "免费版最多 {limit} 个账户（当前 {enabled} 个）；激活 VIP 可解除此限制"
            )));
        }
        let uuid = jmail_model::new_ulid();
        let cred_ref = format!("cred:{uuid}");
        self.keystore()
            .put(&cred_ref, SecretVec::new(secret.into_bytes()))
            .await
            .map_err(JmailError::from)?;
        let input = NewAccountInput {
            uuid,
            provider: cfg.provider,
            auth_type: cfg.auth_type,
            email: cfg.email.clone(),
            display_name: cfg.display_name.clone(),
            color: cfg.color.clone(),
            oauth_provider: None,
            oauth_subject: None,
            imap_host: cfg.imap_host.clone(),
            imap_port: cfg.imap_port,
            imap_security: cfg.imap_security,
            smtp_host: cfg.smtp_host.clone(),
            smtp_port: cfg.smtp_port,
            smtp_security: cfg.smtp_security,
            pop3_host: cfg.pop3_host.clone(),
            pop3_port: cfg.pop3_port,
            pop3_security: cfg.pop3_security,
            cred_ref: cred_ref.clone(),
            sync_window_days: cfg.sync_window_days,
            last_sync_at: None,
        };
        let account_id = self.db_call(move |s| s.insert_account(&input)).await?;
        let email = cfg.email;
        let display_name = cfg.display_name;
        self.db_call(move |s| s.insert_identity(account_id, &email, display_name.as_deref(), true))
            .await?;
        Ok(account_id)
    }


    /// POP3 分支的首轮/增量同步（`sync_plan == SyncBranch::Pop3`）。
    ///
    /// 语义与 IMAP 分支的差异（07 §4）：以 UIDL 去重、`TOP 0` 预检、`RETR` 拉全量体，
    /// 无 IDLE、无 \Flagged 回写；`orphaned`（服务端已删）语义不适用于 POP3 → 恒 0。
    async fn sync_account_pop3(
        &self,
        account_id: i64,
        cb: Box<dyn SyncProgressCallback>,
    ) -> Result<SyncReport, JmailError> {
        if self.idle_slot_busy(account_id)? {
            return Err(JmailError::Config(format!(
                "账号 {account_id} 的 IDLE 实时通道正在运行：POP3 与 IDLE 不可同账号并行"
            )));
        }
        let (pcfg, user, secret, is_oauth) = pop3_params(self, account_id).await?;
        let window_days = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .map(|a| a.sync_window_days)
            .unwrap_or(0);
        let (tx, mut rx) = mpsc::unbounded_channel::<jmail_sync::SyncEvent>();
        let db = self.db.clone();
        let rt = self.rt.clone();
        let blob = self.blob.clone();
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let mut guard = self
                .running_syncs
                .lock()
                .map_err(|e| JmailError::Config(format!("running_syncs poisoned: {e}")))?;
            guard.insert(account_id, cancel_flag.clone());
        }
        let sync_task = rt.spawn(async move {
            let mut client = jmail_protocol::pop3::Pop3Client::new(pcfg);
            client.connect().await?;
            if is_oauth {
                client.auth_xoauth2(&user, &secret).await?;
            } else {
                client.login(&user, &secret).await?;
            }
            let mut engine = jmail_sync::Pop3SyncEngine::new(&mut client, db, account_id, tx);
            engine.blob = Some(blob);
            engine.cancel = Some(cancel_flag);
            engine.sync_window_days = window_days;
            engine.full_sync().await
        });
        let new_mail_ids = Arc::new(Mutex::new(Vec::<i64>::new()));
        let forward = {
            let rt = self.rt.clone();
            let new_mail_ids = Arc::clone(&new_mail_ids);
            rt.spawn(async move {
                while let Some(ev) = rx.recv().await {
                    if let Some(mid) = ev.message_id {
                        if let Ok(mut v) = new_mail_ids.lock() {
                            v.push(mid);
                        }
                    }
                    cb.on_event(SyncEventRecord {
                        account_id: ev.account_id,
                        kind: format!("{:?}", ev.kind),
                        folder: ev.folder,
                        detail: ev.detail,
                    });
                }
            })
        };
        let result = sync_task
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")));
        if let Ok(mut guard) = self.running_syncs.lock() {
            guard.remove(&account_id);
        }
        let stats = result??;
        let _ = forward.await;
        let _ = self.db_call(|s| Ok(s.checkpoint_wal_truncate())).await;
        let ids = new_mail_ids.lock().map(|v| v.clone()).unwrap_or_default();
        if stats.pulled_new > 0 && !ids.is_empty() {
            let _ = self.apply_rules_to_new_mail(account_id, &ids).await;
        }
        Ok(SyncReport {
            pulled_new: stats.pulled_new as i64,
            flags_updated: stats.flags_updated as i64,
            // POP3 无服务端删除可见性（UIDL 只增）→ orphaned 恒 0
            orphaned: 0,
            conflict_count: self.db_call(|s| s.count_conflicts()).await.unwrap_or(0),
        })
    }

    /// 全量首同步（folders + 最近 N=500 封 + FTS 索引），进度经回调**实时**推送
    /// （开发阶段 缺口 #7：开发阶段 为完成后回放，现改 mpsc → 转发任务即时回调）。
    pub async fn sync_account(
        &self,
        account_id: i64,
        cb: Box<dyn SyncProgressCallback>,
    ) -> Result<SyncReport, JmailError> {
        // 相关改进（方案 §2.1「账户 IMAP/POP3/SMTP」+「首次同步/增量」）：
        // 按 `sync_plan(provider)` 显式分流——POP3 的 UIDL/RETR 语义与 IMAP 的
        // UID 窗口不可互换，硬塞进 full_sync() 会算错增量。
        let provider = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?
            .provider;
        match jmail_sync::sync_plan(provider) {
            jmail_sync::SyncBranch::Pop3 => {
                return self.sync_account_pop3(account_id, cb).await;
            }
            jmail_sync::SyncBranch::NotImplemented(what) => {
                return Err(JmailError::Config(format!(
                    "{what} 通道尚未落地（sync_plan 分流；当前支持 IMAP/POP3）"
                )));
            }
            jmail_sync::SyncBranch::ImapLike => {}
        }

        // P1-7③ 对称互斥：IDLE 通道在跑时拒绝全量同步（同账号双连接 = 双份增量
        // 拉取/重复入库/状态竞争）。先让调用方 stop_idle。
        if self.idle_slot_busy(account_id)? {
            return Err(JmailError::Config(format!(
                "账号 {account_id} 的 IDLE 实时通道正在运行：同账号不允许同时 full_sync + IDLE，请先 stop_idle"
            )));
        }
        let (imap_cfg, user, secret, is_oauth) = self.imap_params(account_id).await?;
        // T2（相关改进 收信窗口生效）：账户设置的天数注入引擎——引擎只在
        // **首同步**把它转成 IMAP `SINCE` 裁剪（0/≥36500 = 全量；增量永不裁剪）。
        let window_days = self
            .db_call(move |s| s.get_account(account_id))
            .await?
            .map(|a| a.sync_window_days)
            .unwrap_or(0);
        let (tx, mut rx) = mpsc::unbounded_channel::<jmail_sync::SyncEvent>();
        let db = self.db.clone();
        let rt = self.rt.clone();
        let blob = self.blob.clone();
        // 开发阶段 相关改进：取消旗标注册（cancel_sync 可随时置位）
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let mut guard = self
                .running_syncs
                .lock()
                .map_err(|e| JmailError::Config(format!("running_syncs poisoned: {e}")))?;
            guard.insert(account_id, cancel_flag.clone());
        }
        // 同步任务（blob 句柄注入 → HTML part 落 blobs）
        let sync_task = rt.spawn(async move {
            let mut client = ImapClient::new(imap_cfg);
            client.connect().await?;
            if is_oauth {
                client.login_xoauth2(&user, &secret).await?;
            } else {
                client.login(&user, &secret).await?;
            }
            let mut engine = jmail_sync::SyncEngine::new(&mut client, db, account_id, tx);
            engine.creds = Some(jmail_sync::LoginCreds { username: user, secret, xoauth2: is_oauth });
            engine.blob = Some(blob);
            engine.cancel = Some(cancel_flag);
            engine.sync_window_days = window_days;
            let outcome = engine.full_sync().await?;
            Ok::<_, JmailError>(outcome)
        });
        // 实时转发任务：事件到达即回调（tx 在同步任务结束时 drop → 本任务自然收尾）
        // 开发阶段：逐封新邮件 rowid 同步收集（收尾统一应用 incoming 过滤规则——
        // 相关改进 P1② 执行引擎挂收信链；动作全部本地先行，见 apply_rules_to_new_mail）。
        let new_mail_ids = Arc::new(Mutex::new(Vec::<i64>::new()));
        let forward = {
            let rt = self.rt.clone();
            let new_mail_ids = Arc::clone(&new_mail_ids);
            rt.spawn(async move {
                while let Some(ev) = rx.recv().await {
                    if let Some(mid) = ev.message_id {
                        if let Ok(mut v) = new_mail_ids.lock() {
                            v.push(mid);
                        }
                    }
                    cb.on_event(SyncEventRecord {
                        account_id: ev.account_id,
                        kind: format!("{:?}", ev.kind),
                        folder: ev.folder,
                        detail: ev.detail,
                    });
                }
            })
        };
        let result = sync_task
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")));
        // 注销旗标（无论成败）
        if let Ok(mut guard) = self.running_syncs.lock() {
            guard.remove(&account_id);
        }
        let report = result??;
        // 等转发收尾（同步任务结束后残留事件冲刷）
        let _ = forward.await;
        // 相关改进 ②：同步是写密集段——收尾主动 TRUNCATE checkpoint，
        // 收编本轮 WAL（防 131MB 级积压；打开时另有 32MB 阈值兜底）。
        let _ = self.db_call(|s| Ok(s.checkpoint_wal_truncate())).await;
        // 开发阶段：新邮件过滤规则应用（best-effort——单条动作失败不阻断同步结果；
        // 引擎自身失败仅丢弃本轮规则应用，不影响 report 数据面）。
        let ids = new_mail_ids
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default();
        if report.pulled_new > 0 && !ids.is_empty() {
            let _ = self.apply_rules_to_new_mail(account_id, &ids).await;
        }
        Ok(SyncReport {
            pulled_new: report.pulled_new as i64,
            flags_updated: report.flags_updated as i64,
            orphaned: report.orphaned as i64,
            // core-cap：冲突出口数据面（库内待处理冲突总数；失败按 0 兜底不阻断同步）
            conflict_count: self.db_call(|s| s.count_conflicts()).await.unwrap_or(0),
        })
    }

    /// 会话列表（分页；置顶优先 → 最近活跃）。
    /// 开发阶段 相关改进：folder 过滤（Some = 仅含该文件夹邮件的会话；None = 账号全量）。
    pub async fn list_threads(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummaryRecord>, JmailError> {
        let rows = self
            .db_call(move |s| s.list_threads(account_id, folder_id, offset, limit))
            .await?;
        Ok(rows.into_iter().map(thread_record_from).collect())
    }

    /// 文件夹列表。display_name 兜底解码 modified UTF-7（相关改进 存量行；
    /// remote_name 永远保留服务器原编码，SELECT/EXAMINE 协议操作不受影响）。
    pub async fn list_folders(&self, account_id: i64) -> Result<Vec<FolderRecord>, JmailError> {
        let folders = self.db_call(move |s| s.list_folders(account_id)).await?;
        let mut out: Vec<FolderRecord> = folders
            .into_iter()
            .map(|f| FolderRecord {
                id: f.id,
                account_id: f.account_id,
                remote_name: f.remote_name,
                display_name: records::maybe_decode_folder_display(f.display_name),
                special_use: f.special_use,
                uidvalidity: f.uidvalidity,
                last_uid: f.last_uid,
                is_synced: f.is_synced,
                parent_id: f.parent_id,
                is_protected: f.is_protected,
                delimiter: f.delimiter,
                is_selectable: f.is_selectable,
                is_no_inferiors: f.is_noinferiors,
            })
            .collect();
        // 全端统一文件夹排序（Windows/Android/Harmony 同一口径）：五标准固定前缀，
        // 其余（自定义 + 额外 special-use）保持 store 的服务器 LIST 原序（稳定排序）。
        records::sort_folder_records(&mut out);
        Ok(out)
    }

    /// 开发阶段 相关改进：新建文件夹。
    /// ADR v0.1o（离线容错操作模式）：**本地先行落库 + 远端 CREATE 尽力而为**——
    /// 远端不可达/凭据缺失/OAuth 暂不支持时**不再阻断**（本地优先 本地优先：离线场景
    /// 本地操作全功能可用），改将远端 CREATE 意图入 sync_op 队列（复用 Append
    /// 类型 + `{"op":"create_folder",…}` 专用载荷；回放器对未知载荷安全跳过），
    /// 待可达波次统一回放（推广计划见 ADR 草案）。远端可达时仍先行成功（原语义
    /// 保留：服务器先建夹，远端名权威）。
    pub async fn create_folder(
        &self,
        account_id: i64,
        parent_folder_id: Option<i64>,
        display_name: &str,
    ) -> Result<FolderRecord, JmailError> {
        let display_name = display_name.trim();
        if display_name.is_empty() {
            return Err(JmailError::Config("文件夹名不能为空".into()));
        }
        let parent_remote = match parent_folder_id {
            Some(pid) => {
                let f = self
                    .db_call(move |s| s.get_folder(pid))
                    .await?
                    .ok_or_else(|| JmailError::NotFound(format!("folder {pid}")))?;
                Some(f.remote_name)
            }
            None => None,
        };
        let remote_name = match &parent_remote {
            Some(p) => format!("{p}/{display_name}"),
            None => display_name.to_string(),
        };
        // 远端 CREATE 尽力而为（失败不阻断——ADR v0.1o；成功 = 原远端先行语义）
        // Android P0：网络段包 rt.spawn（无 Rust tokio reactor 裸 .await 即 panic）；
        // JoinError 与远端失败同归 remote_pending（原 attempt.is_err() 语义等价）。
        let mut remote_pending = false;
        match self.imap_params(account_id).await {
            Ok((icfg, email, secret, false)) => {
                let rn_remote = remote_name.clone();
                let rt = self.rt.clone();
                let fut = rt.spawn(async move {
                    let mut c = ImapClient::new(icfg);
                    c.connect().await?;
                    c.login(&email, &secret).await?;
                    c.create_folder(&rn_remote).await?;
                    let _ = c.logout().await;
                    Ok::<(), JmailError>(())
                });
                let attempt = match fut.await {
                    Ok(inner) => inner,
                    Err(e) => Err(JmailError::Store(format!("join: {e}"))),
                };
                if attempt.is_err() {
                    remote_pending = true;
                }
            }
            _ => remote_pending = true, // OAuth 暂未支持 / 凭据或配置缺失 → 队列
        }
        // 本地落库（立即生效；失败即报错仍成立——本地写错误必须上抛）
        let dn = display_name.to_string();
        let rn = remote_name.clone();
        let pid = parent_folder_id;
        let id = self
            .db_call(move |s| s.create_folder(account_id, &rn, &dn, pid))
            .await?;
        if remote_pending {
            let rn_q = remote_name.clone();
            let fid = id;
            self.db_call(move |s| {
                let payload = serde_json::json!({
                    "op": "create_folder",
                    "remote_name": rn_q,
                    "folder_id": fid,
                });
                s.push_sync_op(account_id, None, None, SyncOpType::Append, &payload.to_string())
            })
            .await?;
        }
        let f = self
            .db_call(move |s| s.get_folder(id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {id}")))?;
        Ok(FolderRecord {
            id: f.id,
            account_id: f.account_id,
            remote_name: f.remote_name,
            display_name: records::maybe_decode_folder_display(f.display_name),
            special_use: f.special_use,
            uidvalidity: f.uidvalidity,
            last_uid: f.last_uid,
            is_synced: f.is_synced,
            parent_id: f.parent_id,
            is_protected: f.is_protected,
            delimiter: f.delimiter,
            is_selectable: f.is_selectable,
            is_no_inferiors: f.is_noinferiors,
        })
    }

    /// 开发阶段 相关改进：重命名（远端 RENAME 先行 → 本地落库；保护夹只改显示名）。
    pub async fn rename_folder(
        &self,
        folder_id: i64,
        display_name: &str,
    ) -> Result<(), JmailError> {
        let display_name = display_name.trim();
        if display_name.is_empty() {
            return Err(JmailError::Config("文件夹名不能为空".into()));
        }
        let f = self
            .db_call(move |s| s.get_folder(folder_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {folder_id}")))?;
        let remote_change = if f.is_protected {
            None
        } else {
            // 远端名 = 父路径 + / + 新显示名（取旧远端名的父段）
            let new_remote = match f.remote_name.rsplit_once('/') {
                Some((p, _)) => format!("{p}/{display_name}"),
                None => display_name.to_string(),
            };
            Some(new_remote)
        };
        if let Some(rn) = &remote_change {
            // Android P0：网络段包 rt.spawn（无 Rust tokio reactor 裸 .await 即
            // panic）；远端失败保持原语义直接上抛，join err → Store 分型。
            let (icfg, email, secret, is_oauth) = self.imap_params(f.account_id).await?;
            if is_oauth {
                return Err(JmailError::Config("OAuth 账户文件夹远端操作暂未支持（本轮）".into()));
            }
            let old_remote = f.remote_name.clone();
            let rn_owned = rn.clone();
            let rt = self.rt.clone();
            let fut = rt.spawn(async move {
                let mut c = ImapClient::new(icfg);
                c.connect().await?;
                c.login(&email, &secret).await?;
                c.rename_folder(&old_remote, &rn_owned).await?;
                let _ = c.logout().await;
                Ok::<_, JmailError>(())
            });
            fut.await
                .map_err(|e| JmailError::Store(format!("join: {e}")))??;
        }
        let dn = display_name.to_string();
        self.db_call(move |s| s.rename_folder(folder_id, &dn, remote_change.as_deref()))
            .await?;
        Ok(())
    }

    /// 开发阶段 相关改进：删除文件夹（远端 DELETE 先行 → 本地级联；保护夹拒绝）。
    /// 相关改进 重排：①plan 只读收集子树（parent_id BFS ∪ 路径前缀补集）；
    /// ②远端逐夹 DELETE（父夹必须成功；子夹尽力而为——服务器常随父级联删除，
    /// 子夹已不存在时失败仅记录不阻断）；③本地事务级联（sync_op/message_label/
    /// attachment/message/孤儿 thread/folder 依赖序——FOREIGN KEY 真根因闭环）；
    /// ④blob 文件清理（BlobStore::remove）；⑤错误友好化（FK 残留兜底文案）。
    pub async fn delete_folder(&self, folder_id: i64) -> Result<Vec<i64>, JmailError> {
        // ① plan（保护校验在此）
        let plan = self
            .db_call(move |s| s.plan_folder_delete(folder_id))
            .await
            .map_err(friendly_delete_err)?;
        // ② 远端逐夹 DELETE（远端先行，失败即不落本地——既有语义）
        {
            let acc = plan.account_id;
            let (icfg, email, secret, is_oauth) = self.imap_params(acc).await?;
            if is_oauth {
                return Err(JmailError::Config("OAuth 账户文件夹远端操作暂未支持（本轮）".into()));
            }
            let names = plan.remote_names.clone();
            let rt = self.rt.clone();
            rt.spawn(async move {
                let mut c = ImapClient::new(icfg);
                c.connect().await?;
                c.login(&email, &secret).await?;
                // 父夹（首位）：2026-12-12 改为**幂等**。
                // 原实现「远端删失败即不落本地」，导致服务器上本就不存在的残留夹
                // （例如同步早先建过、后来在别处被删的 "INBOX/111"）永远删不掉——
                // 用户在本地右键删除时远端报 NO such folder，本地级联被跳过。
                // 现在：远端报「不存在」视为已达成，继续走本地清理；其它错误仍然中止。
                match c.delete_folder(&names[0]).await {
                    Ok(_) => {}
                    Err(e) => {
                        let msg = format!("{e}");
                        let lower = msg.to_lowercase();
                        let not_found = lower.contains("does not exist")
                            || lower.contains("nonexistent")
                            || lower.contains("unknown mailbox")
                            || lower.contains("no such");
                        if not_found {
                            eprintln!("Jmail: 远端夹不存在，按幂等继续本地清理: {} ({msg})", names[0]);
                        } else {
                            return Err(e);
                        }
                    }
                }
                // 子夹尽力而为
                for name in &names[1..] {
                    if let Err(e) = c.delete_folder(name).await {
                        eprintln!("Jmail: 子夹远端删除失败（继续本地级联）: {name} {e}");
                    }
                }
                let _ = c.logout().await;
                Ok::<_, jmail_protocol::ProtocolError>(())
            })
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")))?
            .map_err(JmailError::from)?;
        }
        // ③ 本地事务级联 + ④ blob 清理
        let (ids, refs) = self
            .db_call(move |s| {
                let ids = plan.folder_ids.clone();
                let refs = s.execute_folder_delete(&plan.folder_ids)?;
                Ok((ids, refs))
            })
            .await
            .map_err(friendly_delete_err)?;
        for r in &refs {
            self.blob.remove(r);
        }
        Ok(ids)
    }

    /// 开发阶段 相关改进：文件夹全部已读——本地批量 UPDATE（SEEN）+ 逐封
    /// sync_op 入队（与单封删除同模式；远端 UID STORE 批量直发留 开发阶段 回放
    /// 上线后切换，避免半同步状态——报告说明）。
    /// 返回受影响行数与远端同步标记。
    pub async fn mark_folder_read(&self, folder_id: i64) -> Result<MarkFolderReadRecord, JmailError> {
        let f = self
            .db_call(move |s| s.get_folder(folder_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {folder_id}")))?;
        let acc = f.account_id;
        let n = self.db_call(move |s| s.mark_folder_read(folder_id)).await?;
        // sync_op 入队：该文件夹全部消息逐封 Flags（回放侧幂等：已读再置不产生副作用）
        let msgs = self
            .db_call(move |s| s.list_messages(folder_id, 0, 10_000))
            .await?;
        for m in msgs {
            let acc2 = acc;
            let _ = self
                .db_call(move |s| {
                    s.push_sync_op(
                        acc2,
                        Some(folder_id),
                        Some(m.id),
                        SyncOpType::Flags,
                        &serde_json::json!({ "flags": 1 }).to_string(),
                    )
                })
                .await;
        }
        Ok(MarkFolderReadRecord { affected: n, remote_synced: false })
    }

    /// 文件夹全部未读（相关改进⑤：下级自定义夹右键「全部未读」）。
    /// 同 mark_folder_read 模式：本地批量清 SEEN + 逐封 sync_op 入队
    /// （payload 携带完整 folder_id/uid/uidvalidity/flags 新值——回放侧
    /// set 语义可正确还原；远端 UID STORE 由回放链消费）。
    pub async fn mark_folder_unread(
        &self,
        folder_id: i64,
    ) -> Result<MarkFolderReadRecord, JmailError> {
        let f = self
            .db_call(move |s| s.get_folder(folder_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {folder_id}")))?;
        let acc = f.account_id;
        let n = self.db_call(move |s| s.mark_folder_unread(folder_id)).await?;
        let msgs = self
            .db_call(move |s| s.list_messages(folder_id, 0, 10_000))
            .await?;
        for m in msgs {
            let acc2 = acc;
            let payload = serde_json::json!({
                "folder_id": m.folder_id,
                "uid": m.uid,
                "uidvalidity": m.uidvalidity,
                "flags": m.flags & !1, // 清 SEEN 位后的新值
            });
            let _ = self
                .db_call(move |s| {
                    s.push_sync_op(acc2, Some(folder_id), Some(m.id), SyncOpType::Flags, &payload.to_string())
                })
                .await;
        }
        Ok(MarkFolderReadRecord { affected: n, remote_synced: false })
    }

    /// 开发阶段 相关改进：邮件统计（账号总数/库内字节 + 各文件夹表格）。
    pub async fn folder_stats(
        &self,
        account_id: i64,
    ) -> Result<FolderStatsRecord, JmailError> {
        let (total, bytes, rows) = self.db_call(move |s| s.folder_stats(account_id)).await?;
        Ok(FolderStatsRecord {
            account_id,
            total_messages: total,
            total_bytes: bytes,
            folders: rows
                .into_iter()
                .map(|(id, name, n, b)| FolderStatRow { folder_id: id, name, messages: n, bytes: b })
                .collect(),
        })
    }

    /// 开发阶段 相关改进：导入 .eml 文件（本地入库 INBOX + APPEND sync_op 入队；
    /// 附件部件暂不导入——报告注明）。
    pub async fn import_emls(
        &self,
        account_id: i64,
        files: Vec<ImportEmlFile>,
    ) -> Result<ImportEmlsRecord, JmailError> {
        // 落 INBOX（special_use=inbox 的文件夹；无则首文件夹）
        let inbox_id = self
            .db_call(move |s| {
                let folders = s.list_folders(account_id)?;
                Ok(folders
                    .iter()
                    .find(|f| f.special_use == Some(SpecialUse::Inbox))
                    .or_else(|| folders.first())
                    .map(|f| f.id))
            })
            .await?
            .ok_or_else(|| JmailError::Config("账号无文件夹（先同步一次）".into()))?;
        let mut ok = 0u32;
        let mut failed: Vec<String> = Vec::new();
        for f in files {
            let acc = account_id;
            let fid = inbox_id;
            let r = self
                .db_call(move |s| s.insert_imported_eml(acc, fid, &f.raw))
                .await;
            match r {
                Ok(_id) => ok += 1,
                Err(_) => failed.push(f.name),
            }
        }
        Ok(ImportEmlsRecord { imported: ok, failed })
    }

    /// 开发阶段 相关改进：special_use 映射编辑（folder.special_use 列）。
    pub async fn set_folder_mapping(
        &self,
        folder_id: i64,
        special_use: Option<SpecialUse>,
        display_name: Option<String>,
    ) -> Result<(), JmailError> {
        self.db_call(move |s| s.set_folder_special_use(folder_id, special_use, display_name.as_deref()))
            .await?;
        Ok(())
    }

    /// 邮件列表（头部级投影，正文不随列表出）。
    pub async fn list_messages(
        &self,
        folder_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MessageRecord>, JmailError> {
        let msgs = self.db_call(move |s| s.list_messages(folder_id, offset, limit)).await?;
        Ok(msgs.into_iter().map(message_record_from).collect())
    }

    /// 邮件详情（正文 + 附件清单 + 净化后 HTML）。原始 HTML 不出 FFI：
    /// body_html_ref → blobs 读出 → ammonia 白名单净化 → `safe_html`（开发阶段 缺口 #8）。
    pub async fn get_message(&self, message_id: i64) -> Result<MessageRecord, JmailError> {
        let (m, atts) = self
            .db_call(move |s| {
                let m = s
                    .get_message(message_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
                let atts = s.list_attachments(message_id)?;
                Ok((m, atts))
            })
            .await?;
        let mut rec = message_record_from(m.clone());
        // 相关改进 开发阶段：body_text/snippet 兜底已收敛到 message_record_from
        // （覆盖 get_message/list_messages/list_thread_messages 三条投影路径）。
        rec.attachments = atts.into_iter().map(|a| attachment_record_from(a)).collect();
        // 开发阶段 相关改进（实证诊断后修复，失效层 = 存量数据）：开发阶段 之前入库的行
        // （如 NamePool 营销邮件）body_text 仍为含 `<style>`/`<script>` 块的旧提取值
        // （开发阶段 迁移 reparse 判源文 0 行重写 + 幂等锁死，修复只覆盖新提取路径），
        // 壳侧 text_to_safe_html 只转义不剥离 → CSS 源码随纯文本视图泄漏（用户复测
        // 二次复现）。此处投影层**幂等自愈**：检测到块特征触发一次 html_to_text
        // （前置 strip_denied_blocks 同函数复用）；正常纯文本零开销直通；不回写库
        // （零迁移风险）。清洗后按新 body_text 重算 total_size（口径 = 解码字节）。
        if jmail_mail::has_denied_blocks(&rec.body_text) {
            rec.body_text = jmail_mail::project_plain_text(&rec.body_text);
        }
        // 相关改进：详情级总大小 = 正文字节（投影层已给）+ 附件解码字节和
        // （与实际文件/解码体积一致性校准测试见 tests/r026w9_total_size_test.rs）。
        rec.total_size = rec.body_text.len() as i64 + rec.attachments.iter().map(|a| a.size).sum::<i64>();
        fill_safe_html(&self.blob, &mut rec, m.body_html_ref.as_deref());
        // 开发阶段 v1.1：端到端加密检测 + 自动解密（RFC 3156 / inline PGP MESSAGE；
        // 私钥在钥匙环且无口令 → 打开即解密可见 + 签名徽章；口令保护 → pgp_locked=true
        // 由前端弹解锁框走 decrypt_message）。
        if let Some(raw_ref) = &m.raw_ref {
            if let Ok(raw) = self.blob.read(raw_ref) {
                let raw_str = String::from_utf8_lossy(&raw).into_owned();
                if jmail_crypto::pgp::looks_like_pgp_message(&raw_str) {
                    rec.is_encrypted = true;
                    match self.decrypt_message_inner(message_id, String::new()).await {
                        Ok(d) => {
                            rec.pgp_body_text = Some(d.body_text);
                            rec.pgp_signature_state = Some(d.signature_state);
                            rec.pgp_signer_fingerprint = d.signer_fingerprint;
                        }
                        Err(_) => {
                            // 解密失败（未导入私钥/口令保护/密文损坏）→ 锁定态
                            rec.pgp_locked = true;
                        }
                    }
                }
            }
        }
        Ok(rec)
    }

    /// 全文搜索（会话聚合；CJK bigram 召回，snippet 来自 snippet_text 列）。
    /// core-cap：支持字段语法 `from:` / `to:` / `subject:` / `has:attachment` /
    /// `is:unread`；不支持的键返回明确错误（不再静默当普通词）。
    pub async fn search_threads(
        &self,
        query: String,
        account_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummaryRecord>, JmailError> {
        let compiled = jmail_store::compile_search_query(&query)
            .map_err(|e| JmailError::Config(e.to_string()))?;
        if compiled.match_expr.is_none() && !compiled.needs_row_filter() {
            return Ok(Vec::new());
        }
        let rows = self
            .db_call(move |s| s.search_threads_q(&compiled, account_id, offset, limit))
            .await?;
        Ok(rows.into_iter().map(thread_record_from).collect())
    }

    /// 开发阶段 相关改进：会话总数（分页条「共 Z 条」数据面；开发阶段 folder 过滤同步）。
    pub async fn list_threads_count(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
    ) -> Result<i64, JmailError> {
        self.db_call(move |s| s.count_threads(account_id, folder_id))
            .await
    }

    /// 开发阶段 相关改进：搜索命中会话数（search_threads 同口径；上限 5000）。
    pub async fn search_threads_count(
        &self,
        query: String,
        account_id: Option<i64>,
    ) -> Result<i64, JmailError> {
        let compiled = jmail_store::compile_search_query(&query)
            .map_err(|e| JmailError::Config(e.to_string()))?;
        if compiled.match_expr.is_none() && !compiled.needs_row_filter() {
            return Ok(0);
        }
        self.db_call(move |s| s.count_search_threads_q(&compiled, account_id))
            .await
    }

    // ── 逐封平铺（相关改进「会话聚合开关」off 态；与上方 *_threads 语义平行）──
    // 每封邮件独立一行：行身份 = message.id（thread_id 槽位 + last_message_id 双写），
    // 三端 UI 既有 openThread（getMessage(last_message_id)）路径零改动打开单封。

    /// 逐封平铺列表（folder 过滤语义与 list_threads 一致）。
    pub async fn list_threads_flat(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummaryRecord>, JmailError> {
        let rows = self
            .db_call(move |s| s.list_threads_flat(account_id, folder_id, offset, limit))
            .await?;
        Ok(rows.into_iter().map(thread_record_from).collect())
    }

    /// 逐封平铺总数（list_threads_flat 同口径）。
    pub async fn list_threads_count_flat(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
    ) -> Result<i64, JmailError> {
        self.db_call(move |s| s.count_threads_flat(account_id, folder_id))
            .await
    }

    /// 逐封平铺全文搜索（无会话去重：命中邮件各占一行）。
    pub async fn search_threads_flat(
        &self,
        query: String,
        account_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummaryRecord>, JmailError> {
        let compiled = jmail_store::compile_search_query(&query)
            .map_err(|e| JmailError::Config(e.to_string()))?;
        if compiled.match_expr.is_none() && !compiled.needs_row_filter() {
            return Ok(Vec::new());
        }
        let rows = self
            .db_call(move |s| s.search_threads_flat_q(&compiled, account_id, offset, limit))
            .await?;
        Ok(rows.into_iter().map(thread_record_from).collect())
    }

    /// 逐封平铺搜索命中数（无去重）。
    pub async fn search_threads_count_flat(
        &self,
        query: String,
        account_id: Option<i64>,
    ) -> Result<i64, JmailError> {
        let compiled = jmail_store::compile_search_query(&query)
            .map_err(|e| JmailError::Config(e.to_string()))?;
        if compiled.match_expr.is_none() && !compiled.needs_row_filter() {
            return Ok(0);
        }
        self.db_call(move |s| s.count_search_threads_flat_q(&compiled, account_id))
            .await
    }

    /// 保存草稿（正文 seal 进 blobs，分级加密；草稿态不入 outbox 发送路径）。
    ///
    /// 注意：本方法是**纯 INSERT**（每次调用新增一行）。编辑已有草稿请走
    /// [`Self::update_draft`]——双端撰写页的防抖保存必须用后者，否则发件箱里
    /// 会堆满同一封信的历史快照。
    pub async fn save_draft(&self, compose: ComposeInput) -> Result<i64, JmailError> {
        let body_ref =
            self.blob.write(compose.account_id, compose.body_text.as_bytes()).map_err(JmailError::from)?;
        // 相关改进：HTML 正文独立 write 一个 blob（内容寻址共享；None/空白 = 纯文本草稿）
        let html_ref = write_html_blob_ref(&self.blob, compose.account_id, &compose.body_html)?;
        let recipients =
            serde_json::to_string(&compose.to).map_err(|e| JmailError::Store(e.to_string()))?;
        let cc_json = serde_json::to_string(&compose.cc).map_err(|e| JmailError::Store(e.to_string()))?;
        let bcc_json = serde_json::to_string(&compose.bcc).map_err(|e| JmailError::Store(e.to_string()))?;
        self.db_call(move |s| {
            // 单条 INSERT 一次写全（含 cc/bcc/scheduled_at/encrypt——旧实现只存
            // subject/body/to，草稿重开后抄送与定时信息丢失）
            let id = s.save_draft_full(
                compose.account_id,
                compose.identity_id,
                compose.subject.as_deref(),
                Some(&body_ref),
                Some(&recipients),
                Some(&cc_json),
                Some(&bcc_json),
                compose.scheduled_at,
                compose.encrypt,
            )?;
            // 相关改进：body_html_ref 是迁移 v10 追加列（不进 v1 的 Draft 模型/INSERT），
            // 故同事务内补写一次；
            s.set_draft_body_html_ref(id, html_ref.as_deref())?;
            Ok(id)
        })
        .await
    }


    
    /// 草稿就地更新（P1-14 草稿去重）：**同 id 覆盖** subject / 正文 / to / cc / bcc /
    /// scheduled_at / encrypt，保留 `account_id` / `identity_id` / `created_at`
    /// （归属不随编辑漂移）。草稿不存在 → `NotFound`（不做"悄悄新建"兜底）。
    ///
    /// 为什么要它：双端撰写页的防抖保存调的是 `save_draft`（纯 INSERT），停手前
    /// 每 2 秒一次 → 一封草稿存出 N 行。正确姿势 = 首次 `save_draft` 拿 id，之后
    /// 全部 `update_draft(id, compose)`。
    pub async fn update_draft(
        &self,
        draft_id: i64,
        compose: ComposeInput,
    ) -> Result<i64, JmailError> {
        let exists = self.db_call(move |s| s.draft_exists(draft_id)).await?;
        if !exists {
            return Err(JmailError::NotFound(format!("草稿 {draft_id} 不存在")));
        }
        let body_ref =
            self.blob.write(compose.account_id, compose.body_text.as_bytes()).map_err(JmailError::from)?;
        // 相关改进：HTML 正文（None/空白 = 本次切回纯文本 → body_html_ref 清空）
        let html_ref = write_html_blob_ref(&self.blob, compose.account_id, &compose.body_html)?;
        let recipients =
            serde_json::to_string(&compose.to).map_err(|e| JmailError::Store(e.to_string()))?;
        let cc_json = serde_json::to_string(&compose.cc).map_err(|e| JmailError::Store(e.to_string()))?;
        let bcc_json = serde_json::to_string(&compose.bcc).map_err(|e| JmailError::Store(e.to_string()))?;
        let affected = self
            .db_call(move |s| {
                let n = s.update_draft_full(
                    draft_id,
                    compose.subject.as_deref(),
                    Some(&body_ref),
                    Some(&recipients),
                    Some(&cc_json),
                    Some(&bcc_json),
                    compose.scheduled_at,
                    compose.encrypt,
                )?;
                if n > 0 {
                    s.set_draft_body_html_ref(draft_id, html_ref.as_deref())?;
                }
                Ok(n)
            })
            .await?;
        if affected == 0 {
            return Err(JmailError::NotFound(format!("草稿 {draft_id} 不存在")));
        }
        Ok(draft_id)
    }

    /// 草稿清单（相关改进 core 侧；`updated_at` 倒序 = store 口径）。
    ///
    /// 组装语义：draft 表只存 `body_ref`（正文在 blobs，分级加密）与 `recipients_json`
    /// /`cc_json`/`bcc_json`，故正文在此从 blob 读回、收件人三态反序列化
    /// （`save_draft`/`update_draft` 的写入侧同源）。正文 blob 缺失/损坏 → 空串，
    /// **不因此丢整行**（列表仍需主题/收件人/时间）；cc/bcc 未写过（v8 前老草稿）
    /// 或 JSON 损坏 → 空数组。
    pub async fn list_drafts(&self, account_id: i64) -> Result<Vec<DraftRecord>, JmailError> {
        let (drafts, extras, html_refs) = self
            .db_call(move |s| {
                let rows = s.list_drafts(account_id)?;
                let extras = s.list_draft_cc_bcc(account_id)?;
                // 相关改进：HTML 正文引用（迁移 v10 追加列，独立查询同 cc/bcc 口径）
                let html_refs = s.list_draft_html_refs(account_id)?;
                Ok((rows, extras, html_refs))
            })
            .await?;
        let mut cc_bcc = std::collections::HashMap::with_capacity(extras.len());
        for (id, cc, bcc) in extras {
            cc_bcc.insert(id, (cc, bcc));
        }
        let mut html_ref_by_id = std::collections::HashMap::with_capacity(html_refs.len());
        for (id, r) in html_refs {
            html_ref_by_id.insert(id, r);
        }
        Ok(drafts
            .into_iter()
            .map(|d| {
                let body_text = d
                    .body_ref
                    .as_deref()
                    .and_then(|r| self.blob.read(r).ok())
                    .map(|raw| String::from_utf8_lossy(&raw).into_owned())
                    .unwrap_or_default();
                // 相关改进：HTML 正文（blob 缺失/损坏 → None = 该草稿按纯文本打开）
                let body_html = html_ref_by_id
                    .get(&d.id)
                    .and_then(|r| r.as_deref())
                    .and_then(|r| self.blob.read(r).ok())
                    .map(|raw| String::from_utf8_lossy(&raw).into_owned());
                let (cc, bcc) = cc_bcc
                    .get(&d.id)
                    .cloned()
                    .unwrap_or((None, None));
                DraftRecord {
                    id: d.id,
                    account_id: d.account_id,
                    identity_id: d.identity_id,
                    subject: d.subject,
                    body_text,
                    body_html,
                    to: parse_recipients_json(d.recipients_json.as_deref()),
                    cc: parse_recipients_json(cc.as_deref()),
                    bcc: parse_recipients_json(bcc.as_deref()),
                    updated_at: d.updated_at,
                    created_at: d.created_at,
                }
            })
            .collect())
    }

    /// 删除草稿（相关改进 core 侧）。
    ///
    /// 幂等：草稿已不存在时返回 Ok（双端列表删除与同步清理存在天然竞态，重复删除
    /// 不该给用户报错）。正文 blob 按内容寻址共享（同正文可能被多份草稿/已发邮件
    /// 引用），删除草稿**不动 blob**——悬空引用由既有 blobs 清理路径统一回收。
    pub async fn delete_draft(&self, draft_id: i64) -> Result<(), JmailError> {
        self.db_call(move |s| Ok(s.delete_draft(draft_id)?))
            .await?;
        Ok(())
    }

    /// 发送邮件（07 §5 outbox 状态机：queued → sending → sent / retrying→failed）。
    /// 相关改进 P1①：`compose.scheduled_at = Some(epoch ms)` 时**只入队不投递**
    /// （定时发送：process_outbox 到点才发；send_receipt.state="queued"）。
    pub async fn send_mail(&self, compose: ComposeInput) -> Result<SendReceipt, JmailError> {
        self.do_send_mail(compose, Vec::new()).await
    }

    /// 带附件发送（相关改进）：attachments 非空 → multipart/mixed 编码
    /// （jmail_mail::build_mime_with_attachments）；定时发送同样支持
    /// （附件字节随 MIME 落 outbox.mime_ref，到点投递含附件）。
    /// FFI 面新增方法，既有 send_mail 签名零改动（绑定 checksum 不受影响）。
    pub async fn send_mail_with_attachments(
        &self,
        compose: ComposeInput,
        attachments: Vec<MailAttachment>,
    ) -> Result<SendReceipt, JmailError> {
        self.do_send_mail(compose, attachments).await
    }

    /// 发送核心（相关改进 拆分）：send_mail / send_mail_with_attachments 共用。
    async fn do_send_mail(
        &self,
        compose: ComposeInput,
        attachments: Vec<MailAttachment>,
    ) -> Result<SendReceipt, JmailError> {
        use base64::Engine as _;
        let (smtp_cfg, from_email, secret) = self.smtp_params(compose.account_id).await?;
        // core-cap：身份优先级 = `ComposeInput.identity_id` 显式选择 → 账号默认身份。
        // 显式身份必须属于该账号（跨账号串用直接拒绝，防误以他人身份发信）。
        let identity = {
            let wanted = compose.identity_id;
            let account_id = compose.account_id;
            self.db_call(move |s| match wanted {
                Some(id) => match s.get_identity(id)? {
                    Some(i) if i.account_id == account_id => Ok(Some(i)),
                    Some(_) => Err(StoreError::Config(format!(
                        "身份 {id} 不属于账号 {account_id}（跨账号身份不可用于发信）"
                    ))),
                    None => Err(StoreError::NotFound(format!("身份 {id}"))),
                },
                None => s.default_identity(account_id),
            })
            .await?
        };
        let from_header = match &identity {
            Some(id) => match &id.display_name {
                Some(n) if !n.trim().is_empty() => format!("{} <{}>", n, id.email),
                _ => format!("<{}>", id.email),
            },
            None => format!("<{from_email}>"),
        };
        // core-cap：身份签名自动拼接正文尾部（text 优先；仅 html 则转纯文本）。
        // 分隔符按 RFC 3676 惯例 `-- `（空格结尾），保证客户端可折叠签名。
        // 相关改进：HTML 正文（compose.body_html）同时拼 HTML 形态签名（有 signature_html
        // 则原样用，否则把签名文本转义 + `<br>` 换行），保证 multipart/alternative 的
        // 两个部件正文一致——否则 HTML 客户端看到的信没有签名。
        let (body_with_signature, html_with_signature) = {
            let sig_text = identity.as_ref().and_then(|i| {
                i.signature_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| {
                        i.signature_html
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|h| jmail_mail::html_to_text(h))
                            .map(|t| t.trim().to_string())
                            .filter(|t| !t.is_empty())
                    })
            });
            let sig_html = identity.as_ref().and_then(|i| {
                i.signature_html
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| sig_text.as_deref().map(jmail_mail::escape_html_text))
            });
            let text = match &sig_text {
                Some(sig) => format!("{}\n\n-- \n{sig}", compose.body_text),
                None => compose.body_text.clone(),
            };
            let html = compose
                .body_html
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(|h| match (&sig_html, &sig_text) {
                    (Some(sh), Some(_)) => {
                        format!("{h}<div class=\"jmail-signature\">-- <br>{sh}</div>")
                    }
                    _ => h.to_string(),
                });
            (text, html)
        };
        // core-cap：identity.reply_to 生效（Reply-To 头；空 = 不加头）。
        let reply_to = identity
            .as_ref()
            .and_then(|i| i.reply_to.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let mut rcpts = compose.to.clone();
        rcpts.extend(compose.cc.clone());
        rcpts.extend(compose.bcc.clone());
        // 相关改进：附件 b64 解码（解码失败 = 门面层明确报错，不静默丢附件）
        let mut atts: Vec<jmail_mail::OutAttachment> = Vec::new();
        for a in &attachments {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(a.data_b64.trim())
                .map_err(|e| {
                    JmailError::Config(format!("附件 {} base64 解码失败: {e}", a.filename))
                })?;
            atts.push(jmail_mail::OutAttachment {
                filename: a.filename.clone(),
                mime_type: a.mime_type.clone(),
                bytes,
            });
        }
        let built = jmail_mail::build_outgoing_html(
            &from_header,
            reply_to.as_deref(),
            &compose.to,
            &compose.cc,
            compose.subject.as_deref().unwrap_or(""),
            &body_with_signature,
            html_with_signature.as_deref(),
            &atts,
        );
        // 开发阶段 v1.1：端到端加密分流（compose.encrypt；RFC 3156 multipart/encrypted）
        let mut send_detail = String::new();
        let final_mime: Vec<u8> = if compose.encrypt {
            let mut armors: Vec<String> = Vec::new();
            let mut missing: Vec<String> = Vec::new();
            for r in rcpts.iter().map(|r| r.trim().to_ascii_lowercase()) {
                match self
                    .db_call({ let a = compose.account_id; let e = r.clone(); move |s| s.lookup_recipient_pubkey(a, &e) })
                    .await?
                {
                    Some(k) => armors.push(k),
                    None => missing.push(r),
                }
            }
            if !missing.is_empty() {
                let policy = self
                    .db_call(move |s| s.meta_get(PGP_MISSING_KEY_POLICY_META))
                    .await?
                    .unwrap_or_else(|| "allow_plaintext".into());
                if policy == "reject" {
                    return Err(JmailError::Config(format!(
                        "PGP 缺钥拒绝（策略 reject）：以下收件人无公钥 → {}",
                        missing.join(", ")
                    )));
                }
                // allow_plaintext：整封明文发送（07 §12 兜底语义；缺钥名单写回执 detail）
                send_detail = format!("（明文发送：{} 无公钥）", missing.join(", "));
                built.bytes
            } else {
                // 全部收件人有公钥 → RFC 3156 加密；自动随签（本账号私钥已在钥匙环且无口令）
                let inner = String::from_utf8(built.bytes.clone())
                    .map_err(|_| JmailError::Config("内层 MIME 非 UTF-8，无法加密".into()))?;
                let account_email = self
                    .db_call({ let a = compose.account_id; move |s| Ok(s.get_account(a)?.map(|x| x.email)) })
                    .await?
                    .ok_or_else(|| JmailError::NotFound(format!("账户 {}", compose.account_id)))?;
                let my_secret = self
                    .db_call({ let e = account_email.clone(); move |s| s.get_pgp_secret(&e) })
                    .await?;
                let auto_sign = my_secret
                    .as_deref()
                    .map(|s| !jmail_crypto::pgp::secret_key_is_encrypted(s).unwrap_or(true))
                    .unwrap_or(false);
                let armor = jmail_crypto::pgp::encrypt_text_multi(
                    &armors,
                    &inner,
                    if auto_sign { my_secret.as_deref() } else { None },
                    "",
                )?;
                send_detail = format!(
                    "（端到端加密 {} 收件人{}）",
                    armors.len(),
                    if auto_sign { "，已随附签名" } else { "" }
                );
                jmail_crypto::pgp::wrap_rfc3156_multipart(&inner, &armor)
            }
        } else {
            built.bytes.clone()
        };
        let mime_ref = self.blob.write(compose.account_id, &final_mime).map_err(JmailError::from)?;
        let recipients_json =
            serde_json::to_string(&rcpts).map_err(|e| JmailError::Store(e.to_string()))?;
        let scheduled = compose.scheduled_at;
        let outbox_id = self
            .db_call(move |s| {
                s.enqueue_outbox(
                    compose.account_id,
                    compose.identity_id,
                    &mime_ref,
                    &recipients_json,
                    OutboxState::Queued,
                    scheduled,
                )
            })
            .await?;
        // 定时发送：到点前不投递（due_outbox 的 scheduled_at <= now 闸门 + cancel_outbox_item 可撤）
        if let Some(t) = scheduled {
            return Ok(SendReceipt {
                outbox_id,
                state: "queued".into(),
                message_row_id: -1,
                detail: format!("已定时（epoch ms {t}），process_outbox 到点投递{send_detail}"),
            });
        }
        let task = SendTask {
            outbox_id,
            account_id: compose.account_id,
            smtp_cfg,
            from_email,
            secret,
            rcpts,
            mime: final_mime,
            message_id: built.message_id,
            subject: compose.subject.clone(),
            pgp_note: send_detail,
        };
        self.attempt_send(task).await
    }

    /// 定时发送（相关改进 P1① 显式用例；语义等价 send_mail + scheduled_at）。
    /// `scheduled_at` 为 UTC epoch ms；过去的时刻 = 立即排队（下轮 process_outbox 即投递）。
    pub async fn schedule_send(
        &self,
        compose: ComposeInput,
        scheduled_at: i64,
    ) -> Result<SendReceipt, JmailError> {
        let mut c = compose;
        c.scheduled_at = Some(scheduled_at);
        self.send_mail(c).await
    }

    /// 发件队列处理（07 §5：attempts ≤5，退避 1m/5m/15m/1h/6h）。返回本次处理条数。
    pub async fn process_outbox(&self, account_id: i64, max_items: i64) -> Result<i64, JmailError> {
        let due = self
            .db_call(move |s| s.due_outbox(jmail_model::now_epoch_ms(), max_items))
            .await?
            .into_iter()
            .filter(|o| o.account_id == account_id)
            .collect::<Vec<_>>();
        let mut processed = 0i64;
        for item in due {
            let (smtp_cfg, from_email, secret) = self.smtp_params(account_id).await?;
            let mime = self.blob.read(&item.mime_ref).map_err(JmailError::from)?;
            let rcpts: Vec<String> = serde_json::from_str(&item.recipients_json)
                .map_err(|e| JmailError::Store(e.to_string()))?;
            let message_id = String::from_utf8_lossy(&mime)
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("message-id:"))
                .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
                .unwrap_or_default();
            let task = SendTask {
                outbox_id: item.id,
                account_id,
                smtp_cfg,
                from_email,
                secret,
                rcpts,
                mime,
                message_id,
                subject: None,
                pgp_note: String::new(),
            };
            self.attempt_send(task).await?;
            processed += 1;
        }
        Ok(processed)
    }

    /// Sent 副本：IMAP APPEND（07 §5"失败后台重试，不阻塞发送"）。返回 APPENDUID uid。
    pub async fn append_sent_copy(&self, account_id: i64, outbox_id: i64) -> Result<i64, JmailError> {
        let item = self
            .db_call(move |s| s.get_outbox(outbox_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("outbox {outbox_id}")))?;
        let mime = self.blob.read(&item.mime_ref).map_err(JmailError::from)?;
        let sent_folder = self
            .db_call(move |s| {
                Ok(s.list_folders(account_id)?
                    .into_iter()
                    .find(|f| f.special_use == Some(SpecialUse::Sent))
                    .map(|f| f.remote_name))
            })
            .await?
            .ok_or_else(|| JmailError::NotFound("无 Sent 文件夹（先完成一次同步）".into()))?;
        let (imap_cfg, user, secret, is_oauth) = self.imap_params(account_id).await?;
        let uid = self
            .rt
            .spawn(async move {
                let mut client = ImapClient::new(imap_cfg);
                client.connect().await?;
                if is_oauth {
                    client.login_xoauth2(&user, &secret).await?;
                } else {
                    client.login(&user, &secret).await?;
                }
                let uid = client.append(&sent_folder, &mime, "\\Seen").await?;
                client.logout().await?;
                Ok::<_, JmailError>(uid as i64)
            })
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")))??;
        Ok(uid)
    }

    /// 凭据库模式（诊断用；开发阶段 亦为设置页「当前模式」数据面）。
    pub async fn keystore_kind(&self) -> String {
        self.kind()
    }

    /// 开发阶段 开发阶段#2：当前凭据库模式（"windows-dpapi" | "portable-master-password" | "ephemeral"）。
    pub async fn master_password_mode(&self) -> String {
        self.kind()
    }

    // ── 开发阶段（相关改进）：代理门面（网络 Tab 三按钮数据面）──────────────
    // FFI 签名全部基元类型（零 Record 结构）；**但位于 #[uniffi::export] 块内的
    // 方法一律进 FFI 面（含基元签名）——新增/改动仍需 bindings 再生成同步**
    // （jmail_api.kt / jmail_api.swift）。相关改进④ 附带勘误：原注释「不触发绑定
    // 再生成」与 uniffi 属性宏事实相反（基元类型不豁免绑定同步）。JSON 串面
    // 供三端 UI 解析（07 三端同构口径）。

    /// 设置代理配置（立即生效：下次 IMAP/SMTP 连接即用新代理）+ proxy.json 持久化。
    /// `mode`: "none" | "system" | "custom"；custom 时 kind: "socks5" | "http"，
    /// host/port 生效，username/password 可空。返回解析摘要 JSON（含 display 与
    /// 保存路径；密码不出现在任何返回值）。
    pub async fn proxy_config_set(
        &self,
        mode: String,
        kind: String,
        host: String,
        port: u16,
        username: Option<String>,
        password: Option<String>,
    ) -> Result<String, JmailError> {
        let cfg = match ProxyMode::from_str_lossy(&mode) {
            ProxyMode::Custom => {
                let mut c = jmail_platform::CustomProxy {
                    kind: ProxyKind::from_str_lossy(&kind),
                    host,
                    port,
                    username,
                    password,
                };
                // 空白凭据视同匿名（与 platform resolve 裁剪口径一致）
                c.username = c.username.take().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                c.password = c.password.take().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                ProxyConfig { mode: ProxyMode::Custom, custom: Some(c) }
            }
            m => ProxyConfig { mode: m, custom: None },
        };
        // 先解析校验（非法配置不落盘不生效）
        let resolved = cfg
            .resolve(Self::proxy_provider().as_ref())
            .map_err(JmailError::Config)?;
        save_proxy_config(&self.data_dir, &cfg).map_err(JmailError::Config)?;
        *self
            .proxy
            .write()
            .map_err(|_| JmailError::Config("proxy lock poisoned".into()))? = cfg;
        let summary = serde_json::json!({
            "mode": mode,
            "resolved": resolved.as_ref().map(|t| t.display()),
            "persisted": true,
        });
        Ok(summary.to_string())
    }

    /// 当前代理配置（proxy.json 同形 JSON；无配置 → {"mode":"none","custom":null}）。
    pub async fn proxy_config_get(&self) -> String {
        let cfg = self.proxy_snapshot();
        serde_json::to_string(&cfg).unwrap_or_else(|_| r#"{"mode":"none","custom":null}"#.into())
    }

    /// 代理状态预览（测试连接按钮上方的三色提示数据面）：
    /// `{mode, resolved, systemRaw}`——resolved = 解析后的隧道目标摘要
    /// （None=直连），systemRaw = WinINET 原始 ProxyServer 值（System 模式
    /// 诊断用；None 直连时为 null）。密码不出现。
    pub async fn proxy_status(&self) -> String {
        let cfg = self.proxy_snapshot();
        let resolved = cfg.resolve(Self::proxy_provider().as_ref()).ok().flatten();
        let system_raw = Self::proxy_provider().system_proxy("https");
        let status = serde_json::json!({
            "mode": cfg.mode.as_str(),
            "resolved": resolved.as_ref().map(|t| t.display()),
            "systemRaw": system_raw,
        });
        status.to_string()
    }

    /// 代理连通性实测（网络 Tab「测试连接」按钮）：经当前代理解析结果对
    /// **探测目标**做 TCP 隧道 + TLS 握手（rustls 同链）。
    /// 探测目标优先取第一个启用账户的 IMAP host/port/security（真实场景），
    /// 无账户 → imap.qq.com:993（QQ 为主实测库）。返回明细 JSON：
    /// `{proxy, target, host, port, tls, detail, ok}`。
    pub async fn proxy_config_test(&self) -> Result<String, JmailError> {
        use jmail_crypto::tls::connector as tls_connector;
        use rustls_pki_types::ServerName;

        let proxy_target = self.proxy_target().map_err(JmailError::Config)?;
        let proxy_desc = proxy_target
            .as_ref()
            .map(|t| t.display())
            .unwrap_or_else(|| "直连".into());

        // 探测目标：第一个启用账户的 IMAP 配置（缺省 imap.qq.com:993）
        let (probe_host, probe_port, probe_sec) = match self
            .db_call(|s| {
                Ok(s.list_enabled_accounts()?
                    .into_iter()
                    .filter_map(|a| {
                        a.imap_host
                            .zip(a.imap_port)
                            .zip(a.imap_security)
                            .map(|((h, p), sec)| (h, p as u16, sec))
                    })
                    .next())
            })
            .await?
        {
            Some(t) => t,
            None => (
                "imap.qq.com".to_string(),
                993,
                jmail_model::Security::Tls,
            ),
        };
        let is_tls = probe_sec != jmail_model::Security::None;

        let rt = self.rt.clone();
        let target = proxy_target.clone();
        let host = probe_host.clone();
        let fut = rt.spawn(async move {
            // 零歧义返回面：spawn Output = (bool, String)，错误就地转文本
            let tcp = match jmail_protocol::proxy_tunnel::dial_with_proxy(
                target.as_ref(),
                &host,
                probe_port,
                Duration::from_secs(20),
            )
            .await
            {
                Ok(t) => t,
                Err(e) => return (false, e.to_string()),
            };
            if !is_tls {
                return (true, "明文（探测目标未启用 TLS）".to_string());
            }
            let sni = match ServerName::try_from(host.clone()) {
                Ok(s) => s,
                Err(_) => return (false, "SNI 主机名非法".to_string()),
            };
            let mut t = match tls_connector().connect(sni, tcp).await {
                Ok(t) => t,
                Err(e) => return (false, format!("TLS 握手失败: {e}")),
            };
            // IMAP 问候语（* OK / * PREAUTH）确认到达应用层
            use tokio::io::AsyncReadExt;
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            for _ in 0..256 {
                match t.read(&mut b).await {
                    Ok(0) => break,
                    Ok(_) => {
                        line.push(b[0]);
                        if b[0] == b'\n' {
                            break;
                        }
                    }
                    Err(e) => return (false, format!("代理链路读取失败: {e}")),
                }
            }
            drop(t);
            let g = String::from_utf8_lossy(&line).trim().to_string();
            if g.starts_with("* OK") || g.starts_with("* PREAUTH") {
                (
                    true,
                    format!(
                        "TLS 握手成功 + IMAP 问候「{}」",
                        if g.len() > 60 { format!("{}…", &g[..60]) } else { g }
                    ),
                )
            } else if g.is_empty() {
                // TLS 通但问候截断（保守放行，握手本身已证链路）
                (true, "TLS 握手成功（问候未完整到达）".to_string())
            } else {
                (false, format!("TLS 后异常响应「{g}」"))
            }
        });
        let (tls_ok, tls_detail) = match tokio::time::timeout(Duration::from_secs(25), fut).await {
            Ok(Ok((ok, d))) => (ok, d),
            Ok(Err(e)) => (false, format!("join: {e}")),
            Err(_) => (false, "探测超时（25s）".into()),
        };

        let ok = tls_ok;
        let detail = if ok {
            format!("经{proxy_desc}连接 {probe_host}:{probe_port} 成功 — {tls_detail}")
        } else {
            format!("经{proxy_desc}连接 {probe_host}:{probe_port} 失败 — {tls_detail}")
        };
        let res = serde_json::json!({
            "ok": ok,
            "proxy": proxy_desc,
            "target": format!("{probe_host}:{probe_port}"),
            "tls": is_tls,
            "detail": detail,
        });
        Ok(res.to_string())
    }

    /// 开发阶段 开发阶段#2：设置便携主密码（DPAPI 安装模式 → portable 三选一切换）。
    /// db_key 不变（jmail.db 永不重 key）；secrets.enc 就地重包装为 Argon2id
    /// 口令档；全部凭据（含软删账户）搬入 portable。**下次启动需输入主密码**
    /// （壳侧 credMode=portable + 解锁窗）。旧 DPAPI per-cred 文件残留磁盘
    /// （无 db_key/口令不可解；清理留后续任务）。
    pub async fn set_master_password(&self, new_password: String) -> Result<(), JmailError> {
        // 模式护栏先行（口径错误优先于口令策略，测试断言对齐）
        if self.kind() != "windows-dpapi" {
            return Err(JmailError::Config(
                "当前凭据库不是安装模式（DPAPI），无需设置主密码".into(),
            ));
        }
        let pw = new_password.trim().to_string();
        if pw.chars().count() < 6 {
            return Err(JmailError::Config("主密码至少 6 个字符".into()));
        }
        let pairs = self.collect_credentials().await?;
        let key32 = self.db_key32()?;
        let portable = PortableStore::create(&self.data_dir, &pw, &key32, MasterPasswordParams::standard())
            .map_err(JmailError::from)?;
        for (cred_ref, secret) in &pairs {
            portable
                .put(cred_ref, SecretVec::new(secret.clone()))
                .await
                .map_err(JmailError::from)?;
        }
        *self.keystore.write().map_err(|_| JmailError::Crypto("keystore 锁损坏".into()))? =
            Arc::new(portable);
        if let Ok(mut g) = self.keystore_kind.write() {
            *g = "portable-master-password".into();
        }
        Ok(())
    }

    /// 开发阶段 开发阶段#2：修改便携主密码（旧密码验证 → 同 db_key 重包装）。
    /// 旧密码错误 → Crypto("主密码错误")，零写盘。
    pub async fn change_master_password(
        &self,
        old_password: String,
        new_password: String,
    ) -> Result<(), JmailError> {
        // 模式护栏先行（同 set_master_password 口径）
        if self.kind() != "portable-master-password" {
            return Err(JmailError::Config("当前凭据库不是便携主密码模式".into()));
        }
        let new_pw = new_password.trim().to_string();
        if new_pw.chars().count() < 6 {
            return Err(JmailError::Config("新主密码至少 6 个字符".into()));
        }
        // 独立 unlock 探针验证旧密码（错误密码在 unwrap db_key 处失败）
        PortableStore::unlock(&self.data_dir, old_password.trim())
            .map_err(|_| JmailError::Crypto("主密码错误".into()))?;
        let pairs = self.collect_credentials().await?;
        let key32 = self.db_key32()?;
        let portable = PortableStore::create(&self.data_dir, &new_pw, &key32, MasterPasswordParams::standard())
            .map_err(JmailError::from)?;
        for (cred_ref, secret) in &pairs {
            portable
                .put(cred_ref, SecretVec::new(secret.clone()))
                .await
                .map_err(JmailError::from)?;
        }
        *self.keystore.write().map_err(|_| JmailError::Crypto("keystore 锁损坏".into()))? =
            Arc::new(portable);
        Ok(())
    }

    /// 开发阶段 开发阶段#2：切回安装模式（portable → DPAPI；仅 Windows）。旧密码验证
    /// 通过后 secrets.enc 重包装为 DPAPI 档，凭据全量搬回 DpapiStore。
    pub async fn remove_master_password(&self, password: String) -> Result<(), JmailError> {
        if self.kind() != "portable-master-password" {
            return Err(JmailError::Config("当前凭据库不是便携主密码模式".into()));
        }
        #[cfg(windows)]
        {
            PortableStore::unlock(&self.data_dir, password.trim())
                .map_err(|_| JmailError::Crypto("主密码错误".into()))?;
            let pairs = self.collect_credentials().await?;
            let key32 = self.db_key32()?;
            let provider: std::sync::Arc<dyn jmail_platform::dpapi::DpapiProvider> =
                std::sync::Arc::new(WindowsDpapiProvider::new());
            let protected = provider
                .protect(&key32, "Jmail db_key")
                .map_err(|e| JmailError::Crypto(format!("dpapi: {e}")))?;
            let f = SecretsFile::create_dpapi(&key32, protected, MasterPasswordParams::standard());
            let secrets_path = self.data_dir.join("secrets.enc");
            f.save_atomic(&secrets_path).map_err(JmailError::from)?;
            let dpapi = DpapiStore::with_provider(&self.data_dir, provider);
            for (cred_ref, secret) in &pairs {
                dpapi
                    .put(cred_ref, SecretVec::new(secret.clone()))
                    .await
                    .map_err(JmailError::from)?;
            }
            *self.keystore.write().map_err(|_| JmailError::Crypto("keystore 锁损坏".into()))? =
                std::sync::Arc::new(dpapi);
            if let Ok(mut g) = self.keystore_kind.write() {
                *g = "windows-dpapi".into();
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = password;
            Err(JmailError::Config("非 Windows 平台无安装模式（DPAPI）可切回".into()))
        }
    }

    // ── 开发阶段 开发阶段#4：jmail-img:// 图片代理（07 §13：Rust 代理拉取 → 壳侧缓存）──

    /// 远程图片拉取（无 cookie jar、UA `Jmail/1.0 (+https://jmail.cn)`、
    /// ≤10MB/15s、重定向 ≤3）。仅 http/https；字节直出（壳侧缓存后经
    /// jmail-img:// 自定义协议提供）。追踪像素默认阻断口径不变——本用例
    /// 只在前端「显示图片」/白名单放行后被调用。
    pub async fn fetch_remote_image(&self, url: String) -> Result<Vec<u8>, JmailError> {
        let u = url.trim().to_string();
        if !(u.starts_with("http://") || u.starts_with("https://")) {
            return Err(JmailError::Config("图片代理仅支持 http/https 地址".into()));
        }
        // Android P0：网络段包 rt.spawn（无 Rust tokio reactor 裸 .await 即 panic）
        let rt = self.rt.clone();
        let fut = rt.spawn(async move {
            jmail_protocol::https_get_bytes(
                &u,
                jmail_protocol::IMAGE_MAX_BYTES,
                jmail_protocol::IMAGE_TIMEOUT,
            )
            .await
        });
        fut.await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?
            .map_err(JmailError::from)
    }

    /// 文件夹同步状态 JSON（开发阶段 UI 进度展示钩子）。
    pub async fn folder_sync_state(&self, folder_id: i64) -> Result<String, JmailError> {
        let f = self
            .db_call(move |s| s.get_folder(folder_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {folder_id}")))?;
        let st: FolderSyncState = serde_json::from_str(&f.sync_state).unwrap_or_default();
        serde_json::to_string(&st).map_err(|e| JmailError::Store(e.to_string()))
    }

    // ── 开发阶段 接口缺口补齐（开发阶段 报告 §7 十项）─────────────────────────────────

    /// 账户列表（缺口 #1：活跃账户投影；软删账户 is_enabled=false 不出，壳侧
    /// accounts.json 索引文件可撤除）。
    pub async fn list_accounts(&self) -> Result<Vec<AccountSummaryRecord>, JmailError> {
        let accs = self.db_call(move |s| s.list_enabled_accounts()).await?;
        Ok(accs
            .into_iter()
            .map(|a| AccountSummaryRecord {
                id: a.id,
                email: a.email,
                display_name: a.display_name,
                color: a.color,
                provider: a.provider,
                auth_type: a.auth_type,
                is_enabled: a.is_enabled,
            })
            .collect())
    }

    /// 免费档账户数上限（缺口 #10 配套导出，UI 提示用）。
    pub async fn free_account_limit(&self) -> i64 {
        FREE_ACCOUNT_LIMIT
    }

    /// 测试连接（缺口 #2：壳侧桥接升为门面正规用例。IMAP/SMTP **分探**，各 20s 超时；
    /// 单边失败不影响另一边，结果互不掩盖——向导在账户入库前调用）。
    /// 开发阶段（相关改进）：全走当前代理配置（None=直连；System=WinINET 探测；
    /// Custom=SOCKS5/HTTP 隧道），结果明细注明「经代理/直连」与代理错误原样上抛。
    pub async fn test_connection(
        &self,
        cfg: AccountConfig,
        secret: String,
    ) -> Result<ConnectionTestRecord, JmailError> {
        let email = cfg.email.clone();
        let is_oauth = cfg.auth_type == AuthType::OAuth2;
        let rt = self.rt.clone();
        // 开发阶段：代理解析先行（配置非法 → 双探直接失败并回报原因）
        let proxy_target = self.proxy_target().map_err(JmailError::Config)?;
        let proxy_note = match &proxy_target {
            Some(t) => format!("经 {}", t.display()),
            None => "直连".to_string(),
        };

        // IMAP 分探
        let imap_res: Result<(), String> = match (cfg.imap_host, cfg.imap_port, cfg.imap_security) {
            (Some(host), Some(port), Some(sec)) => {
                if !jmail_protocol::plaintext_allowed(sec, is_oauth) {
                    Err("OAuth 账户禁止明文 IMAP（安全策略 §8.3）".into())
                } else {
                    let icfg = ImapConfig::new(host, port as u16, sec)
                        .with_proxy(proxy_target.clone());
                    let user = email.clone();
                    let sec2 = secret.clone();
                    let oauth = is_oauth;
                    let fut = rt.spawn(async move {
                        let mut c = ImapClient::new(icfg);
                        c.connect().await?;
                        if oauth {
                            c.login_xoauth2(&user, &sec2).await?;
                        } else {
                            c.login(&user, &sec2).await?;
                        }
                        c.logout().await?;
                        Ok::<(), jmail_protocol::ProtocolError>(())
                    });
                    match tokio::time::timeout(CONNECTION_TEST_TIMEOUT, fut).await {
                        Ok(Ok(Ok(()))) => Ok(()),
                        Ok(Ok(Err(e))) => Err(e.to_string()),
                        Ok(Err(e)) => Err(format!("join: {e}")),
                        Err(_) => Err("IMAP 连接超时（20s）：检查 host/port/SSL 与网络".into()),
                    }
                }
            }
            _ => Err("IMAP host/port/security 配置缺失".into()),
        };

        // SMTP 分探
        let smtp_res: Result<(), String> = match (cfg.smtp_host, cfg.smtp_port, cfg.smtp_security) {
            (Some(host), Some(port), Some(sec)) => {
                if !jmail_protocol::plaintext_allowed(sec, is_oauth) {
                    Err("OAuth 账户禁止明文 SMTP（安全策略 §5/§8.3）".into())
                } else {
                    let scfg = jmail_protocol::smtp::SmtpConfig::new(host, port as u16, sec)
                        .with_proxy(proxy_target.clone());
                    let user = email;
                    let sec2 = secret;
                    let fut = rt.spawn(async move {
                        let mut c = SmtpClient::new(scfg);
                        c.connect().await?;
                        // 相关改进：AUTH 机制协商（LOGIN 优先于 PLAIN）
                        c.auth(&user, &sec2).await?;
                        c.quit().await?;
                        Ok::<(), jmail_protocol::ProtocolError>(())
                    });
                    match tokio::time::timeout(CONNECTION_TEST_TIMEOUT, fut).await {
                        Ok(Ok(Ok(()))) => Ok(()),
                        Ok(Ok(Err(e))) => Err(e.to_string()),
                        Ok(Err(e)) => Err(format!("join: {e}")),
                        Err(_) => Err("SMTP 连接超时（20s）：检查 host/port/STARTTLS 与网络".into()),
                    }
                }
            }
            _ => Err("SMTP host/port/security 配置缺失".into()),
        };

        Ok(ConnectionTestRecord {
            imap_ok: imap_res.is_ok(),
            smtp_ok: smtp_res.is_ok(),
            imap_detail: imap_res
                .map(|()| format!("IMAP 连接与登录成功（{proxy_note}）"))
                .unwrap_or_else(|e| format!("{proxy_note}：{e}")),
            smtp_detail: smtp_res
                .map(|()| format!("SMTP 连接与认证成功（{proxy_note}）"))
                .unwrap_or_else(|e| format!("{proxy_note}：{e}")),
        })
    }

    /// 会话内邮件列表（缺口 #3：邮件卡堆叠，01 §3.2 完整体；时间正序，排除 orphaned）。
    pub async fn list_thread_messages(
        &self,
        thread_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MessageRecord>, JmailError> {
        let msgs = self
            .db_call(move |s| s.list_thread_messages(thread_id, offset, limit))
            .await?;
        // 会话聚合阅读（三端共用本投影）：HTML 补填与 get_message 同源（fill_safe_html），
        // 避免聚合展开退化为纯文本。db_call 已返回、DB 锁已释放，此处只做同步 blob 读。
        Ok(msgs
            .into_iter()
            .map(|m| {
                let html_ref = m.body_html_ref.clone();
                let mut rec = message_record_from(m);
                fill_safe_html(&self.blob, &mut rec, html_ref.as_deref());
                rec
            })
            .collect())
    }

    /// 邮件标志位（缺口 #4：已读/星标/删除位；本地即时生效 + thread 计数重算，
    /// 服务端 STORE 记 sync_op 队列由同步/IDLE 回放消费）。位定义见 `jmail_model::msg_flags`。
    pub async fn set_message_flags(&self, message_id: i64, flags: i64) -> Result<(), JmailError> {
        self.db_call(move |s| {
            let m = s
                .get_message(message_id)?
                .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
            s.set_message_flags(message_id, flags)?;
            let payload = serde_json::json!({
                "folder_id": m.folder_id,
                "uid": m.uid,
                "uidvalidity": m.uidvalidity,
                "flags": flags,
            });
            s.push_sync_op(
                m.account_id,
                Some(m.folder_id),
                Some(message_id),
                SyncOpType::Flags,
                &payload.to_string(),
            )?;
            Ok(())
        })
        .await
    }

    /// 删除账户（缺口 #5）。默认**软删**（`is_enabled=0` + `extra.deleted_at`；
    /// 消息/blob/凭据全部保留可恢复）；`purge = true` 硬删：事务级联清 12 表相关行
    /// + blob 文件 + 凭据（cred_ref）。
    pub async fn delete_account(
        &self,
        account_id: i64,
        purge: bool,
    ) -> Result<AccountDeleteReport, JmailError> {
        if purge {
            let acc = self
                .db_call(move |s| s.get_account(account_id))
                .await?
                .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?;
            let refs = self.db_call(move |s| s.delete_account_cascade(account_id)).await?;
            let mut removed = 0i64;
            for r in &refs {
                if self.blob.remove(r) {
                    removed += 1;
                }
            }
            // 凭据清理（不存在视为已清理）
            match self.keystore().delete(&acc.cred_ref).await {
                Ok(()) | Err(jmail_crypto::CryptoError::NotFound(_)) => {}
                Err(e) => return Err(e.into()),
            }
            Ok(AccountDeleteReport { mode: "purged".into(), blob_files_removed: removed })
        } else {
            let ok = self.db_call(move |s| s.soft_delete_account(account_id)).await?;
            Ok(AccountDeleteReport {
                mode: if ok { "soft_deleted".into() } else { "not_found".into() },
                blob_files_removed: 0,
            })
        }
    }

    /// 发件队列列表（缺口 #6：跨重启 outbox 可见，07 §5 完整态）。
    pub async fn list_outbox(
        &self,
        account_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<OutboxRecord>, JmailError> {
        let items = self
            .db_call(move |s| s.list_outbox(account_id, offset, limit))
            .await?;
        Ok(items.into_iter().map(outbox_record_from).collect())
    }

    /// 单条发件项（缺口 #6 配套）。
    pub async fn get_outbox_item(&self, outbox_id: i64) -> Result<OutboxRecord, JmailError> {
        let item = self
            .db_call(move |s| s.get_outbox(outbox_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("outbox {outbox_id}")))?;
        Ok(outbox_record_from(item))
    }

    /// 开发阶段 开发阶段#3：发件队列总数（outbox 页分页条「共 Z 条」数据面）。
    pub async fn list_outbox_count(&self, account_id: i64) -> Result<i64, JmailError> {
        self.db_call(move |s| s.count_outbox(account_id)).await
    }

    /// 开发阶段 开发阶段#3：单条重试（queued/retrying → 立即 attempt_send 一轮；
    /// attempts 语义与既有退避同源：成功 sent / 失败按退避回 retrying）。
    pub async fn retry_outbox_item(&self, outbox_id: i64) -> Result<SendReceipt, JmailError> {
        let item = self
            .db_call(move |s| s.get_outbox(outbox_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("outbox {outbox_id}")))?;
        if !matches!(item.state, OutboxState::Queued | OutboxState::Retrying) {
            return Err(JmailError::Config(format!(
                "状态 {} 不可重试（仅排队/重试中可重试）",
                item.state.as_str()
            )));
        }
        let account_id = item.account_id;
        let (smtp_cfg, from_email, secret) = self.smtp_params(account_id).await?;
        let mime = self.blob.read(&item.mime_ref).map_err(JmailError::from)?;
        let rcpts: Vec<String> = serde_json::from_str(&item.recipients_json)
            .map_err(|e| JmailError::Store(e.to_string()))?;
        let message_id = String::from_utf8_lossy(&mime)
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("message-id:"))
            .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
            .unwrap_or_default();
        let task = SendTask {
            outbox_id: item.id,
            account_id,
            smtp_cfg,
            from_email,
            secret,
            rcpts,
            mime,
            message_id,
            subject: None,
            pgp_note: String::new(),
        };
        self.attempt_send(task).await
    }

    /// 开发阶段 开发阶段#3：单条取消（queued/retrying → failed「用户取消」；已发送/
    /// 发送中/终态不可取消——SMTP 已投递不可撤回）。
    pub async fn cancel_outbox_item(&self, outbox_id: i64) -> Result<(), JmailError> {
        let item = self
            .db_call(move |s| s.get_outbox(outbox_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("outbox {outbox_id}")))?;
        if !matches!(item.state, OutboxState::Queued | OutboxState::Retrying) {
            return Err(JmailError::Config(format!(
                "状态 {} 不可取消（SMTP 已投递不可撤回）",
                item.state.as_str()
            )));
        }
        self.db_call(move |s| {
            s.update_outbox_state(
                outbox_id,
                OutboxState::Failed,
                item.attempts,
                Some("用户取消（本机撤销发送）"),
                None,
                None,
            )
        })
        .await?;
        Ok(())
    }

    // ── 相关改进：附件按需下载 + 存量懒式补提取 ─────────────────────────

    /// 读原邮件附件字节（相关改进③：回复/转发「带原邮件附件」）。
    /// blob 直读优先（已回填/已落盘）；未落盘 → 联网 FETCH BODY[part] → CTE 解码
    /// （**只读语义**：不回填 blob、不落盘，与 download_attachment 的写路径区分）。
    /// 离线时错误文案明确「需联网」。
    pub async fn get_attachment_bytes(
        &self,
        message_id: i64,
        attachment_id: i64,
    ) -> Result<Vec<u8>, JmailError> {
        // 1. 附件行 + 邮件行（归属校验：附件必须属于该邮件）
        let (att, m) = self
            .db_call(move |s| {
                let att = s
                    .get_attachment(attachment_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("attachment {attachment_id}")))?;
                if att.message_id != message_id {
                    return Err(StoreError::NotFound(format!(
                        "attachment {attachment_id} 不属于 message {message_id}"
                    )));
                }
                let m = s
                    .get_message(message_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
                Ok((att, m))
            })
            .await?;
        // 2. blob 直读优先
        if !att.blob_ref.is_empty() && self.blob.exists(&att.blob_ref) {
            return self.blob.read(&att.blob_ref).map_err(JmailError::from);
        }
        // 3. 联网按需拉取（BODY[part]；part_path 空 = BODY[TEXT] 单部件兜底）
        let (imap_cfg, user, secret, is_oauth) = self.imap_params(m.account_id).await?;
        let remote_name = self
            .db_call(move |s| Ok(s.get_folder(m.folder_id)?.map(|f| f.remote_name)))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
        let uid = m.uid as u32;
        let part = att.part_path.clone();
        let rt = self.rt.clone();
        let fetched = rt
            .spawn(async move {
                let mut client = ImapClient::new(imap_cfg);
                client.connect().await.map_err(|e| {
                    JmailError::Protocol(format!("读取附件需联网（连接失败）：{e}"))
                })?;
                if is_oauth {
                    client.login_xoauth2(&user, &secret).await?;
                } else {
                    client.login(&user, &secret).await?;
                }
                client.select(&remote_name).await?;
                let raw = client.fetch_body_part(&remote_name, uid, &part).await?;
                client.logout().await?;
                Ok::<_, JmailError>(raw)
            })
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")))??;
        // 4. CTE 解码（BODY[part] 返回编码态字节）
        Ok(jmail_mail::decode_transfer(&att.cte, &fetched))
    }

    /// 附件下载（blob 已落盘直读；未落盘 → 联网 FETCH BODY[part] → CTE 解码 →
    /// 回填 blob（下次离线可下）→ 写 save_path。离线时错误文案明确「需联网」）。
    pub async fn download_attachment(
        &self,
        message_id: i64,
        attachment_id: i64,
        save_path: String,
    ) -> Result<AttachmentSaved, JmailError> {
        // 1. 附件行 + 邮件行（归属校验：附件必须属于该邮件）
        let (att, m) = self
            .db_call(move |s| {
                let att = s
                    .get_attachment(attachment_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("attachment {attachment_id}")))?;
                if att.message_id != message_id {
                    return Err(StoreError::NotFound(format!(
                        "attachment {attachment_id} 不属于 message {message_id}"
                    )));
                }
                let m = s
                    .get_message(message_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
                Ok((att, m))
            })
            .await?;
        // 2. 字节获取：blob 直读优先（已回填/已落盘）
        let bytes = if !att.blob_ref.is_empty() && self.blob.exists(&att.blob_ref) {
            self.blob.read(&att.blob_ref).map_err(JmailError::from)?
        } else {
            // 3. 联网按需拉取（IMAP BODY[part]；part_path 空 = BODY[TEXT] 单部件兜底）
            let (imap_cfg, user, secret, is_oauth) = self.imap_params(m.account_id).await?;
            let remote_name = self
                .db_call(move |s| {
                    Ok(s.get_folder(m.folder_id)?.map(|f| f.remote_name))
                })
                .await?
                .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
            let uid = m.uid as u32;
            let part = att.part_path.clone();
            let rt = self.rt.clone();
            let fetched = rt
                .spawn(async move {
                    let mut client = ImapClient::new(imap_cfg);
                    client.connect().await.map_err(|e| {
                        JmailError::Protocol(format!("附件下载需联网（连接失败）：{e}"))
                    })?;
                    if is_oauth {
                        client.login_xoauth2(&user, &secret).await?;
                    } else {
                        client.login(&user, &secret).await?;
                    }
                    client.select(&remote_name).await?;
                    let raw = client.fetch_body_part(&remote_name, uid, &part).await?;
                    client.logout().await?;
                    Ok::<_, JmailError>(raw)
                })
                .await
                .map_err(|e| JmailError::Config(format!("join: {e}")))??;
            // 4. CTE 解码（BODY[part] 返回编码态字节）
            let decoded = jmail_mail::decode_transfer(&att.cte, &fetched);
            // 5. 回填 blob（下次离线可下载）
            let blob_ref = self
                .blob
                .write(m.account_id, &decoded)
                .map_err(JmailError::from)?;
            let att_id = att.id;
            self.db_call(move |s| s.update_attachment_blob_ref(att_id, &blob_ref))
                .await?;
            decoded
        };
        // 6. 写用户指定路径（父目录不存在则创建）
        let path = PathBuf::from(&save_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| JmailError::Store(format!("创建目录失败: {e}")))?;
        }
        std::fs::write(&path, &bytes)
            .map_err(|e| JmailError::Store(format!("写入文件失败: {e}")))?;
        let sha256 = hex::encode(Sha256::digest(&bytes));
        Ok(AttachmentSaved { saved_path: save_path, size: bytes.len() as i64, sha256 })
    }

    /// 存量邮件附件清单补提取（懒式）：开发阶段 前入库邮件 body_text 已被 开发阶段 迁移重写为
    /// 解码文本、attachment 表无行——has_attachments=1（开发阶段 结构检测已回填）但表空时，
    /// 联网重拉一次 BODY[TEXT] 全段 → 现场提取元数据入库 → 返回附件清单。
    /// 已有附件行直接返回（幂等）；离线报错明确。
    pub async fn refresh_attachments(
        &self,
        message_id: i64,
    ) -> Result<Vec<AttachmentRecord>, JmailError> {
        let existing = self
            .db_call(move |s| {
                let m = s
                    .get_message(message_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))?;
                let atts = s.list_attachments(message_id)?;
                Ok((m, atts))
            })
            .await?;
        let (m, atts) = existing;
        if !atts.is_empty() {
            return Ok(atts
                .into_iter()
                .map(|a| attachment_record_from(a))
                .collect());
        }
        if !m.has_attachments || m.uid <= 0 {
            return Err(JmailError::NotFound(format!(
                "message {message_id} 无附件标记或无服务端 UID，无法补提取"
            )));
        }
        // 联网重拉 BODY[TEXT]（一次性；离线报错明确）
        let (imap_cfg, user, secret, is_oauth) = self.imap_params(m.account_id).await?;
        let remote_name = self
            .db_call(move |s| Ok(s.get_folder(m.folder_id)?.map(|f| f.remote_name)))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
        let uid = m.uid as u32;
        let rt = self.rt.clone();
        let section = rt
            .spawn(async move {
                let mut client = ImapClient::new(imap_cfg);
                client.connect().await.map_err(|e| {
                    JmailError::Protocol(format!("附件信息获取需联网（连接失败）：{e}"))
                })?;
                if is_oauth {
                    client.login_xoauth2(&user, &secret).await?;
                } else {
                    client.login(&user, &secret).await?;
                }
                client.select(&remote_name).await?;
                let body = client.fetch_body(&remote_name, uid).await?;
                client.logout().await?;
                Ok::<_, JmailError>(body)
            })
            .await
            .map_err(|e| JmailError::Config(format!("join: {e}")))??;
        let extracted = jmail_mail::extract_attachments(&section);
        let (n, mid) = self
            .db_call(move |s| {
                let n = s.replace_attachments(message_id, &extracted)?;
                let rows = s.list_attachments(message_id)?;
                Ok((n, rows))
            })
            .await?;
        eprintln!("jmail: 存量附件补提取 message {message_id} → {n} 个附件");
        Ok(mid.into_iter().map(|a| attachment_record_from(a)).collect())
    }

    // ── 相关改进 P1②（开发阶段）：过滤规则设置页 core 支撑 ─────────────────────────

    /// 规则清单（account_id=None = 全局规则 + 各账号规则；引擎按 priority 升序消费）。
    pub async fn list_rules(&self, account_id: Option<i64>) -> Result<Vec<RuleRecord>, JmailError> {
        let rules = self.db_call(move |s| s.list_rules(account_id)).await?;
        Ok(rules.into_iter().map(rule_record_from).collect())
    }

    /// 新建规则（条件/动作合法性前置校验：非法 field/op/kind 拒绝落库）。
    pub async fn create_rule(&self, input: RuleInput) -> Result<RuleRecord, JmailError> {
        let (conditions_json, actions_json) = validate_rule_payload(&input)?;
        let account_id = input.account_id;
        let name = input.name.clone();
        let priority = input.priority;
        let enabled = true;
        let trigger = normalize_trigger(&input.trigger)?;
        let stop = input.stop_processing;
        // 2026-12-13 §4.1 商业边界门禁：只做"上限判定"，不含任何计费/签发逻辑。
        // 免费档 **全局 10 条**（jmail_rules::FREE_RULE_LIMIT，相关改进：跨账户累计），
        // VIP → -1 不限。判界必须用全库聚合计数，**不得**用 list_rules(account_id).len()
        // ——后者按账户计数，多账户可逐账户绕过上限。
        let existing_rules = self.db_call(move |s| s.count_rules_all()).await?;
        let rule_limit = self.effective_rule_limit().await;
        if jmail_rules::exceeds_rule_limit(existing_rules, rule_limit) {
            return Err(JmailError::Config(format!(
                "免费版规则总数上限 {rule_limit} 条（当前 {existing_rules} 条，含所有账户）；激活 VIP 可解除此限制"
            )));
        }
        let id = self
            .db_call(move |s| {
                s.insert_rule(account_id, &name, priority, enabled, &trigger, &conditions_json, &actions_json, stop)
            })
            .await?;
        let rule = self
            .db_call(move |s| Ok(s.get_rule(id)?.ok_or_else(|| StoreError::NotFound(format!("rule {id}")))?))
            .await?;
        Ok(rule_record_from(rule))
    }

    /// 更新规则（全字段覆盖；账号维度不可改——改账号=删旧建新；enabled 保留现值，
    /// 开关切换走 set_rule_enabled）。
    pub async fn update_rule(&self, rule_id: i64, input: RuleInput) -> Result<RuleRecord, JmailError> {
        let (conditions_json, actions_json) = validate_rule_payload(&input)?;
        let existing = self
            .db_call(move |s| s.get_rule(rule_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("rule {rule_id}")))?;
        let enabled = existing.enabled;
        let name = input.name.clone();
        let trigger = normalize_trigger(&input.trigger)?;
        let (priority, stop) = (input.priority, input.stop_processing);
        self.db_call(move |s| {
            s.update_rule(rule_id, &name, priority, enabled, &trigger, &conditions_json, &actions_json, stop)
        })
        .await?;
        let rule = self
            .db_call(move |s| Ok(s.get_rule(rule_id)?.ok_or_else(|| StoreError::NotFound(format!("rule {rule_id}")))?))
            .await?;
        Ok(rule_record_from(rule))
    }

    /// 删除规则。
    pub async fn delete_rule(&self, rule_id: i64) -> Result<(), JmailError> {
        let n = self.db_call(move |s| s.delete_rule(rule_id)).await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("rule {rule_id}")));
        }
        Ok(())
    }

    /// 启用/停用（设置页开关；停用规则在引擎侧永不命中）。
    pub async fn set_rule_enabled(&self, rule_id: i64, enabled: bool) -> Result<(), JmailError> {
        let n = self.db_call(move |s| s.set_rule_enabled(rule_id, enabled)).await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("rule {rule_id}")));
        }
        Ok(())
    }

    // ── 相关改进 P3⑦（开发阶段）：OpenPGP 端到端加密 ──────────────────────────────

    /// 生成 PGP 密钥对（Ed25519 + X25519 加密子键；私钥仅本次返回，core 不落库）。
    #[allow(clippy::too_many_arguments)]
    pub fn pgp_generate_keypair(
        &self,
        email: String,
        display_name: String,
        passphrase: String,
    ) -> Result<PgpKeypairGenerated, JmailError> {
        if email.trim().is_empty() {
            return Err(JmailError::Config("PGP 邮箱不能为空".into()));
        }
        let (pub_a, sec_a, fp) =
            jmail_crypto::pgp::generate_key_pair(email.trim(), display_name.trim(), &passphrase)?;
        Ok(PgpKeypairGenerated {
            email: email.trim().to_string(),
            public_armored: pub_a,
            secret_armored: sec_a,
            fingerprint: fp,
        })
    }

    /// 导入联系人公钥（armor 先解析验证 + 指纹提取再落库；upsert=TOFU 更新）。
    pub async fn pgp_import_public_key(
        &self,
        email: String,
        armored: String,
        source: String,
    ) -> Result<PgpKeyImported, JmailError> {
        if !matches!(source.as_str(), "manual" | "autocrypt") {
            return Err(JmailError::Config(format!("source 仅 manual|autocrypt，得到 {source}")));
        }
        let (normalized, fp) = jmail_crypto::pgp::import_public_key_normalized(&armored)?;
        let email_norm = email.trim().to_ascii_lowercase();
        let existed = self
            .db_call({ let e = email_norm.clone(); move |s| Ok(s.get_pgp_key(&e)?.is_some()) })
            .await?;
        self.db_call({
            let e = email_norm.clone();
            let (a, f, src) = (normalized.clone(), fp.clone(), source.clone());
            move |s| s.upsert_pgp_key(&e, &a, &f, &src)
        })
        .await?;
        Ok(PgpKeyImported { email: email_norm, fingerprint: fp, source, replaced: existed })
    }

    /// 导出联系人公钥（按邮箱；规范化 armor 原样出 FFI）。
    pub async fn pgp_export_public_key(&self, email: String) -> Result<PgpKeyRecord, JmailError> {
        let email_norm = email.trim().to_ascii_lowercase();
        let key = self
            .db_call({ let e = email_norm.clone(); move |s| s.get_pgp_key(&e) })
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("pgp_key {email_norm}")))?;
        Ok(pgp_key_record_from(key))
    }

    /// 联系人公钥清单（设置页 PGP 管理列表）。
    pub async fn pgp_list_keys(&self) -> Result<Vec<PgpKeyRecord>, JmailError> {
        let keys = self.db_call(|s| s.list_pgp_keys()).await?;
        Ok(keys.into_iter().map(pgp_key_record_from).collect())
    }

    /// 删除联系人公钥。
    pub async fn pgp_delete_key(&self, email: String) -> Result<(), JmailError> {
        let email_norm = email.trim().to_ascii_lowercase();
        let n = self.db_call({ let e = email_norm.clone(); move |s| s.delete_pgp_key(&e) }).await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("pgp_key {email_norm}")));
        }
        Ok(())
    }

    /// 文本加密（收件人公钥 SEIPDv1+AES256；可选随附签名）。
    pub fn pgp_encrypt_text(
        &self,
        recipient_public_armored: String,
        plaintext: String,
        sign_secret_armored: Option<String>,
        sign_passphrase: String,
    ) -> Result<String, JmailError> {
        jmail_crypto::pgp::encrypt_text(
            &recipient_public_armored,
            &plaintext,
            sign_secret_armored.as_deref(),
            &sign_passphrase,
        )
        .map_err(JmailError::from)
    }

    /// 解密 + 可选验签（错误私钥/口令 → 显式错误，绝不静默降级）。
    pub fn pgp_decrypt_text(
        &self,
        recipient_secret_armored: String,
        passphrase: String,
        cipher_armored: String,
        sender_public_armored: Option<String>,
    ) -> Result<PgpDecrypted, JmailError> {
        let out = jmail_crypto::pgp::decrypt_text(
            &recipient_secret_armored,
            &passphrase,
            &cipher_armored,
            sender_public_armored.as_deref(),
        )?;
        Ok(PgpDecrypted {
            content: out.content,
            signature_state: out.signature_state,
            signer_fingerprint: out.signer_fingerprint,
        })
    }

    /// Autocrypt 头解析（`addr=/keydata=/prefer-encrypt=`；keydata 即验指纹）。
    pub fn pgp_parse_autocrypt(&self, header_value: String) -> Result<AutocryptParsed, JmailError> {
        let info = jmail_crypto::pgp::parse_autocrypt_header(&header_value)?;
        Ok(AutocryptParsed {
            addr: info.addr,
            keydata_base64: info.keydata_base64,
            prefer_encrypt: info.prefer_encrypt.unwrap_or_default(),
            key_fingerprint: info.key_fingerprint,
        })
    }

    // ── 相关改进 P3⑨（开发阶段）：Pro 设备绑定（VIP 账号 ≤5 台）───────────────────

    /// 注册/复激活设备；超出 [VIP_DEVICE_LIMIT] 时按 last_seen 最旧挤下线。
    pub async fn register_device(
        &self,
        account_id: i64,
        device_id: String,
        device_name: String,
    ) -> Result<DeviceRegisterReport, JmailError> {
        let device_id = device_id.trim().to_string();
        if device_id.is_empty() {
            return Err(JmailError::Config("device_id 不能为空".into()));
        }
        self.db_call({ let d = device_id.clone(); let n = device_name.trim().to_string(); move |s| s.upsert_device(account_id, &d, &n) })
            .await?;
        // 挤下线：活跃数超上限 → 逐个移除 last_seen 最旧者（新注册设备 last_seen=now 必最新）
        let mut revoked: Option<String> = None;
        loop {
            let n = self.db_call(move |s| s.count_active_devices(account_id)).await?;
            if n <= VIP_DEVICE_LIMIT {
                break;
            }
            let oldest = self
                .db_call(move |s| s.oldest_active_device(account_id))
                .await?
                .ok_or_else(|| JmailError::Store("活跃设备超限但无活跃设备行（数据异常）".into()))?;
            self.db_call({ let d = oldest.device_id.clone(); move |s| s.deactivate_device(&d) }).await?;
            revoked = Some(oldest.device_id);
        }
        let active_count = self.db_call(move |s| s.count_active_devices(account_id)).await?;
        let device = self
            .db_call({
                let d = device_id.clone();
                move |s| {
                    s.list_devices(account_id)?
                        .into_iter()
                        .find(|x| x.device_id == d)
                        .ok_or_else(|| StoreError::NotFound(format!("device {d}")))
                }
            })
            .await?;
        let revoked_any = revoked.is_some();
        Ok(DeviceRegisterReport {
            device: device_record_from(device),
            active_count,
            revoked_device_id: revoked,
            revoked_any,
        })
    }

    /// 设备清单（设置页设备管理列表；is_active=false = 已被挤下线/手动下线）。
    pub async fn list_devices(&self, account_id: i64) -> Result<Vec<DeviceRecord>, JmailError> {
        let devices = self.db_call(move |s| s.list_devices(account_id)).await?;
        Ok(devices.into_iter().map(device_record_from).collect())
    }

    /// 手动下线设备（设置页主动移除；同 VIP 挤下线通道）。
    pub async fn deactivate_device(&self, device_id: String) -> Result<(), JmailError> {
        let d = device_id.trim().to_string();
        let n = self.db_call({ let d = d.clone(); move |s| s.deactivate_device(&d) }).await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("device {d}")));
        }
        Ok(())
    }

    // ── 相关改进 P3⑦ v1.1（开发阶段 追加）：OpenPGP 完整端到端链路 ─────────────────

    /// 加密邮件解密阅读（口令解锁通道；get_message 自动解密失败/口令保护邮件用）。
    /// 签名验证：发件人地址在联系人/钥匙环有公钥时自动验（verified=✓ / invalid=⚠）。
    pub async fn decrypt_message(
        &self,
        message_id: i64,
        passphrase: String,
    ) -> Result<PgpMessageDecrypted, JmailError> {
        self.decrypt_message_inner(message_id, passphrase).await
    }

    /// 解密核心（get_message 自动解密与显式解锁共用）。
    async fn decrypt_message_inner(
        &self,
        message_id: i64,
        passphrase: String,
    ) -> Result<PgpMessageDecrypted, JmailError> {
        let m = self
            .db_call(move |s| {
                s.get_message(message_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("message {message_id}")))
            })
            .await?;
        // 本账号私钥（钥匙环 secret_armored 列）
        let account_email = self
            .db_call({ let a = m.account_id; move |s| Ok(s.get_account(a)?.map(|x| x.email)) })
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {}", m.account_id)))?;
        let secret = self
            .db_call({ let e = account_email.clone(); move |s| s.get_pgp_secret(&e) })
            .await?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| JmailError::Crypto(format!("本账号（{account_email}）钥匙环无私钥，无法解密")))?;
        // 密文 armor（raw MIME / 正文）
        let raw = match &m.raw_ref {
            Some(r) => self.blob.read(r).map_err(JmailError::from)?,
            None => m.body_text.clone().into_bytes(),
        };
        let raw_str = String::from_utf8_lossy(&raw).into_owned();
        let armor = jmail_crypto::pgp::extract_pgp_message_armor(&raw_str)
            .ok_or_else(|| JmailError::Crypto("邮件不含 PGP MESSAGE 密文".into()))?;
        // 发件人验签（地址在联系人/钥匙环有公钥 → 自动验）
        let sender_addr = extract_email_address(&m.from_text);
        let sender_public = self
            .db_call({ let a = m.account_id; let e = sender_addr.clone(); move |s| s.lookup_recipient_pubkey(a, &e) })
            .await?
            .filter(|s| !s.trim().is_empty());
        let out = jmail_crypto::pgp::decrypt_text(
            &secret,
            &passphrase,
            &armor,
            sender_public.as_deref(),
        )?;
        // 内层 RFC822 → 正文/主题
        let inner_bytes = out.content.as_bytes().to_vec();
        let body_text = jmail_mail::parse_text_body(&inner_bytes)
            .filter(|b| !b.trim().is_empty())
            .unwrap_or_else(|| out.content.clone());
        Ok(PgpMessageDecrypted {
            message_id,
            body_text,
            subject: extract_subject_from_rfc822(&out.content),
            signature_state: out.signature_state,
            signer_fingerprint: out.signer_fingerprint,
        })
    }

    /// 收件人加密就绪预检（撰写窗「N/M 可加密」提示；encrypt 发送同口径）。
    pub async fn check_recipients_encryptable(
        &self,
        account_id: i64,
        recipients: Vec<String>,
    ) -> Result<PgpRecipientCheck, JmailError> {
        let mut covered = Vec::new();
        let mut missing = Vec::new();
        for r in recipients {
            let email = extract_email_address(&r);
            let has = self
                .db_call({ let a = account_id; let e = email.clone(); move |s| s.lookup_recipient_pubkey(a, &e) })
                .await?
                .is_some();
            if has { covered.push(email) } else { missing.push(email) }
        }
        Ok(PgpRecipientCheck { all_covered: missing.is_empty(), covered, missing })
    }

    /// 存/更新本账号私钥（解密阅读依赖；armor 先解析验证。口令保护说明见报告 §v1.1）。
    pub async fn pgp_store_secret_key(
        &self,
        email: String,
        secret_armored: String,
    ) -> Result<PgpKeyRecord, JmailError> {
        let email_norm = email.trim().to_ascii_lowercase();
        let (_sec, fp) = jmail_crypto::pgp::parse_secret_key(&secret_armored)?;
        // 无对应行 → 先建公钥环行（公钥由私钥推导）
        if self
            .db_call({ let e = email_norm.clone(); move |s| Ok(s.get_pgp_key(&e)?.is_none()) })
            .await?
        {
            let pub_armored = jmail_crypto::pgp::export_secret_public_part(&secret_armored)?;
            self.db_call({
                let e = email_norm.clone(); let p = pub_armored.clone(); let f = fp.clone();
                move |s| s.upsert_pgp_key(&e, &p, &f, "manual")
            })
            .await?;
        }
        let n = self
            .db_call({ let e = email_norm.clone(); let s2 = secret_armored.clone(); move |s| s.store_pgp_secret(&e, &s2) })
            .await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("pgp_key {email_norm}")));
        }
        let key = self
            .db_call({ let e = email_norm.clone(); move |s| s.get_pgp_key(&e) })
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("pgp_key {email_norm}")))?;
        Ok(pgp_key_record_from(key))
    }

    // ── 通讯录（开发阶段 v1.1：contact 表——前端联系人编辑/通讯录 Tab）──────────────

    /// 新建/更新联系人（email 账号内唯一；返回投影）。
    pub async fn upsert_contact(
        &self,
        account_id: i64,
        email: String,
        display_name: Option<String>,
    ) -> Result<ContactRecord, JmailError> {
        let email_norm = email.trim().to_ascii_lowercase();
        if email_norm.is_empty() || !email_norm.contains('@') {
            return Err(JmailError::Config(format!("联系人邮箱非法：{email:?}")));
        }
        self.db_call({
            let e = email_norm.clone(); let d = display_name.clone();
            move |s| s.upsert_contact(account_id, &e, d.as_deref())
        })
        .await?;
        let c = self
            .db_call({ let a = account_id; let e = email_norm.clone(); move |s| {
                s.list_contacts(a)?.into_iter().find(|x| x.email == e)
                    .ok_or_else(|| StoreError::NotFound(format!("contact {e}")))
            } })
            .await?;
        Ok(contact_record_from(c))
    }

    /// 联系人清单（has_pgp_key 徽章由 pgp_pubkey 非空驱动；加密就绪一目了然）。
    pub async fn list_contacts(&self, account_id: i64) -> Result<Vec<ContactRecord>, JmailError> {
        let contacts = self.db_call(move |s| s.list_contacts(account_id)).await?;
        Ok(contacts.into_iter().map(contact_record_from).collect())
    }

    /// 录入/更新联系人公钥（粘贴 .asc/文本；armor 解析验证 + 规范化后双写
    /// contact.pgp_pubkey 与 pgp_key 钥匙环——加密发送按邮箱匹配即生效）。
    pub async fn set_contact_pgp_key(
        &self,
        contact_id: i64,
        armored: String,
    ) -> Result<ContactRecord, JmailError> {
        let c = self
            .db_call(move |s| {
                s.get_contact(contact_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("contact {contact_id}")))
            })
            .await?;
        let (normalized, fp) = jmail_crypto::pgp::import_public_key_normalized(&armored)?;
        self.db_call({
            let p = normalized.clone(); let f = fp.clone();
            move |s| s.update_contact_pgp(contact_id, &p, &f)
        })
        .await?;
        // 钥匙环双写（邮箱维度加密匹配通道）
        self.db_call({
            let e = c.email.clone(); let p = normalized; let f = fp.clone();
            move |s| s.upsert_pgp_key(&e, &p, &f, "manual")
        })
        .await?;
        let c2 = self
            .db_call(move |s| {
                s.get_contact(contact_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("contact {contact_id}")))
            })
            .await?;
        Ok(contact_record_from(c2))
    }

    /// 删除联系人。
    pub async fn delete_contact(&self, contact_id: i64) -> Result<(), JmailError> {
        let n = self.db_call(move |s| s.delete_contact(contact_id)).await?;
        if n == 0 {
            return Err(JmailError::NotFound(format!("contact {contact_id}")));
        }
        Ok(())
    }

    /// PGP 缺钥策略（encrypt 发送遇无公钥收件人）："allow_plaintext"（默认）| "reject"。
    pub async fn set_pgp_missing_key_policy(&self, policy: String) -> Result<(), JmailError> {
        if !matches!(policy.as_str(), "allow_plaintext" | "reject") {
            return Err(JmailError::Config(format!(
                "policy 仅 allow_plaintext|reject，得到 {policy}"
            )));
        }
        self.db_call({ let p = policy.clone(); move |s| s.meta_set(PGP_MISSING_KEY_POLICY_META, &p) })
            .await?;
        Ok(())
    }

    pub async fn get_pgp_missing_key_policy(&self) -> Result<String, JmailError> {
        Ok(self
            .db_call(move |s| s.meta_get(PGP_MISSING_KEY_POLICY_META))
            .await?
            .unwrap_or_else(|| "allow_plaintext".into()))
    }
}

// ── 开发阶段 接线（相关改进 P1②）：规则执行引擎挂收信链 ─────────────────────────────
// ⚠ 本 impl 块**不得**并入上方 `#[uniffi::export]` 块——uniffi 属性宏导出块内
// 全部方法（含私有），非 FFI 侧辅助必须驻留独立普通 impl（开发阶段 编译实证）。
// 触发点 = sync_account 收尾（jmail-sync 逐封新邮件 rowid 上行 → 此处评估）。
// 动作语义（本地优先 本地先行；本地动作即时生效，远端一致性仅 flags 走 sync_op
// 回放——与 开发阶段 STORE 回放链一致；move/delete 远端镜像列后续波次）：
// - move_to_folder：本地迁移（目标夹跨账号/缺失 → 跳过该动作）；
// - mark_read / mark_starred：本地位集 + sync_op Flags 入队（服务端 STORE 回放）；
// - delete_local：账号 \Trash 夹存在 → 本地移入；无 \Trash → DELETED 位（软删口径，
//   与壳侧批量删除一致）；
// - add_label：**真实写入** message_label（标签须存在且与邮件同账号，跨账号或
//   不存在的 label id 跳过该动作——宁缺勿滥，与 move 目标夹校验同口径）；
// - notify：收信链 no-op（通知由前端 sync 链/托盘通知承担，core 不重复弹）。
// trigger=incoming|both 参与；manual-only 不参与；enabled=false 永不命中（引擎锁定）。
impl JmailCore {
    /// 对本轮新邮件逐封应用过滤规则。返回命中规则并执行了动作的邮件数。
    /// best-effort：单封/单动作失败计数跳过，不上抛（不阻断同步主流程）。
    async fn apply_rules_to_new_mail(
        &self,
        account_id: i64,
        message_ids: &[i64],
    ) -> Result<usize, JmailError> {
        let mut rules = self.load_incoming_rules(account_id).await?;
        if rules.is_empty() {
            return Ok(0);
        }
        let mut applied = 0usize;
        for &mid in message_ids {
            let m = match self
                .db_call(move |s| Ok(s.get_message(mid)?.filter(|m| m.account_id == account_id)))
                .await?
            {
                Some(m) => m,
                None => continue,
            };
            let ctx = jmail_rules::MatchContext {
                subject: m.subject.clone(),
                from: Some(m.from_text.clone()),
                to: Some(m.recipients.clone()),
                has_attachments: m.has_attachments,
                risk_flags: m.risk_flags,
            };
            let hits = jmail_rules::evaluate(&mut rules, &ctx);
            if hits.is_empty() {
                continue;
            }
            // 动作平铺（命中规则按优先级序；stop_processing 命中即止——evaluate 已短路
            // 后续规则评估，此处对动作展开同样在 stop 命中后截断）。
            let mut plan: Vec<jmail_rules::RuleAction> = Vec::new();
            for hid in &hits {
                if let Some(r) = rules.iter().find(|r| r.id == *hid) {
                    plan.extend(r.actions.iter().cloned());
                    if r.stop_processing {
                        break;
                    }
                }
            }
            let acted = self
                .db_call(move |s| execute_rule_actions(s, account_id, mid, &plan))
                .await?;
            if acted {
                applied += 1;
            }
        }
        Ok(applied)
    }

    /// 载入 trigger ∈ {incoming, both} 且 enabled 的规则（JSON → LoadedRule；
    /// 非法 JSON 行丢弃——宁缺勿滥，与引擎未知条件不匹配同口径）。
    async fn load_incoming_rules(
        &self,
        account_id: i64,
    ) -> Result<Vec<jmail_rules::LoadedRule>, JmailError> {
        let rows = self.db_call(move |s| s.list_rules(Some(account_id))).await?;
        Ok(rows
            .into_iter()
            .filter(|r| r.enabled && matches!(r.trigger.as_str(), "incoming" | "both"))
            .filter_map(|r| {
                let conditions: Vec<jmail_rules::RuleCondition> =
                    serde_json::from_str(&r.conditions_json).ok()?;
                let actions: Vec<jmail_rules::RuleAction> =
                    serde_json::from_str(&r.actions_json).ok()?;
                Some(jmail_rules::LoadedRule {
                    id: r.id,
                    priority: r.priority,
                    enabled: r.enabled,
                    stop_processing: r.stop_processing,
                    conditions,
                    actions,
                })
            })
            .collect())
    }

    // ── 开发阶段①（相关改进）补记：本方法原驻留 #[uniffi::export] 块内——
    // uniffi 属性宏导出块内全部方法（含 JSON 串面基元签名）一律进 FFI 面 →
    // kt 绑定漂移（bindings 未同步再生成）。壳侧经 rlib 直调本方法、不依赖
    // FFI 面 → 移入本非导出 impl 块（开发阶段 块同规：非 FFI 辅助驻留普通 impl）。
    /// 各文件夹未读数投影（JSON 字符串返回零 DTO 管道）。
    /// 口径 = folder LEFT JOIN message（orphaned=0 且 SEEN 位清零，与 thread.unread_count
    /// 投影刷新同口径）按 folder 聚合——账号列表文件夹红底白字徽章数据面。
    /// **该账号下全部文件夹都出行（未读 0 也返回 `{"folderId":..,"unread":0}`）**：
    /// 前端按 folderId 合并投影，若 0 未读的文件夹缺行（旧 SQL 只从 message 分组），
    /// 从 >0 变为 0 的文件夹（失败回滚/批量移出/全部标已读）旧徽章永远清不掉
    /// （2026-12-27 未读徽章残留缺陷根因）。JSON 形状不变：`[{"folderId":2,"unread":3},…]`。
    pub async fn folder_unread_counts_json(&self, account_id: i64) -> Result<String, JmailError> {
        self.db_call(move |s| {
            let mut st = s.conn.prepare(
                "SELECT f.id, COUNT(m.id) FROM folder f \
                 LEFT JOIN message m ON m.folder_id = f.id AND m.orphaned = 0 AND (m.flags & 1) = 0 \
                 WHERE f.account_id = ?1 \
                 GROUP BY f.id ORDER BY f.id",
            )?;
            let rows = st.query_map([account_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            let mut out = String::from("[");
            for row in rows {
                let (fid, n) = row?;
                if out.len() > 1 {
                    out.push(',');
                }
                out.push_str(&format!("{{\"folderId\":{fid},\"unread\":{n}}}"));
            }
            out.push(']');
            Ok(out)
        })
        .await
    }
}

/// OutboxItem → UniFFI 投影（recipients_json 解析；非法 JSON 容错为空表）。
/// draft.recipients_json / cc_json / bcc_json → 地址数组（`save_draft` 写入侧为
/// `serde_json::to_string(&Vec<String>)`；None / 空串 / 损坏 JSON → 空数组）。
fn parse_recipients_json(raw: Option<&str>) -> Vec<String> {
    raw.filter(|s| !s.trim().is_empty())
        .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        .unwrap_or_default()
}

/// 相关改进：`body_html` 非空白 → 写入 blobs 并返回内容寻址引用；否则 `None`。
///
/// 独立自由函数（**不在** `#[uniffi::export] impl JmailCore` 里）——blob 引用是
/// 内部实现细节，按纪律不该漏进 FFI 面（导出块内的私有方法也会被 UniFFI 扫描）。
fn write_html_blob_ref(
    blob: &BlobStore,
    account_id: i64,
    body_html: &Option<String>,
) -> Result<Option<String>, JmailError> {
    match body_html.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(html) => blob
            .write(account_id, html.as_bytes())
            .map(Some)
            .map_err(JmailError::from),
        None => Ok(None),
    }
}

fn outbox_record_from(o: jmail_model::OutboxItem) -> OutboxRecord {
    let recipients: Vec<String> = serde_json::from_str(&o.recipients_json).unwrap_or_default();
    OutboxRecord {
        id: o.id,
        account_id: o.account_id,
        state: o.state.as_str().to_string(),
        attempts: o.attempts,
        last_error: o.last_error,
        next_retry_at: o.next_retry_at,
        scheduled_at: o.scheduled_at,
        sent_message_id: o.sent_message_id,
        recipients,
    }
}

// ── 相关改进（开发阶段）：门面辅助（规则载荷校验 + 三组 Record 投影）──────────────

/// 展示串 → 邮箱地址（`Name <a@b>` / `a@b`；小写规范化）。
fn extract_email_address(display: &str) -> String {
    if let (Some(lt), Some(gt)) = (display.rfind('<'), display.rfind('>')) {
        if gt > lt {
            return display[lt + 1..gt].trim().to_ascii_lowercase();
        }
    }
    display.trim().to_ascii_lowercase()
}

/// RFC822 文本提取 Subject（单行头；折叠行由 build_simple_mime 生成端保证不出现）。
fn extract_subject_from_rfc822(rfc822: &str) -> Option<String> {
    rfc822
        .lines()
        .take_while(|l| !l.trim().is_empty())
        .find(|l| l.to_ascii_lowercase().starts_with("subject:"))
        .map(|l| l["subject:".len()..].trim().to_string())
}

/// 开发阶段：收信链规则动作执行（单封；store 单次锁内顺序执行）。
/// 返回是否有动作实际生效（命中但已处目标态亦计命中——语义幂等）。
/// 动作映射：move_to_folder（本地迁移，目标夹同账号校验）/ mark_read /
/// mark_starred（位集 + sync_op Flags 入队，开发阶段 STORE 回放上行）/ delete_local
///（\Trash 本地移入，无 \Trash 账号回退 DELETED 软删位）/ add_label（真实写入
/// message_label，标签须同账号）/ notify（收信链 no-op：通知由前端 sync 链/托盘
/// 通知承担，core 不重复弹）。
fn execute_rule_actions(
    s: &Store,
    account_id: i64,
    message_id: i64,
    actions: &[jmail_rules::RuleAction],
) -> Result<bool, StoreError> {
    let mut acted = false;
    for a in actions {
        match a.kind.as_str() {
            jmail_rules::action_kinds::MOVE_TO_FOLDER => {
                let Some(fid) = a.param.as_deref().and_then(|p| p.trim().parse::<i64>().ok()) else {
                    continue;
                };
                let Some(f) = s.get_folder(fid)? else { continue };
                if f.account_id != account_id {
                    continue; // 目标夹跨账号：跳过该动作（宁缺勿滥）
                }
                s.move_message_to_folder(message_id, fid)?;
                acted = true;
            }
            jmail_rules::action_kinds::MARK_READ | jmail_rules::action_kinds::MARK_STARRED => {
                let Some(m) = s.get_message(message_id)? else { continue };
                let bit = if a.kind == jmail_rules::action_kinds::MARK_READ {
                    jmail_model::msg_flags::SEEN
                } else {
                    jmail_model::msg_flags::FLAGGED
                };
                let new_flags = m.flags | bit;
                if new_flags != m.flags {
                    s.set_message_flags(message_id, new_flags)?;
                    let payload = serde_json::json!({
                        "folder_id": m.folder_id,
                        "uid": m.uid,
                        "uidvalidity": m.uidvalidity,
                        "flags": new_flags,
                    });
                    s.push_sync_op(
                        account_id,
                        Some(m.folder_id),
                        Some(message_id),
                        SyncOpType::Flags,
                        &payload.to_string(),
                    )?;
                }
                acted = true;
            }
            jmail_rules::action_kinds::DELETE_LOCAL => {
                let trash = s
                    .list_folders(account_id)?
                    .into_iter()
                    .find(|f| matches!(f.special_use, Some(jmail_model::SpecialUse::Trash)));
                match trash {
                    Some(f) => {
                        s.move_message_to_folder(message_id, f.id)?;
                    }
                    None => {
                        // 无 \Trash 账号 → 软删位（与壳侧批量删除同口径；sync_op 回放）
                        let Some(m) = s.get_message(message_id)? else { continue };
                        let new_flags = m.flags | jmail_model::msg_flags::DELETED;
                        s.set_message_flags(message_id, new_flags)?;
                        let payload = serde_json::json!({
                            "folder_id": m.folder_id,
                            "uid": m.uid,
                            "uidvalidity": m.uidvalidity,
                            "flags": new_flags,
                        });
                        s.push_sync_op(
                            account_id,
                            Some(m.folder_id),
                            Some(message_id),
                            SyncOpType::Flags,
                            &payload.to_string(),
                        )?;
                    }
                }
                acted = true;
            }
            jmail_rules::action_kinds::ADD_LABEL => {
                // core-cap：真实写入 message_label（此前为 no-op）
                let Some(lid) = a.param.as_deref().and_then(|p| p.trim().parse::<i64>().ok()) else {
                    continue;
                };
                // 标签必须存在且属于同一账号（跨账号标签静默跳过，宁缺勿滥）
                let owned = self_label_owned(s, account_id, lid)?;
                if !owned {
                    continue;
                }
                s.add_message_label(message_id, lid)?;
                acted = true;
            }
            _ => {} // notify：收信链 no-op（通知由前端 sync 链承担）
        }
    }
    Ok(acted)
}

/// 标签归属校验（规则 add_label 用）：标签存在且属于该账号。
fn self_label_owned(s: &Store, account_id: i64, label_id: i64) -> Result<bool, StoreError> {
    Ok(s
        .conn
        .query_row(
            "SELECT account_id = ?2 FROM label WHERE id = ?1",
            rusqlite::params![label_id, account_id],
            |r| r.get::<_, bool>(0),
        )
        .ok()
        .unwrap_or(false))
}

/// trigger 规范化（incoming | manual | both 之外拒绝）。
fn normalize_trigger(t: &str) -> Result<String, JmailError> {
    match t.trim() {
        "incoming" | "manual" | "both" => Ok(t.trim().to_string()),
        other => Err(JmailError::Config(format!(
            "trigger 仅 incoming|manual|both，得到 {other:?}"
        ))),
    }
}

/// 规则载荷校验 + JSON 序列化（条件/动作非法值在门面拒绝，防脏数据入库）。
fn validate_rule_payload(input: &RuleInput) -> Result<(String, String), JmailError> {
    use jmail_rules::{action_kinds, condition_fields};
    if input.name.trim().is_empty() {
        return Err(JmailError::Config("规则名称不能为空".into()));
    }
    if input.conditions.is_empty() {
        return Err(JmailError::Config("至少一个条件（Foxmail 语义：条件 AND 组合）".into()));
    }
    if input.actions.is_empty() {
        return Err(JmailError::Config("至少一个动作".into()));
    }
    for c in &input.conditions {
        if !condition_fields::ALL.contains(&c.field.as_str()) {
            return Err(JmailError::Config(format!(
                "条件字段 {c:?} 非法（合法: {ALL:?}）",
                ALL = condition_fields::ALL
            )));
        }
        if !condition_fields::OPS.contains(&c.op.as_str()) {
            return Err(JmailError::Config(format!(
                "匹配方式 {op:?} 非法（合法: {OPS:?}）",
                op = c.op,
                OPS = condition_fields::OPS
            )));
        }
        let is_text = condition_fields::TEXT_FIELDS.contains(&c.field.as_str());
        let is_bool = c.field == condition_fields::HAS_ATTACHMENT;
        let is_flag = c.field == condition_fields::RISK_FLAGS;
        if is_flag && c.op != "is_set" {
            return Err(JmailError::Config("risk_flags 仅支持 is_set".into()));
        }
        if is_bool && c.op != "equals" {
            return Err(JmailError::Config("has_attachment 仅支持 equals（\"true\"/\"false\"）".into()));
        }
        if is_text && (c.op == "is_set" || c.value.as_deref().map(str::trim).unwrap_or("").is_empty()) {
            return Err(JmailError::Config(format!("文本条件 {field:?} 需要 value", field = c.field)));
        }
    }
    for a in &input.actions {
        if !action_kinds::ALL.contains(&a.kind.as_str()) {
            return Err(JmailError::Config(format!(
                "动作 {kind:?} 非法（合法: {ALL:?}）",
                kind = a.kind,
                ALL = action_kinds::ALL
            )));
        }
        if a.kind == action_kinds::MOVE_TO_FOLDER
            && a.param.as_deref().map(str::trim).unwrap_or("").is_empty()
        {
            return Err(JmailError::Config("move_to_folder 需要 param = 目标 folder rowid".into()));
        }
        if a.kind == action_kinds::ADD_LABEL {
            let ok = a
                .param
                .as_deref()
                .map(str::trim)
                .and_then(|p| p.parse::<i64>().ok())
                .map(|v| v > 0)
                .unwrap_or(false);
            if !ok {
                return Err(JmailError::Config(
                    "add_label 需要 param = 标签 id（正整数；先 create_label 建标签）".into(),
                ));
            }
        }
    }
    let conditions_json = serde_json::to_string(&input.conditions).map_err(|e| JmailError::Store(e.to_string()))?;
    let actions_json = serde_json::to_string(&input.actions).map_err(|e| JmailError::Store(e.to_string()))?;
    Ok((conditions_json, actions_json))
}

/// jmail_model::Rule（conditions_json/actions_json）→ RuleRecord（JSON 反序列化容错为空数组）。
fn rule_record_from(r: jmail_model::Rule) -> RuleRecord {
    let conditions: Vec<RuleConditionSpec> = serde_json::from_str(&r.conditions_json).unwrap_or_default();
    let actions: Vec<RuleActionSpec> = serde_json::from_str(&r.actions_json).unwrap_or_default();
    RuleRecord {
        id: r.id,
        account_id: r.account_id,
        name: r.name,
        priority: r.priority,
        enabled: r.enabled,
        trigger: r.trigger,
        conditions,
        actions,
        stop_processing: r.stop_processing,
    }
}

fn pgp_key_record_from(k: jmail_model::PgpKey) -> PgpKeyRecord {
    PgpKeyRecord {
        id: k.id,
        email: k.email,
        key_armored: k.key_armored,
        fingerprint: k.fingerprint,
        source: k.source,
        created_at: k.created_at,
        updated_at: k.updated_at,
    }
}

fn device_record_from(d: jmail_model::DeviceInfo) -> DeviceRecord {
    DeviceRecord {
        id: d.id,
        account_id: d.account_id,
        device_id: d.device_id,
        device_name: d.device_name,
        is_active: d.is_active,
        first_seen: d.first_seen,
        last_seen: d.last_seen,
    }
}

fn contact_record_from(c: jmail_model::Contact) -> ContactRecord {
    ContactRecord {
        id: c.id,
        account_id: c.account_id,
        email: c.email,
        display_name: c.display_name,
        has_pgp_key: c.pgp_pubkey.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
        pgp_fingerprint: c.pgp_fingerprint,
        created_at: c.created_at,
        updated_at: c.updated_at,
    }
}

// ── core-cap：12 项门面能力补齐（IDLE / 按需正文 / 备份恢复 / 导出 / 标签 /
//    稍后处理 / 冲突 / 身份 / 定时发送）──────────────────────────────────────
// 说明：本块全部为 FFI 面方法（Kotlin 经 UniFFI、鸿蒙经 NAPI 包装）；
// 内部辅助（zip 读写、blob 遍历）驻留 `zipstore` 模块与下方普通 impl 块，
// 不进绑定面（开发阶段① 纪律：非 FFI 辅助不得驻留导出块）。
#[uniffi::export(async_runtime = "tokio")]
impl JmailCore {
    /// 启动该账号的 IDLE 实时通道（内部 spawn：连接 → 登录 → INBOX 29 分钟预算
    /// 循环，断线退避重连）。返回是否**新启动**（已在运行/占位中 → false）。
    ///
    /// P1-7 硬化：
    /// ② 单飞行——「查 + 占位」在同一把锁内完成（先 insert 占位槽再 spawn），
    ///    配置校验失败/被 stop 取消时回滚删除占位，杜绝并发双起；
    /// ③ 与 full_sync 互斥——同账号 full_sync 在跑直接拒绝（明确错误文案）。
    pub async fn start_idle(&self, account_id: i64) -> Result<bool, JmailError> {
        let (shutdown, rx) = tokio::sync::watch::channel(false);
        let mut rx = rx;
        // ② 原子「查并占位」：占位失败回滚，成功后才离开锁
        {
            let mut guard = self
                .idle_loops
                .lock()
                .map_err(|e| JmailError::Config(format!("idle_loops poisoned: {e}")))?;
            if let Some(slot) = guard.get(&account_id) {
                if slot.is_busy() {
                    return Ok(false); // 运行中或占位中
                }
                // 自然结束（连接失败/服务器无 IDLE 能力）的陈旧槽 → 清掉再占位
                guard.remove(&account_id);
            }
            guard.insert(account_id, IdleSlot { shutdown: shutdown.clone(), task: None });
        }
        // ③ 与同步互斥：在锁外做（避免与 sync_account 的 running_syncs 锁交叉死锁）
        match self.sync_running(account_id) {
            Ok(false) => {}
            Ok(true) => {
                self.drop_own_idle_slot(account_id, &shutdown);
                return Err(JmailError::Config(format!(
                    "账号 {account_id} 正在同步中：同账号不允许同时 full_sync + IDLE，请等同步结束再启动 IDLE"
                )));
            }
            Err(e) => {
                self.drop_own_idle_slot(account_id, &shutdown);
                return Err(e);
            }
        }
        // 配置/凭据前置校验（缺 host/端口/凭据 → 明确错误，不 spawn 僵尸任务）
        let params = self.imap_params(account_id).await;
        let (imap_cfg, user, secret, is_oauth, receiver_domain) = match params {
            Ok((cfg, user, secret, is_oauth)) => {
                let domain = user.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_default();
                (cfg, user, secret, is_oauth, domain)
            }
            Err(e) => {
                self.drop_own_idle_slot(account_id, &shutdown);
                return Err(e);
            }
        };
        // 配置校验期间已被 stop_idle 取消 → 不再 spawn
        if *rx.borrow() {
            self.drop_own_idle_slot(account_id, &shutdown);
            return Ok(false);
        }
        let rt = self.rt.clone();
        let db = self.db.clone();
        let blob = self.blob.clone();
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<jmail_sync::SyncEvent>();
        // 注：`run_idle_loop` 的 future 非 Send（引擎内部在 await 之间存在
        // MutexGuard 持有时序，见 jmail-sync engine.rs idle_step）→ 不能直接
        // `rt.spawn`。改走 spawn_blocking + 线程内 current-thread runtime
        // （`block_on` 不要求 Send），连接/登录/循环全在专属线程上跑。
        let task = rt.spawn_blocking(move || {
            let local = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(_) => return,
            };
            local.block_on(async move {
                let mut client = ImapClient::new(imap_cfg);
                if client.connect().await.is_err() {
                    return;
                }
                let login = if is_oauth {
                    client.login_xoauth2(&user, &secret).await
                } else {
                    client.login(&user, &secret).await
                };
                if login.is_err() {
                    return;
                }
                let mut engine = jmail_sync::SyncEngine::new(&mut client, db, account_id, ev_tx);
                engine.creds = Some(jmail_sync::LoginCreds { username: user, secret, xoauth2: is_oauth });
                engine.blob = Some(blob);
                engine.receiver_domains = vec![receiver_domain];
                // 服务器无 IDLE 能力 → Unsupported 错误直接退出（调用方降级轮询）
                let _ = engine.run_idle_loop("INBOX", &mut rx).await;
            });
        });
        // 事件消费者：保持通道不阻塞引擎（IDLE 事件已落库，前端靠 sync 进度/刷新感知）
        rt.spawn(async move { while ev_rx.recv().await.is_some() {} });
        // 回填任务句柄：仅当占位仍属于本次调用（否则说明已被 stop_idle 撤占）
        let mut guard = self
            .idle_loops
            .lock()
            .map_err(|e| JmailError::Config(format!("idle_loops poisoned: {e}")))?;
        match guard.get_mut(&account_id) {
            Some(slot) if slot.shutdown.same_channel(&shutdown) => {
                slot.task = Some(task);
                Ok(true)
            }
            _ => {
                drop(guard);
                // 占位已被撤销：任务已在关机信号下启动，run_idle_loop 首轮即退出
                task.abort();
                Ok(false)
            }
        }
    }

    /// 停止该账号的 IDLE 通道。返回是否确有通道被停止（含"占位中"的启动流程）。
    ///
    /// P1-7①：置停机信号后 `run_idle_loop` 通过 `tokio::select!` 与在途 IDLE 等待
    /// 竞速 → **秒级**返回（旧实现最坏要等满 29 分钟预算）。
    pub async fn stop_idle(&self, account_id: i64) -> Result<bool, JmailError> {
        let mut guard = self
            .idle_loops
            .lock()
            .map_err(|e| JmailError::Config(format!("idle_loops poisoned: {e}")))?;
        match guard.remove(&account_id) {
            Some(slot) => {
                let _ = slot.shutdown.send(true);
                if let Some(task) = slot.task {
                    // spawn_blocking 任务一旦开跑就不能被 abort 终止，真正的停机靠
                    // 上面的 watch 信号（select! 竞速）；abort 只覆盖"还没排到线程"的窗口。
                    task.abort();
                }
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// 该账号 IDLE 通道是否仍在运行（自然退出/未启动 → false；启动占位期 → true）。
    pub async fn is_idle_running(&self, account_id: i64) -> Result<bool, JmailError> {
        self.idle_slot_busy(account_id)
    }

    /// 按需取正文（`FetchState::HeaderOnly` 邮件打开时补拉一次并落库）。
    /// 返回 None = 邮件不存在；联网失败 → Protocol 错误（文案含「需联网」）。
    pub async fn get_message_body(&self, message_id: i64) -> Result<Option<SanitizedBody>, JmailError> {
        let Some(mut msg) = self.db_call(move |s| s.get_message(message_id)).await? else {
            return Ok(None);
        };
        if msg.fetch_state == FetchState::HeaderOnly {
            if msg.uid <= 0 {
                return Err(JmailError::Config(format!(
                    "message {message_id} 无服务端 UID（本地导入/草稿），无法补拉正文"
                )));
            }
            let (imap_cfg, user, secret, is_oauth) = self.imap_params(msg.account_id).await?;
            let folder_id = msg.folder_id;
            let remote_name = self
                .db_call(move |s| Ok(s.get_folder(folder_id)?.map(|f| f.remote_name)))
                .await?
                .ok_or_else(|| JmailError::NotFound(format!("folder {folder_id}")))?;
            let uid = msg.uid as u32;
            let account_id = msg.account_id;
            let rt = self.rt.clone();
            let section = rt
                .spawn(async move {
                    let mut client = ImapClient::new(imap_cfg);
                    client.connect().await.map_err(|e| {
                        JmailError::Protocol(format!("正文补拉需联网（连接失败）：{e}"))
                    })?;
                    if is_oauth {
                        client.login_xoauth2(&user, &secret).await?;
                    } else {
                        client.login(&user, &secret).await?;
                    }
                    client.select(&remote_name).await?;
                    let body = client.fetch_body(&remote_name, uid).await?;
                    // base64-body-rc：BODY[TEXT] 不含顶层 MIME 头；单部件需外层头
                    // 的 CTE/charset/ctype 才能解码。补拉头段（失败时留空 → 行为同旧）。
                    let header = client
                        .fetch_envelope(&remote_name, uid)
                        .await
                        .ok()
                        .and_then(|m| m.header)
                        .unwrap_or_default();
                    client.logout().await?;
                    Ok::<_, JmailError>((body, header))
                })
                .await
                .map_err(|e| JmailError::Config(format!("join: {e}")))??;
            let (section, header) = section;
            let text = jmail_mail::text_from_body_section_with_headers(&section, &header);
            let atts = jmail_mail::extract_attachments(&section);
            let html_ref = match jmail_mail::html_from_body_section_with_headers(&section, &header) {
                Some(html) => Some(
                    self.blob
                        .write(account_id, html.as_bytes())
                        .map_err(JmailError::from)?,
                ),
                None => None,
            };
            self.db_call(move |s| {
                s.update_message_body(message_id, &text, "", FetchState::Full)?;
                if let Some(r) = html_ref.as_deref() {
                    s.update_message_html_ref(message_id, Some(r))?;
                }
                s.replace_attachments(message_id, &atts)?;
                Ok(())
            })
            .await?;
            // 重读行（拿到更新后的投影字段）
            msg = self
                .db_call(move |s| s.get_message(message_id))
                .await?
                .ok_or_else(|| JmailError::NotFound(format!("message {message_id}")))?;
        }
        let rec = message_record_from(msg.clone());
        let safe_html = msg
            .body_html_ref
            .as_deref()
            .and_then(|r| self.blob.read(r).ok())
            .map(|raw| jmail_mail::sanitize_html(&String::from_utf8_lossy(&raw)))
            .filter(|h| !jmail_mail::looks_like_mime_body(h));
        let atts_total: i64 = self
            .db_call(move |s| {
                Ok::<i64, StoreError>(
                    s.list_attachments(message_id)?.iter().map(|a| a.size).sum::<i64>(),
                )
            })
            .await?;
        Ok(Some(SanitizedBody {
            message_id,
            total_size: rec.body_text.len() as i64 + atts_total,
            body_text: rec.body_text,
            safe_html,
            fetch_state: msg.fetch_state,
        }))
    }

    /// 备份库到 `dir`（zip：`jmail.db` + `blobs/` 全树 + `manifest.json`）。返回备份包绝对路径。
    pub async fn backup(
        &self,
        dir: String,
        // 相关改进：跨端互导（docs/01 §2.2 开发阶段 硬指标）。给密码时把本机 db_key
        // 用「密码 → Argon2id KEK」包裹后写入 manifest，另一台设备可用同一密码解出
        // 源端 db_key 并把备份库 rekey 到自己的 db_key；不给则维持同机恢复。
        master_password: Option<String>,
    ) -> Result<String, JmailError> {
        let Some(db_path) = self.db_path.clone() else {
            return Err(JmailError::Config("内存档（ephemeral）不支持备份：无持久库文件".into()));
        };
        let counts = self.db_call(|s| s.backup_counts()).await?;
        // 清单 schema_version = **库内真实迁移版本**（PRAGMA user_version），
        // 而非 `jmail_model::SCHEMA_VERSION` 契约常量——后者按既有惯例不随迁移
        // 递增（v2~v7 均未 bump），用作跨版本互导判据会误判。
        let db_schema_version = self.db_call(|s| {
            jmail_store::current_version(&s.conn).map_err(StoreError::from)
        })
        .await?;
        let manifest = BackupManifest {
            schema_version: db_schema_version,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            created_at: jmail_model::now_epoch_ms(),
            counts: counts
                .into_iter()
                .map(|(table, count)| BackupItemCount { table, count })
                .collect(),
        };
        // 相关改进：可选跨端封装——把本机 db_key 用密码派生的 KEK 包裹进清单。
        // 包内 `jmail.db` 仍由本机 db_key 加密；接收端解出 db_key 后对备份库执行
        // `PRAGMA rekey` 换成自己的密钥，再替换本机库（docs/01 §2.2 开发阶段 硬指标）。
        let cross_device = match master_password.as_deref() {
            Some(pw) if !pw.is_empty() => {
                let seed = generate_db_key();
                let mut salt = [0u8; 16];
                salt.copy_from_slice(&seed[..16]);
                let params = MasterPasswordParams::standard();
                let kek = jmail_crypto::derive_kek(pw, &salt, params);
                let db_key_arr: [u8; 32] = self
                    .db_key
                    .as_slice()
                    .try_into()
                    .map_err(|_| JmailError::Crypto("db_key 长度异常（非 32 字节）".into()))?;
                let sealed = jmail_crypto::aead_seal(&kek, &db_key_arr).map_err(JmailError::from)?;
                Some(serde_json::json!({
                    "kdf": "argon2id",
                    "salt": hex::encode(salt),
                    "m_cost_kib": params.m_cost_kib,
                    "t_cost": params.t_cost,
                    "p_cost": params.p_cost,
                    "wrapped_db_key": hex::encode(sealed),
                }))
            }
            _ => None,
        };
        let manifest_json = serde_json::json!({
            "schema_version": manifest.schema_version,
            "core_version": manifest.core_version,
            "created_at": manifest.created_at,
            "counts": manifest.counts.iter().map(|c| (c.table.clone(), c.count)).collect::<std::collections::BTreeMap<_, _>>(),
            "cross_device": cross_device,
        })
        .to_string();
        // P1-4：一致性快照**在 db 锁内**产出（`VACUUM INTO`，退路 = checkpoint + 字节
        // 复制）。旧实现先 checkpoint 再放开锁读文件——并发写者可在窗口内写入，
        // 备份包的 jmail.db 与 WAL 因此不一致。
        let stamp = jmail_model::now_epoch_ms();
        let snap_path = self
            .data_dir
            .join(format!("backup-snapshot-{stamp}-{}.db", std::process::id()));
        {
            let src = db_path.clone();
            let dest = snap_path.clone();
            self.db_call(move |s| s.snapshot_to(&src, &dest)).await?;
        }
        let db_bytes = std::fs::read(&snap_path).map_err(|e| {
            let _ = std::fs::remove_file(&snap_path);
            JmailError::Store(format!("读取一致性快照失败: {e}"))
        })?;
        let _ = std::fs::remove_file(&snap_path);
        let mut entries = vec![
            zipstore::ZipEntry { name: "manifest.json".into(), data: manifest_json.into_bytes() },
            zipstore::ZipEntry { name: "jmail.db".into(), data: db_bytes },
        ];
        let blobs_root = self.data_dir.join("blobs");
        collect_blob_entries(&blobs_root, &blobs_root, &mut entries)?;
        let out_path = PathBuf::from(&dir).join(format!("jmail-backup-{stamp}.zip"));
        let out_for_zip = out_path.clone();
        self.rt
            .spawn_blocking(move || zipstore::write_zip(&out_for_zip, &entries))
            .await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?
            .map_err(JmailError::Store)?;
        Ok(out_path.to_string_lossy().into_owned())
    }

    /// 从备份包恢复（同 schema 校验；任何一步失败 → 回滚到恢复前状态）。
    pub async fn restore(
        &self,
        zip_path: String,
        // 相关改进：跨端互导——给密码且备份包内含 cross_device 段时，解出源端
        // db_key 并把备份库 rekey 到本机密钥；不给/密码错 → 仍返回 cross_device_unsupported。
        master_password: Option<String>,
    ) -> Result<RestoreReport, JmailError> {
        let Some(db_path) = self.db_path.clone() else {
            return Err(JmailError::Config("内存档（ephemeral）不支持恢复：无持久库文件".into()));
        };
        let data_dir = self.data_dir.clone();
        let db = self.db.clone();
        let db_key_hex = hex::encode(&self.db_key);
        let path = PathBuf::from(&zip_path);
        self.rt
            .spawn_blocking(move || restore_impl(&path, &db_path, &data_dir, &db, &db_key_hex, master_password.as_deref()))
            .await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?
    }

    /// 导出单封邮件为 .eml 文件（原始 MIME 优先；无 raw 时按字段重建 RFC822）。
    /// 返回实际写出的文件路径（顺序与入参一致；缺失 id 跳过）。
    pub async fn export_eml(
        &self,
        message_ids: Vec<i64>,
        dir: String,
    ) -> Result<Vec<String>, JmailError> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let msgs = self.db_call(move |s| s.messages_by_ids(&message_ids)).await?;
        let out_dir = PathBuf::from(&dir);
        std::fs::create_dir_all(&out_dir)
            .map_err(|e| JmailError::Store(format!("创建导出目录失败: {e}")))?;
        let mut written = Vec::with_capacity(msgs.len());
        for m in msgs {
            let raw = match m.raw_ref.as_deref().map(|r| self.blob.read(r)) {
                Some(Ok(bytes)) => bytes,
                _ => rebuild_rfc822(&m),
            };
            let stem = sanitize_file_stem(m.subject.as_deref().unwrap_or(""), m.id);
            let path = unique_path(&out_dir, &stem, "eml");
            std::fs::write(&path, &raw)
                .map_err(|e| JmailError::Store(format!("写入 .eml 失败: {e}")))?;
            written.push(path.to_string_lossy().into_owned());
        }
        Ok(written)
    }

    /// 导出文件夹为 MBOX（mboxrd 转义：正文行首 `From ` → `>From `）。返回条数。
    pub async fn export_mbox(&self, folder_id: i64, path: String) -> Result<i64, JmailError> {
        let msgs = self.db_call(move |s| s.messages_in_folder(folder_id)).await?;
        let mut out: Vec<u8> = Vec::new();
        for m in &msgs {
            let raw = match m.raw_ref.as_deref().map(|r| self.blob.read(r)) {
                Some(Ok(bytes)) => bytes,
                _ => rebuild_rfc822(m),
            };
            let from_line = format!(
                "From {} {}\n",
                m.from_text
                    .split('<')
                    .next()
                    .map(|s| s.trim().replace(' ', "_"))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "MAILER-DAEMON".into()),
                m.received_at / 1000
            );
            out.extend_from_slice(from_line.as_bytes());
            out.extend_from_slice(&escape_mboxrd(&raw));
            if !out.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.push(b'\n');
        }
        let target = PathBuf::from(&path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| JmailError::Store(format!("创建导出目录失败: {e}")))?;
        }
        std::fs::write(&target, &out)
            .map_err(|e| JmailError::Store(format!("写入 MBOX 失败: {e}")))?;
        Ok(msgs.len() as i64)
    }

    // ── 标签 ────────────────────────────────────────────────────────────────

    /// 标签清单（`list_labels`）。
    pub async fn list_labels(&self, account_id: i64) -> Result<Vec<LabelRecord>, JmailError> {
        let rows = self.db_call(move |s| s.list_labels(account_id)).await?;
        Ok(rows.into_iter().map(label_record_from).collect())
    }

    /// 新建标签（同名幂等：返回既有行）。
    pub async fn create_label(
        &self,
        account_id: i64,
        name: String,
        color: Option<String>,
    ) -> Result<LabelRecord, JmailError> {
        let id = self
            .db_call(move |s| s.create_label(account_id, &name, color.as_deref()))
            .await?;
        let labels = self.db_call(move |s| s.list_labels(account_id)).await?;
        labels
            .into_iter()
            .find(|l| l.id == id)
            .map(label_record_from)
            .ok_or_else(|| JmailError::Store(format!("标签 {id} 落库后读取失败")))
    }

    /// 删除标签（级联清关联）。返回清除的邮件关联数。
    pub async fn delete_label(&self, label_id: i64) -> Result<i64, JmailError> {
        self.db_call(move |s| Ok(s.delete_label(label_id)? as i64)).await
    }

    /// 整封覆写标签集（空集 = 清空）。返回写入关联行数。
    ///
    /// 相关改进：store 侧新增**账号归属校验**（标签必须与邮件同账号）。
    /// 拒绝原因属用户可理解语义 → [`friendly_store_err`] 原文上浮（不套
    /// 「存储层: config:」双层前缀）；其余存储故障照旧透传。
    pub async fn set_message_labels(
        &self,
        message_id: i64,
        label_ids: Vec<i64>,
    ) -> Result<i64, JmailError> {
        self.db_call(move |s| Ok(s.set_message_labels(message_id, &label_ids)? as i64))
            .await
            .map_err(friendly_store_err)
    }

    /// 某封邮件的标签 id 清单（详情回显）。
    pub async fn message_labels(&self, message_id: i64) -> Result<Vec<i64>, JmailError> {
        self.db_call(move |s| s.message_label_ids(message_id)).await
    }

    /// 按标签列邮件（分页；最新序）。
    pub async fn list_messages_by_label(
        &self,
        label_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MessageRecord>, JmailError> {
        let rows = self
            .db_call(move |s| s.list_messages_by_label(label_id, offset, limit))
            .await?;
        Ok(rows.into_iter().map(message_record_from).collect())
    }

    /// 附件 base64 直出（移动端阅读页附件条：返回
    /// `{"name","mime","size","base64"}` JSON）。
    ///
    /// 字节语义与 `get_attachment_bytes` 完全一致（blob 直读优先；未落盘 →
    /// 联网 FETCH BODY[part] + CTE 解码，离线错误文案明确「需联网」）；
    /// `size` = 解码后真实字节数。base64 而非字节数组：ArkTS/JSON 跨端一致，
    /// 与既有 `MailAttachment.data_b64` 入参口径同源。
    pub async fn get_attachment_base64(
        &self,
        message_id: i64,
        attachment_id: i64,
    ) -> Result<String, JmailError> {
        use base64::Engine as _;
        let att = self
            .db_call(move |s| {
                let att = s
                    .get_attachment(attachment_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("attachment {attachment_id}")))?;
                if att.message_id != message_id {
                    return Err(StoreError::NotFound(format!(
                        "attachment {attachment_id} 不属于 message {message_id}"
                    )));
                }
                Ok(att)
            })
            .await?;
        // P1-10：先查 size 再读 blob（旧实现无任何上限，一封 200MB 附件直接
        // base64 成 ~270MB 字符串经 FFI 送到 UI → OOM/ANR）。超限即明确拒绝并
        // 引导走导出通道（导出是流式写文件，不经 FFI 大对象）。
        if att.size > ATTACHMENT_BASE64_MAX_BYTES {
            return Err(JmailError::Config(format!(
                "附件过大（{} 字节，上限 {} 字节），请使用导出功能",
                att.size, ATTACHMENT_BASE64_MAX_BYTES
            )));
        }
        let bytes = self.get_attachment_bytes(message_id, attachment_id).await?;
        // 兜底：size 元数据缺失/失真（历史行 size=0）时按真实字节数再判一次
        if bytes.len() as i64 > ATTACHMENT_BASE64_MAX_BYTES {
            return Err(JmailError::Config(format!(
                "附件过大（{} 字节，上限 {} 字节），请使用导出功能",
                bytes.len(),
                ATTACHMENT_BASE64_MAX_BYTES
            )));
        }
        let payload = serde_json::json!({
            "name": att.filename,
            "mime": att.mime_type,
            "size": bytes.len() as i64,
            "base64": base64::engine::general_purpose::STANDARD.encode(&bytes),
        });
        Ok(payload.to_string())
    }

    // ── 稍后处理 snooze ────────────────────────────────────────────────────

    /// 会话置「稍后处理」：`until`（UTC epoch ms）前从会话列表隐藏，到期自动回归。
    pub async fn snooze_thread(&self, thread_id: i64, until: i64) -> Result<(), JmailError> {
        let now = jmail_model::now_epoch_ms();
        if until <= now {
            return Err(JmailError::Config(format!(
                "snooze 到期时刻必须晚于当前时间（now={now}, until={until}）"
            )));
        }
        self.db_call(move |s| s.snooze_thread(thread_id, until).map(|_| ()))
            .await
    }

    /// 取消会话的「稍后处理」（立即回归列表）。
    pub async fn unsnooze_thread(&self, thread_id: i64) -> Result<(), JmailError> {
        self.db_call(move |s| s.unsnooze_thread(thread_id).map(|_| ()))
            .await
    }

    /// 仍在稍后处理中的会话清单（到期者不再返回）。
    pub async fn list_snoozed(&self) -> Result<Vec<SnoozeRecord>, JmailError> {
        let rows = self.db_call(move |s| s.list_snoozed(None)).await?;
        Ok(rows.into_iter().map(snooze_record_from).collect())
    }

    // ── 冲突出口 ────────────────────────────────────────────────────────────

    /// 冲突操作清单（`OpState::Conflict`；按 id 升序分页）。
    pub async fn list_conflicts(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ConflictRecord>, JmailError> {
        let rows = self.db_call(move |s| s.list_conflicts(offset, limit)).await?;
        Ok(rows.into_iter().map(conflict_record_from).collect())
    }

    /// 冲突裁决：`KeepSide::Local` → 重置 pending（下次回放以本地为准）；
    /// `KeepSide::Remote` → 标记 done（丢弃本地意图）。返回是否命中冲突行。
    pub async fn resolve_conflict(&self, op_id: i64, keep: KeepSide) -> Result<bool, JmailError> {
        let keep_local = matches!(keep, KeepSide::Local);
        self.db_call(move |s| s.resolve_conflict(op_id, keep_local))
            .await
    }

    // ── 身份（签名 / Reply-To 数据源）────────────────────────────────────────

    /// 账号身份清单（默认身份优先）。
    pub async fn list_identities(&self, account_id: i64) -> Result<Vec<IdentityRecord>, JmailError> {
        let rows = self.db_call(move |s| s.list_identities(account_id)).await?;
        Ok(rows.into_iter().map(identity_record_from).collect())
    }

    /// 新建/更新身份（`input.id = None` → 新建；`is_default` → 同账号其他身份降级）。
    pub async fn upsert_identity(
        &self,
        input: IdentityInput,
    ) -> Result<IdentityRecord, JmailError> {
        let id = self
            .db_call(move |s| {
                s.upsert_identity(
                    input.id,
                    input.account_id,
                    &input.email,
                    input.display_name.as_deref(),
                    input.reply_to.as_deref(),
                    input.signature_html.as_deref(),
                    input.signature_text.as_deref(),
                    input.is_default,
                )
            })
            .await?;
        self.db_call(move |s| s.get_identity(id))
            .await?
            .map(identity_record_from)
            .ok_or_else(|| JmailError::Store(format!("身份 {id} 落库后读取失败")))
    }

    /// 删除身份（草稿/队列引用置空）。
    pub async fn delete_identity(&self, identity_id: i64) -> Result<(), JmailError> {
        self.db_call(move |s| s.delete_identity(identity_id).map(|_| ()))
            .await
    }

    // ── 定时发送 ────────────────────────────────────────────────────────────

    /// 待投递的定时邮件清单（`scheduled_at` 升序）。
    pub async fn list_scheduled(&self) -> Result<Vec<ScheduledRecord>, JmailError> {
        let rows = self.db_call(move |s| s.list_scheduled()).await?;
        let mut out = Vec::with_capacity(rows.len());
        for o in rows {
            let recipients: Vec<String> = serde_json::from_str(&o.recipients_json).unwrap_or_default();
            let subject = self
                .blob
                .read(&o.mime_ref)
                .ok()
                .and_then(|raw| extract_subject_from_rfc822(&String::from_utf8_lossy(&raw)));
            out.push(ScheduledRecord {
                outbox_id: o.id,
                account_id: o.account_id,
                subject,
                recipients,
                scheduled_at: o.scheduled_at.unwrap_or(0),
                state: o.state.as_str().to_string(),
                attempts: o.attempts,
            });
        }
        Ok(out)
    }

    /// 撤销定时发送。`draft_id` 参数名沿用历史签名，但**语义是 outbox rowid**
    /// （即 `ScheduledRecord.outbox_id`，`list_scheduled()` 的 `outboxId` 字段）。
    ///
    /// P1-11：删除旧实现的「按账号最新一条待投递」兜底——同一账号可能有多条
    /// 定时项，按"最新一条"猜测会把用户想撤销的那封留下、把另一封删掉（id
    /// 二义 = 静默误删）。现在只按 outbox rowid 精确匹配：未命中 → NotFound。
    pub async fn cancel_scheduled(&self, draft_id: i64) -> Result<bool, JmailError> {
        let done = self
            .db_call(move |s| s.cancel_scheduled(draft_id))
            .await?;
        if !done {
            return Err(JmailError::NotFound(format!(
                "定时发送项 {draft_id} 不存在或不在待投递态（该参数是 outbox rowid）"
            )));
        }
        Ok(true)
    }
}

// ── core-cap：非 FFI 内部辅助（备份/恢复 + 导出）──────────────────────────────

/// 递归收集 blobs 目录 → zip 条目（`blobs/<相对路径>`；空目录不建条目）。
fn collect_blob_entries(
    root: &Path,
    dir: &Path,
    out: &mut Vec<zipstore::ZipEntry>,
) -> Result<(), JmailError> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(JmailError::Store(format!("遍历 blobs 失败: {e}"))),
    };
    for entry in rd {
        let entry = entry.map_err(|e| JmailError::Store(format!("遍历 blobs 失败: {e}")))?;
        let p = entry.path();
        if p.is_dir() {
            collect_blob_entries(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| JmailError::Store(format!("blobs 相对路径失败: {e}")))?;
            let name = format!("blobs/{}", rel.to_string_lossy().replace('\\', "/"));
            let data = std::fs::read(&p)
                .map_err(|e| JmailError::Store(format!("读取 blob 失败 {}: {e}", p.display())))?;
            out.push(zipstore::ZipEntry { name, data });
        }
    }
    Ok(())
}

/// 恢复实现（同步；在 spawn_blocking 内执行）。
/// 步骤：解包 → 校验 manifest → **逐条校验 blobs 相对路径（P1-1 路径穿越）** →
/// **预检备份库能否用本机 db_key 打开（P1-5 跨端检测）** → 制作回滚副本（一致性
/// 快照，P1-4）→ 换库（checkpoint + 删 WAL，P1-4）→ 落位 → 校验条目数 →
/// 失败回滚并重开原库（回滚错误逐条收集，P1-3）。
fn restore_impl(
    zip_path: &Path,
    db_path: &Path,
    data_dir: &Path,
    db: &Arc<Mutex<Store>>,
    db_key_hex: &str,
    // 相关改进：跨端互导密码（None = 仅同机恢复，行为与 v0.8.0 一致）
    master_password: Option<&str>,
) -> Result<RestoreReport, JmailError> {
    // 1. 解包
    let entries = zipstore::read_zip(zip_path).map_err(JmailError::Store)?;
    let manifest_raw = entries
        .iter()
        .find(|e| e.name == "manifest.json")
        .ok_or_else(|| JmailError::Config("备份包缺少 manifest.json".into()))?;
    let manifest_json: serde_json::Value = serde_json::from_slice(&manifest_raw.data)
        .map_err(|e| JmailError::Config(format!("manifest.json 解析失败: {e}")))?;
    let schema_version = manifest_json
        .get("schema_version")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| JmailError::Config("manifest 缺少 schema_version".into()))?;
    // 备份版本 = 生成时库内迁移版本（PRAGMA user_version）。
    // 低于当前迁移目标 → **接受**并在打开时自动跑缺失迁移（向前兼容）；
    // 高于当前目标 → 拒绝（高版本库的新列/新表当前代码不认识，宁缺勿滥）。
    let target_version = jmail_store::migration_target_version();
    if schema_version > target_version {
        return Err(JmailError::Config(format!(
            "备份来自更高版本的 core（备份 schema v{schema_version} > 当前支持 v{target_version}），\
             请先升级应用再恢复"
        )));
    }
    let core_version = manifest_json
        .get("core_version")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let created_at = manifest_json.get("created_at").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut counts: Vec<BackupItemCount> = Vec::new();
    if let Some(map) = manifest_json.get("counts").and_then(|v| v.as_object()) {
        for (k, v) in map {
            counts.push(BackupItemCount { table: k.clone(), count: v.as_i64().unwrap_or(0) });
        }
    }
    let manifest = BackupManifest { schema_version, core_version, created_at, counts };
    let expected_messages = manifest
        .counts
        .iter()
        .find(|c| c.table == "message")
        .map(|c| c.count);
    let manifest_for_report = manifest.clone();
    let db_entry = entries
        .iter()
        .find(|e| e.name == "jmail.db")
        .ok_or_else(|| JmailError::Config("备份包缺少 jmail.db".into()))?;

    // 1b. P1-1：**先**校验全部 blobs 条目相对路径（任一不合法 → 整包失败，
    // 且在触碰磁盘之前失败，磁盘上不会新增任何文件）。
    let mut blob_entries: Vec<(String, &Vec<u8>)> = Vec::new();
    for e in entries.iter().filter(|e| e.name.starts_with("blobs/")) {
        let rel = e.name.trim_start_matches("blobs/");
        let safe = zipstore::safe_rel_path(rel).map_err(|err| {
            JmailError::Config(format!("备份包条目路径非法（restore 已中止）: {err}"))
        })?;
        blob_entries.push((safe, &e.data));
    }

    // 1c. P1-5 预检：备份库必须能用**本机 db_key** 打开。跨端备份（Android/鸿蒙/
    // 另一台 Windows 的库）用的是对方 db_key，这里打不开 → 明确返回
    // `cross_device_unsupported`，并且**不动任何本地文件**（旧实现要等到写库
    // 换库之后才在重开步骤炸掉，还必须回滚）。
    // 相关改进：跨端互导——若本机 db_key 打不开备份库，但清单含 `cross_device`
    // （导出时用密码包裹了源端 db_key）且调用方给了密码，则解出源端 db_key，把备份库
    // `PRAGMA rekey` 成本机密钥后再走正常换库路径。密码错/缺段 → 仍按 v0.8.0 语义
    // 返回 cross_device_unsupported（本地零改动）。
    let mut db_bytes: Vec<u8> = db_entry.data.clone();
    let probe_dir = data_dir.join(format!("restore-probe-{}-{}", jmail_model::now_epoch_ms(), std::process::id()));
    std::fs::create_dir_all(&probe_dir)
        .map_err(|e| JmailError::Store(format!("创建预检目录失败: {e}")))?;
    let probe_db = probe_dir.join("jmail.db");
    let probe_ok = (|| -> bool {
        if std::fs::write(&probe_db, &db_bytes).is_err() {
            return false;
        }
        Store::open(&probe_db, db_key_hex).is_ok()
    })();
    let _ = std::fs::remove_dir_all(&probe_dir);
    if !probe_ok {
        // 相关改进：跨端互导。若清单含 `cross_device`（导出时用密码包裹了源端
        // db_key）且调用方给了密码 → 解出源端 db_key，把备份库 rekey 成本机密钥，
        // 然后按正常流程换库。密码错/缺段 → 保持 v0.8.0 语义（本地零改动）。
        let recovered: Option<String> = master_password.and_then(|pw| {
            let cd = manifest_json.get("cross_device").filter(|v| !v.is_null())?;
            (|| -> Option<String> {
                let salt_vec = hex::decode(cd.get("salt")?.as_str()?).ok()?;
                if salt_vec.len() != 16 {
                    return None;
                }
                let mut salt = [0u8; 16];
                salt.copy_from_slice(&salt_vec);
                let params = MasterPasswordParams {
                    m_cost_kib: cd.get("m_cost_kib")?.as_u64()? as u32,
                    t_cost: cd.get("t_cost")?.as_u64()? as u32,
                    p_cost: cd.get("p_cost")?.as_u64()? as u32,
                };
                let kek = jmail_crypto::derive_kek(pw, &salt, params);
                let sealed = hex::decode(cd.get("wrapped_db_key")?.as_str()?).ok()?;
                let key = jmail_crypto::aead_open(&kek, &sealed).ok()?;
                if key.len() != 32 {
                    return None;
                }
                Some(hex::encode(key))
            })()
        });
        let Some(src_key_hex) = recovered else {
            // 本地库完全未被触碰（连回滚副本都还没建）→ rolled_back = false
            return Ok(RestoreReport {
                manifest,
                blobs_restored: 0,
                messages: 0,
                rolled_back: false,
                rollback_errors: Vec::new(),
                error_code: Some(RESTORE_ERR_CROSS_DEVICE.to_string()),
                error_message: Some(
                    "备份包内的数据库不是用本机 db_key 加密的（疑似来自另一台设备/平台）；跨端互导需在导出时提供主密码、恢复时输入同一密码，本次本地库未做任何改动"
                        .to_string(),
                ),
            });
        };
        // 用源端 key 打开备份库 → rekey 到本机 key → 重新取字节（之后按同机流程换库）
        let rk_dir = data_dir.join(format!(
            "restore-rekey-{}-{}",
            jmail_model::now_epoch_ms(),
            std::process::id()
        ));
        std::fs::create_dir_all(&rk_dir)
            .map_err(|e| JmailError::Store(format!("创建 rekey 目录失败: {e}")))?;
        let rk_db = rk_dir.join("jmail.db");
        std::fs::write(&rk_db, &db_bytes)
            .map_err(|e| JmailError::Store(format!("写入 rekey 临时库失败: {e}")))?;
        let rekey_ok = (|| -> bool {
            let Ok(s) = Store::open(&rk_db, &src_key_hex) else {
                return false;
            };
            if s.rekey(db_key_hex).is_err() {
                return false;
            }
            drop(s);
            Store::open(&rk_db, db_key_hex).is_ok()
        })();
        if !rekey_ok {
            let _ = std::fs::remove_dir_all(&rk_dir);
            return Err(JmailError::Crypto(
                "跨端恢复失败：主密码不正确，或备份包已损坏（未解密出有效 db_key）".into(),
            ));
        }
        db_bytes = std::fs::read(&rk_db)
            .map_err(|e| JmailError::Store(format!("读取 rekey 后库失败: {e}")))?;
        let _ = std::fs::remove_dir_all(&rk_dir);
    }

    // 2. 回滚副本（库按一致性快照口径复制 + blobs 目录整体改名）
    let stamp = jmail_model::now_epoch_ms();
    let rollback_dir = data_dir.join(format!("rollback-{stamp}"));
    std::fs::create_dir_all(&rollback_dir)
        .map_err(|e| JmailError::Store(format!("创建回滚目录失败: {e}")))?;
    let rollback_db = rollback_dir.join("jmail.db");
    let blobs_dir = data_dir.join("blobs");
    let rollback_blobs = rollback_dir.join("blobs");
    let db_existed = db_path.exists();
    if db_existed {
        // P1-4：回滚副本与备份包**同口径**（db 锁内一致性快照），避免把半写状态
        // 存成"回滚点"。
        let src = db_path.to_path_buf();
        let dest = rollback_db.clone();
        self_snapshot(db, &src, &dest)?;
    }
    let blobs_existed = blobs_dir.exists();
    if blobs_existed {
        std::fs::rename(&blobs_dir, &rollback_blobs)
            .map_err(|e| JmailError::Store(format!("回滚副本（blobs）失败: {e}")))?;
    }

    // 3. 换库：先把活动 Store 换成内存档（释放 jmail.db 文件句柄），再落位文件
    let swap_result = (|| -> Result<RestoreReport, JmailError> {
        {
            let mut guard = db
                .lock()
                .map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            // P1-4：换库前显式 checkpoint（WAL 内容并回主库，供回滚副本/后续一致性），
            // 再关旧连接、删 WAL/SHM——残留的 -wal 属于旧库，若留着会被 SQLite 判定
            // 为「需恢复的日志」，与新落位的库文件不匹配即可能误判损坏。
            let _ = guard.checkpoint_wal_truncate();
            *guard = Store::open_memory(db_key_hex)?;
        }
        // 旧连接已关闭 → 无条件删旧库的边车文件（WAL/SHM 属于旧库）
        remove_sqlite_sidecars(db_path, false);
        std::fs::write(db_path, &db_bytes)
            .map_err(|e| JmailError::Store(format!("写回库文件失败: {e}")))?;
        // blobs 落位（保持目录结构；P1-1 已在解包阶段完成逐段校验）
        if !blobs_dir.exists() {
            std::fs::create_dir_all(&blobs_dir)
                .map_err(|e| JmailError::Store(format!("创建 blobs 目录失败: {e}")))?;
        }
        let canon_blobs = std::fs::canonicalize(&blobs_dir)
            .map_err(|e| JmailError::Store(format!("blobs 目录规范化失败: {e}")))?;
        let mut blobs_restored = 0i64;
        for (rel, data) in &blob_entries {
            let target = zipstore::join_rel(&blobs_dir, rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| JmailError::Store(format!("创建 blob 目录失败: {e}")))?;
                // 双重断言：目标父目录（解析符号链接后）必须仍在 blobs 根之下
                let canon_parent = std::fs::canonicalize(parent)
                    .map_err(|e| JmailError::Store(format!("blob 目录规范化失败: {e}")))?;
                if !canon_parent.starts_with(&canon_blobs) {
                    return Err(JmailError::Config(format!(
                        "备份包条目 {rel:?} 的目标路径逃逸出 blobs 目录（restore 已中止）"
                    )));
                }
            }
            if !target.starts_with(&canon_blobs) && !target.starts_with(&blobs_dir) {
                return Err(JmailError::Config(format!(
                    "备份包条目 {rel:?} 的目标路径逃逸出 blobs 目录（restore 已中止）"
                )));
            }
            std::fs::write(&target, data)
                .map_err(|e| JmailError::Store(format!("写回 blob 失败: {e}")))?;
            blobs_restored += 1;
        }
        // 4. 重开恢复后的库 + 条目数校验
        let reopened = Store::open(db_path, db_key_hex)?;
        let messages = reopened.backup_counts().unwrap_or_default().into_iter()
            .find(|(t, _)| t == "message")
            .map(|(_, n)| n)
            .unwrap_or(0);
        {
            let mut guard = db
                .lock()
                .map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            *guard = reopened;
        }
        if let Some(expected) = expected_messages {
            if expected != messages {
                return Err(JmailError::Store(format!(
                    "恢复校验失败：邮件条目数 {messages} ≠ 备份清单 {expected}"
                )));
            }
        }
        Ok(RestoreReport {
            manifest: manifest_for_report.clone(),
            blobs_restored,
            messages,
            rolled_back: false,
            rollback_errors: Vec::new(),
            error_code: None,
            error_message: None,
        })
    })();

    match swap_result {
        Ok(report) => {
            // 成功后清理回滚副本 + 收尾 checkpoint（恢复后的库立即处于干净 WAL 态）
            let _ = std::fs::remove_dir_all(&rollback_dir);
            {
                if let Ok(g) = db.lock() {
                    let _ = g.checkpoint_wal_truncate();
                }
            }
            // 恢复后的连接已 checkpoint 到 TRUNCATE：只清 0 长度边车（活跃 WAL 不动）
            remove_sqlite_sidecars(db_path, true);
            Ok(report)
        }
        Err(e) => {
            // P1-3：回滚——每一步的错误都要收集（旧实现 `let _ =` 全部吞掉，
            // 回滚失败时返回值仍显示"已回滚"，用户以为数据完好）。
            let mut rollback_errors: Vec<String> = Vec::new();
            let mut cleanup = |what: &str, r: std::io::Result<()>| {
                if let Err(err) = r {
                    rollback_errors.push(format!("{what}: {err}"));
                }
            };
            cleanup("清空新 blobs 目录", std::fs::remove_dir_all(&blobs_dir));
            if blobs_existed {
                cleanup("还原 blobs 目录", std::fs::rename(&rollback_blobs, &blobs_dir));
            }
            if db_existed {
                cleanup("还原库文件", std::fs::copy(&rollback_db, db_path).map(|_| ()));
            } else {
                cleanup("删除失败的新库文件", std::fs::remove_file(db_path));
            }
            // 活动库已是内存档（文件句柄已释放）→ 无条件清边车，再重开原库
            remove_sqlite_sidecars(db_path, false);
            let reopen = {
                let mut guard = db
                    .lock()
                    .map_err(|err| JmailError::Store(format!("db poisoned: {err}")))?;
                if db_existed {
                    Store::open(db_path, db_key_hex).map(|s| *guard = s)
                } else {
                    Store::open_memory(db_key_hex).map(|s| *guard = s)
                }
            };
            if let Err(err) = reopen {
                rollback_errors.push(format!("回滚重开库: {err}"));
            }
            let messages = db
                .lock()
                .ok()
                .and_then(|g| g.backup_counts().ok())
                .and_then(|c| c.into_iter().find(|(t, _)| t == "message").map(|(_, n)| n))
                .unwrap_or(0);
            if rollback_errors.is_empty() {
                // 干净回滚：库回到恢复前状态（回执如实反映）
                Ok(RestoreReport {
                    manifest,
                    blobs_restored: 0,
                    messages,
                    rolled_back: true,
                    rollback_errors,
                    error_code: None,
                    error_message: None,
                })
            } else {
                // 回滚本身失败 = **fatal**：不得以 Ok 伪装"已回滚"，上抛明确错误。
                Err(JmailError::Store(format!(
                    "恢复失败（{e}），且回滚未完全成功（{} 处）：{}\
                     ——本地库可能处于不一致状态，请从备份包/回滚目录人工恢复",
                    rollback_errors.len(),
                    rollback_errors.join("；")
                )))
            }
        }
    }
}

/// P1-5：跨端备份的明确错误码（`RestoreReport.error_code`）。
const RESTORE_ERR_CROSS_DEVICE: &str = "cross_device_unsupported";
/// 相关改进：OAuth2 访问令牌的 keystore 前缀约定。
/// 只有带此前缀的凭据才被视为"已完成浏览器授权"，`add_account` 据此拒绝手填密码。
const OAUTH2_TOKEN_PREFIX: &str = "oauth2:";

/// P1-4：db 锁内一致性快照（回滚副本用；与 `backup` 同口径）。
fn self_snapshot(db: &Arc<Mutex<Store>>, src: &Path, dest: &Path) -> Result<(), JmailError> {
    let guard = db
        .lock()
        .map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
    guard.snapshot_to(src, dest).map_err(JmailError::from)
}

/// P1-4：删除 SQLite 边车文件（`<db>-wal` / `<db>-shm`）。
///
/// `only_truncated = true` 时只删**长度为 0** 的边车（连接还活着、已 checkpoint
/// 到 TRUNCATE 的形态——此时删除是语义空操作，避免把活跃 WAL 从连接脚下抽走）；
/// `false` 时无条件删（调用点保证 db 连接已关闭：换库前/回滚重开前，旧的
/// WAL/SHM 属于旧库，若被 SQLite 当作"待恢复日志"可能误判新库损坏）。
fn remove_sqlite_sidecars(db_path: &Path, only_truncated: bool) {
    for suffix in ["-wal", "-shm"] {
        let mut p = db_path.as_os_str().to_os_string();
        p.push(suffix);
        let path = PathBuf::from(p);
        if only_truncated {
            match std::fs::metadata(&path) {
                Ok(md) if md.len() == 0 => {}
                _ => continue, // 不存在或仍非空 → 不动
            }
        }
        let _ = std::fs::remove_file(&path);
    }
}

/// 无 raw MIME 时的 RFC822 重建（导出 EML/MBOX 兜底路径）。
fn rebuild_rfc822(m: &jmail_model::Message) -> Vec<u8> {
    let to: Vec<String> = if m.recipients.trim().is_empty() {
        Vec::new()
    } else {
        m.recipients
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let built = jmail_mail::build_simple_mime(
        if m.from_text.trim().is_empty() { "unknown@local" } else { m.from_text.trim() },
        &to,
        &[],
        m.subject.as_deref().unwrap_or(""),
        &m.body_text,
    );
    built.bytes
}

/// mboxrd 转义（**字节口径**，P1-6）：行首 `From ` → `>From `（可逆，且逐层累积 `>`）。
///
/// 旧实现 `String::from_utf8_lossy` 先把整封信当成 UTF-8 文本——任意 MIME 字节
/// （PNG/PDF 附件、GBK charset 正文、base64 折行里的非 UTF-8 片段）会被替换成
/// U+FFFD，导出的 mbox 与源字节不再等价（附件静默损坏且不可逆）。
/// 本实现全程 `&[u8]`：只做「行首 4 字节等于 `From ` → 插入一个 `>`」的字节级
/// 变换，其余字节**原样透传**（首行紧随 From_ 分隔行，故从第二行起才转义）。
fn escape_mboxrd(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 16);
    let mut i = 0usize;
    let mut at_line_start = false; // 首行不转义
    while i < raw.len() {
        if at_line_start && raw[i..].starts_with(b"From ") {
            out.push(b'>');
        }
        let b = raw[i];
        out.push(b);
        i += 1;
        at_line_start = b == b'\n';
    }
    out
}

/// 导出文件名净化（去路径分隔/控制字符；空主题回落 `message-<id>`）。
fn sanitize_file_stem(subject: &str, id: i64) -> String {
    let cleaned: String = subject
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let base = if trimmed.is_empty() {
        format!("message-{id}")
    } else {
        trimmed.chars().take(80).collect::<String>()
    };
    format!("{id}-{}", base.trim())
}

/// 目标路径去重（同名追加 `-2`/`-3`…）。
fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    candidate
}

fn label_record_from(l: jmail_model::Label) -> LabelRecord {
    LabelRecord { id: l.id, account_id: l.account_id, name: l.name, color: l.color }
}

fn snooze_record_from(t: jmail_store::SnoozedThread) -> SnoozeRecord {
    SnoozeRecord {
        thread_id: t.thread_id,
        account_id: t.account_id,
        snoozed_until: t.snoozed_until,
        subject: t.subject,
        from_text: t.from_text,
        message_count: t.message_count,
        unread_count: t.unread_count,
    }
}

fn conflict_record_from(o: jmail_model::SyncOp) -> ConflictRecord {
    ConflictRecord {
        op_id: o.id,
        account_id: o.account_id,
        folder_id: o.folder_id,
        message_id: o.message_id,
        op_type: o.op_type.as_str().to_string(),
        payload_json: o.payload_json,
        attempts: o.attempts,
        created_at: o.created_at,
    }
}

fn identity_record_from(i: jmail_model::Identity) -> IdentityRecord {
    IdentityRecord {
        id: i.id,
        account_id: i.account_id,
        email: i.email,
        display_name: i.display_name,
        reply_to: i.reply_to,
        signature_html: i.signature_html,
        signature_text: i.signature_text,
        is_default: i.is_default,
    }
}

// ── 集成测试桥（非 FFI 面：不进 UniFFI/NAPI 绑定；`#[doc(hidden)]`）──────────
// 用途：测试需要触达内部辅助（规则动作执行、备份包读写）而不经网络/文件解析重写。
// 纪律：本组函数**不得**加 `#[uniffi::export]`（开发阶段① 教训：导出块成员一律进绑定）。

#[doc(hidden)]
pub fn __test_apply_rule_actions(
    s: &Store,
    account_id: i64,
    message_id: i64,
    actions: &[jmail_rules::RuleAction],
) -> Result<bool, StoreError> {
    execute_rule_actions(s, account_id, message_id, actions)
}

#[doc(hidden)]
pub fn __test_read_zip(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    zipstore::read_zip(path).map(|v| v.into_iter().map(|e| (e.name, e.data)).collect())
}

#[doc(hidden)]
pub fn __test_write_zip(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    let zipped: Vec<zipstore::ZipEntry> = entries
        .iter()
        .map(|(name, data)| zipstore::ZipEntry { name: name.clone(), data: data.clone() })
        .collect();
    zipstore::write_zip(path, &zipped)
}

// UniFFI 脚手架装配（宏模式，无 UDL；contract 名与 crate 对齐）。
uniffi::setup_scaffolding!();
// 支撑 crate（jmail-model）的元数据合并进同一绑定产物（多 crate 直通）。
jmail_model::uniffi_reexport_scaffolding!();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_version_carries_schema() {
        let v = super::api_version();
        assert!(v.contains("jmail-core"));
        assert!(v.contains("schema v1"), "实际: {v}");
    }

    // ── stats_flush Tokio runtime 修复（Android 无 Rust reactor P0）──────────

    fn stats_test_dir(tag: &str) -> String {
        let dir = std::env::temp_dir().join(format!(
            "jmail_stats_runtime_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.to_string_lossy().into_owned()
    }

    /// 开关关闭 → 直接返回 -1，不进入任何网络段（不 panic、不触网）。
    #[tokio::test]
    async fn stats_flush_disabled_returns_minus_one() {
        let dir = stats_test_dir("disabled");
        let core = JmailCore::new_ephemeral(dir.clone()).expect("core");
        core.stats_set_enabled(false);
        assert_eq!(core.stats_flush().await, -1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 退避窗口内（attempt_allowed=false）→ 返回 0，不进入任何网络段（不 panic、不触网）。
    #[tokio::test]
    async fn stats_flush_attempt_denied_returns_zero() {
        let dir = stats_test_dir("denied");
        let core = JmailCore::new_ephemeral(dir.clone()).expect("core");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let state = serde_json::json!({
            "enabled": true,
            "anonId": "0123456789abcdef0123456789abcdef",
            "lastReportMs": 0,
            "backoffMs": 3600000,
            "nextAttemptMs": now + 3600000,
            "queue": [[now, {"客户端类型": "android"}]],
        });
        std::fs::write(
            std::path::Path::new(&dir).join("stats.json"),
            state.to_string(),
        )
        .expect("write stats.json");
        assert_eq!(core.stats_flush().await, 0);
        // 队列必须原样保留（未发出任何一条、未计失败退避）
        let rep = crate::stats::StatsReporter::new(std::path::Path::new(&dir));
        assert_eq!(rep.queue_len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── 开发阶段 相关改进⑤⑥：stale 复核决策（纯函数）────────────────────────

    /// stale 判定文案变体：QQ 原文/大小写混排命中；目标夹缺失（⑪）与普通错误
    /// 不得误判（复核入口唯一性——非 stale 文案永远走原样传播）。
    #[test]
    fn r103_stale_copy_reject_text_variants() {
        assert!(is_stale_copy_reject(
            "[NONEXISTENT] Mails not exist, maybe already deleted or filtered"
        ));
        assert!(is_stale_copy_reject("NO Mails Not Exist"));
        assert!(is_stale_copy_reject("rejected: already deleted or filtered"));
        // ⑪ 目标夹缺失 ≠ stale（源件还在，语义不同）
        assert!(!is_stale_copy_reject("[NONEXISTENT] Folder not exist!"));
        assert!(!is_stale_copy_reject("NO server busy"));
        assert!(!is_stale_copy_reject(""));
    }

    /// 复核裁决：零命中 → 本地迁移收敛（None）；命中 → 真实 uid 重试（多命中
    /// 取最后一个——Message-ID 理论唯一，防御重复副本行取最新）。
    #[test]
    fn r103_stale_recovery_decide_retry_or_local() {
        assert_eq!(decide_stale_recovery(&[]), None);
        assert_eq!(decide_stale_recovery(&[42]), Some(42));
        assert_eq!(decide_stale_recovery(&[9, 42]), Some(42));
        assert_eq!(decide_stale_recovery(&[7, 3, 1]), Some(1));
    }

    #[test]
    fn schema_version_exposed() {
        assert_eq!(super::schema_version(), 1);
    }

    #[test]
    fn blob_kek_domain_separated() {
        let a = blob_kek_from_db_key(b"k1");
        let b = blob_kek_from_db_key(b"k2");
        let c = blob_kek_from_db_key(b"k1");
        assert_eq!(a, c);
        assert_ne!(a, b);
    }

    // ── 开发阶段 接线（相关改进 P1②）：规则引擎动作执行（store 级单元）──────────────

    use jmail_store::NewAccountInput;

    fn w26_store() -> (Store, i64, i64, i64) {
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).expect("mem store");
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: jmail_model::new_ulid(),
                email: "a@x.test".into(),
                cred_ref: "cr".into(),
                provider: jmail_model::Provider::Imap,
                auth_type: jmail_model::AuthType::AppPassword,
                ..Default::default()
            })
            .expect("account");
        let inbox = store.create_folder(acc, "INBOX", "INBOX", None).expect("inbox");
        let target = store.create_folder(acc, "Arch", "归档", None).expect("target");
        (store, acc, inbox, target)
    }

    fn w26_msg(s: &Store, acc: i64, folder: i64, subject: &str) -> i64 {
        static TEST_UID: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
        match s
            .insert_message(&jmail_store::NewMessage {
                uuid: jmail_model::new_ulid(),
                account_id: acc,
                folder_id: folder,
                uid: TEST_UID.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
                uidvalidity: 1,
                subject: Some(subject.into()),
                from_text: "boss@corp.com".into(),
                ..Default::default()
            })
            .expect("insert")
        {
            InsertOutcome::Inserted(id) => id,
            other => panic!("期望新插入，得到 {other:?}"),
        }
    }

    /// mark_read + move_to_folder：位集生效、迁移生效、Flags sync_op 入队。
    #[test]
    fn w26_actions_mark_read_and_move() {
        let (s, acc, inbox, target) = w26_store();
        let mid = w26_msg(&s, acc, inbox, "发票 INVOICE");
        let plan = vec![
            jmail_rules::RuleAction { kind: "mark_read".into(), param: None },
            jmail_rules::RuleAction { kind: "move_to_folder".into(), param: Some(target.to_string()) },
        ];
        assert!(execute_rule_actions(&s, acc, mid, &plan).expect("exec"));
        let m = s.get_message(mid).expect("get").expect("exists");
        assert_eq!(m.flags & jmail_model::msg_flags::SEEN, jmail_model::msg_flags::SEEN);
        assert_eq!(m.folder_id, target);
        // Flags sync_op 已入队（pending 计数 > 0）
        let pending = s.pending_sync_ops(acc, 100).expect("pending ops");
        assert!(!pending.is_empty(), "mark_read 应入 Flags sync_op");
    }

    /// delete_local：无 \Trash → DELETED 软删位回退；有 \Trash → 本地移入。
    #[test]
    fn w26_delete_local_trash_then_fallback() {
        let (s, acc, inbox, _) = w26_store();
        let mid = w26_msg(&s, acc, inbox, "广告");
        // ① 无 \Trash：DELETED 位回退（与壳侧批量删除同口径）
        assert!(execute_rule_actions(
            &s, acc, mid,
            &[jmail_rules::RuleAction { kind: "delete_local".into(), param: None }],
        )
        .expect("exec"));
        let m = s.get_message(mid).expect("get").expect("exists");
        assert_eq!(m.flags & jmail_model::msg_flags::DELETED, jmail_model::msg_flags::DELETED);
        // ② 建 \Trash 后：本地移入
        let trash = s.create_folder(acc, "Deleted", "已删除", None).expect("trash folder");
        s.set_folder_special_use(trash, Some(jmail_model::SpecialUse::Trash), Some("已删除"))
            .expect("map trash");
        let mid2 = w26_msg(&s, acc, inbox, "广告 2");
        assert!(execute_rule_actions(
            &s, acc, mid2,
            &[jmail_rules::RuleAction { kind: "delete_local".into(), param: None }],
        )
        .expect("exec"));
        let m2 = s.get_message(mid2).expect("get").expect("exists");
        assert_eq!(m2.folder_id, trash, "delete_local 应移入 \\Trash");
    }

    /// 跨账号目标夹跳过 + 非法 param 容错 + 未知动作 no-op（宁缺勿滥）。
    #[test]
    fn w26_actions_guardrails() {
        let (s, acc, inbox, target) = w26_store();
        let acc2 = s
            .insert_account(&NewAccountInput {
                uuid: jmail_model::new_ulid(),
                email: "b@x.test".into(),
                cred_ref: "cr2".into(),
                ..Default::default()
            })
            .expect("account2");
        let foreign = s.create_folder(acc2, "INBOX", "INBOX", None).expect("foreign");
        let mid = w26_msg(&s, acc, inbox, "越权防护");
        let plan = vec![
            jmail_rules::RuleAction { kind: "move_to_folder".into(), param: Some(foreign.to_string()) },
            jmail_rules::RuleAction { kind: "move_to_folder".into(), param: Some("not-a-number".into()) },
            jmail_rules::RuleAction { kind: "add_label".into(), param: Some("1".into()) },
        ];
        // 跨账号/非法 param 跳过；add_label 指向不存在或非本账号的 label id
        //（此库无 label 行）→ 同样跳过 → 无动作生效
        assert!(!execute_rule_actions(&s, acc, mid, &plan).expect("exec"));
        let m = s.get_message(mid).expect("get").expect("exists");
        assert_eq!(m.folder_id, inbox, "越权目标不得迁移");
        // 正常动作仍可执行（隔离验证同 plan 内 guardrail 不破坏后续）
        let plan_ok = vec![
            jmail_rules::RuleAction { kind: "move_to_folder".into(), param: Some(target.to_string()) },
        ];
        assert!(execute_rule_actions(&s, acc, mid, &plan_ok).expect("exec"));
    }

    /// trigger 过滤：manual-only 规则不进收信链（load_incoming_rules 过滤口径）。
    #[test]
    fn w26_incoming_trigger_filter_via_json_roundtrip() {
        let rule = jmail_model::Rule {
            id: 1,
            account_id: None,
            name: "r".into(),
            priority: 1,
            enabled: true,
            trigger: "manual".into(),
            conditions_json: serde_json::to_string(&vec![jmail_rules::RuleCondition {
                field: "from".into(),
                op: "contains".into(),
                value: Some("boss".into()),
            }])
            .unwrap(),
            actions_json: serde_json::to_string(&vec![jmail_rules::RuleAction {
                kind: "mark_read".into(),
                param: None,
            }])
            .unwrap(),
            stop_processing: false,
        };
        // 与 load_incoming_rules 同款过滤/解析逻辑（内联复刻以直接单测）
        let eligible = rule.enabled && matches!(rule.trigger.as_str(), "incoming" | "both");
        assert!(!eligible);
        let trigger_in = jmail_model::Rule { trigger: "incoming".into(), ..rule };
        assert!(trigger_in.enabled && matches!(trigger_in.trigger.as_str(), "incoming" | "both"));
        let conds: Vec<jmail_rules::RuleCondition> =
            serde_json::from_str(&trigger_in.conditions_json).expect("conds json");
        let actions: Vec<jmail_rules::RuleAction> =
            serde_json::from_str(&trigger_in.actions_json).expect("actions json");
        assert_eq!(conds[0].field, "from");
        assert_eq!(actions[0].kind, "mark_read");
    }
}

/// 相关改进：POP3 接收侧参数解析。放在 impl 之外的**自由函数**，
/// 避免被 `#[uniffi::export]` 当成 FFI 方法（返回元组不可导出）。
async fn pop3_params(this: &JmailCore, account_id: i64)
    -> Result<(jmail_protocol::pop3::Pop3Config, String, String, bool), JmailError> {
        let acc = this
            .db_call(move |s| s.get_account(account_id))
            .await?
            .ok_or_else(|| JmailError::NotFound(format!("账户 {account_id}")))?;
        let host = acc
            .pop3_host
            .clone()
            .ok_or_else(|| JmailError::Config("账户缺 pop3_host（POP3 账户需在向导填接收服务器）".into()))?;
        let port = acc
            .pop3_port
            .ok_or_else(|| JmailError::Config("账户缺 pop3_port".into()))? as u16;
        let security = acc
            .pop3_security
            .ok_or_else(|| JmailError::Config("账户缺 pop3_security".into()))?;
        let is_oauth = acc.auth_type == AuthType::OAuth2;
        if !jmail_protocol::plaintext_allowed(security, is_oauth) {
            return Err(JmailError::Config(
                "OAuth 账户禁止明文 POP3（安全策略 §8.3）".into(),
            ));
        }
        let secret = this.keystore().get(&acc.cred_ref).await.map_err(JmailError::from)?;
        let secret = String::from_utf8(secret.as_bytes().to_vec())
            .map_err(|_| JmailError::Crypto("凭据非 UTF-8".into()))?;
        // 相关改进：POP3 侧同语义——未完成 OAuth 授权时给明确错误。
        if is_oauth && secret.trim().is_empty() {
            return Err(JmailError::Config(
                "OAuth2 账户尚未完成授权：缺少 access token（POP3 侧同样需先完成授权流程）"
                    .into(),
            ));
        }
        let pcfg = jmail_protocol::pop3::Pop3Config::new(host, port, security);
        Ok((pcfg, acc.email.clone(), secret, is_oauth))
    }

// ---------------------------------------------------------------- OAuth2 FFI 面
//
// 2026-12-12：把 oauth2 模块的纯函数导出到三端。
// HTTP 发送交给平台侧（core 不带 HTTP 客户端），平台拿到 (url, body) 发出去，
// 把响应体回传给 oauth2_parse_token_response。

#[uniffi::export]
impl JmailCore {
    /// 生成 PKCE 密钥对（若平台侧想自己管理 verifier 生命周期可用这个）。
    pub fn oauth2_pkce_pair_ffi(&self) -> crate::oauth2::OAuth2Pkce {
        crate::oauth2::oauth2_pkce_pair()
    }

    /// 构建 OAuth2 授权 URL。CLIENT_ID 为空时返回明确的 Config 错误。
    pub fn oauth2_build_auth_url_ffi(
        &self,
        provider: crate::oauth2::OAuth2Provider,
        client_id: String,
        redirect_uri: String,
        scope: Option<String>,
    ) -> Result<crate::oauth2::OAuth2AuthRequest, JmailError> {
        crate::oauth2::oauth2_build_auth_url(provider, &client_id, &redirect_uri, scope.as_deref())
    }

    /// 构建 token 交换请求（平台侧负责 POST 发送）。
    pub fn oauth2_build_token_request_ffi(
        &self,
        provider: crate::oauth2::OAuth2Provider,
        client_id: String,
        client_secret: String,
        code: String,
        redirect_uri: String,
        code_verifier: String,
    ) -> Result<crate::oauth2::OAuth2TokenRequest, JmailError> {
        crate::oauth2::oauth2_build_token_request(
            provider,
            &client_id,
            &client_secret,
            &code,
            &redirect_uri,
            &code_verifier,
        )
    }

    /// 解析 token 端点响应。
    pub fn oauth2_parse_token_response_ffi(
        &self,
        json_body: String,
    ) -> Result<crate::oauth2::OAuth2TokenBundle, JmailError> {
        crate::oauth2::oauth2_parse_token_response(&json_body)
    }

    /// 从回调 URL 取 code 与 state。
    pub fn oauth2_parse_callback_ffi(
        &self,
        callback_url: String,
    ) -> Result<OAuth2CallbackParams, JmailError> {
        let (code, state) = crate::oauth2::oauth2_parse_callback(&callback_url)?;
        Ok(OAuth2CallbackParams { code, state })
    }
}

/// 回调解析结果。
#[derive(Debug, Clone, uniffi::Record)]
pub struct OAuth2CallbackParams {
    pub code: String,
    pub state: Option<String>,
}


// ---------------------------------------------------------------- VIP 激活码 FFI 面
//
// 2026-12-12：Pro 走**离线签名许可**（Ed25519），不依赖服务端。
// 2026-12-13：实现抽到 `jmail-license` crate（唯一实现，签发器与三端共用），本处只做
// keystore 读写 + 调 `crate::vip`；keystore key 由 `pro:license` 迁到 `vip:license`，
// 旧 key 保留**双读**（方案 §9.2：不做双读会让已激活用户静默掉档）。
//
// 接口稳定性（硬约束）：5 个 FFI 函数名/签名/文档注释一律不动 —— 它们参与 UniFFI
// 接口校验和，改名或改注释会让 Android/鸿蒙已发布的绑定在运行期 checksum 不匹配。

/// VIP 激活码在 keystore 里的 key（**当前唯一写入点**）。
const VIP_LICENSE_KEY: &str = "vip:license";

/// 历史 key（Pro 时代写入）。只读兼容：命中即等同已激活，**不回写**——
/// 等价于惰性迁移，下一次激活/解除自然收敛到新 key。
const PRO_LICENSE_KEY: &str = "pro:license";

#[uniffi::export(async_runtime = "tokio")]
impl JmailCore {
    /// 校验激活码（不落盘）。UI 可用来做"先验后存"。
    pub fn verify_license_ffi(&self, code: String) -> crate::vip::LicenseVerifyResult {
        crate::vip::verify_license(&code, "")
    }

    /// 激活 VIP：验签通过才写入 keystore。返回验签结果（valid=false 时未写入）。
    pub async fn activate_pro_ffi(&self, code: String) -> Result<crate::vip::LicenseVerifyResult, JmailError> {
        let r = crate::vip::verify_license(&code, "");
        if r.valid {
            self.keystore()
                .put(VIP_LICENSE_KEY, SecretVec::new(code.into_bytes()))
                .await
                .map_err(JmailError::from)?;
            // 旧 key 同步删除（不留双份状态）；不存在时 delete 返回 NotFound，忽略即可
            let _ = self.keystore().delete(PRO_LICENSE_KEY).await;
        }
        Ok(r)
    }

    /// 当前 Pro 状态（读 keystore + 验签；无码或码失效都返回 valid=false）。
    pub async fn pro_status_ffi(&self) -> crate::vip::LicenseVerifyResult {
        match self.read_license_code().await {
            Some(code) => crate::vip::verify_license(&code, ""),
            None => crate::vip::LicenseVerifyResult {
                valid: false,
                payload: None,
                message: "未激活 VIP".into(),
                expired: false,
            },
        }
    }

    /// 解除激活（存空值覆盖，等价于回到免费档）。
    pub async fn deactivate_pro_ffi(&self) -> Result<(), JmailError> {
        // 两个 key 都清：否则旧 key 命中会让「解除」后又变回已激活
        self.keystore()
            .put(VIP_LICENSE_KEY, SecretVec::new(Vec::new()))
            .await
            .map_err(JmailError::from)?;
        let _ = self.keystore().delete(PRO_LICENSE_KEY).await;
        Ok(())
    }

    /// 有效账户上限：Pro 激活后 -1（不限），否则 FREE_ACCOUNT_LIMIT。
    pub async fn effective_account_limit_ffi(&self) -> i64 {
        self.effective_account_limit().await
    }

    /// 有效**规则**上限：与账户上限同源（VIP → -1 不限），否则 01 §4.1 的免费档 10 条。
    ///
    /// 口径 = **全局（跨账户累计）**：判界用 `count_rules_all()`（相关改进 已实施，
    /// 见 `docs/方案逐条核实-20261213.md` §4.1-规则上限）。不再使用 `list_rules(account_id)`
    /// 的按账户计数——那是设置页清单口径，不是商业边界口径。
    /// 本函数与常量只做"边界判定"，**不含任何计费/激活/签发逻辑**（项目评审结论）。
    pub async fn effective_rule_limit(&self) -> i64 {
        let is_vip = self.effective_account_limit().await < 0;
        jmail_rules::effective_rule_limit(is_vip, jmail_rules::FREE_RULE_LIMIT)
    }

    /// 应用撤销清单（§11.5④）：壳侧从 `https://jmail.cn/update/revoke.json` 拉到的
    /// **原文字节**原样交入（不做任何解析/裁剪）；`now` 由 core 取当前时间，
    /// 公钥用内置产品公钥（与许可码同一信任根）。
    ///
    /// 任一闸门（schema/验签/过期/generation）不过 → `accepted=false`，本地表逐项不变；
    /// `404` / 网络失败由壳侧判（保留旧表、不调用本函数），见接口标准 §11.3。
    pub fn apply_revoke_manifest_ffi(&self, bytes: Vec<u8>) -> crate::vip::RevokeApplyResult {
        crate::vip::apply_revoke_manifest(&bytes, crate::vip::now_unix(), "")
    }

    /// 复位本地撤销表（测试/卸载/诊断；生产主路径不调用）。
    pub fn reset_revoke_table_ffi(&self) {
        crate::vip::reset_revoke_table();
    }
}

impl JmailCore {
    /// 读激活码：**先读 `vip:license`，为空再读 `pro:license`**（旧用户不掉档）。
    ///
    /// 两条都不命中即视为未激活。命中旧 key 不回写（惰性迁移，见上面常量注释）。
    async fn read_license_code(&self) -> Option<String> {
        for key in [VIP_LICENSE_KEY, PRO_LICENSE_KEY] {
            if let Ok(sv) = self.keystore().get(key).await {
                if !sv.as_bytes().is_empty() {
                    return Some(String::from_utf8_lossy(sv.as_bytes()).to_string());
                }
            }
        }
        None
    }

    /// 内部用：有效账户上限（-1 = 不限）。`public_key_b64` 为空 = 用内置产品公钥
    /// （测试注入密钥时才传非空，与 `vip::verify_license` 同口径）。
    async fn effective_account_limit_with_key(&self, public_key_b64: &str) -> i64 {
        let is_vip = match self.read_license_code().await {
            Some(code) => crate::vip::verify_license(&code, public_key_b64).valid,
            None => false,
        };
        crate::vip::account_limit(is_vip, FREE_ACCOUNT_LIMIT)
    }

    /// 内部用：有效账户上限（-1 = 不限）。
    async fn effective_account_limit(&self) -> i64 {
        self.effective_account_limit_with_key("").await
    }
}

// ---------------------------------------------------------------- VIP key 迁移单测
//
// 覆盖方案 §9.2 的 keystore 双读要求：旧 key 命中不掉档、新 key 优先、占位公钥 fail-closed。

#[cfg(test)]
mod vip_keystore_tests {
    use super::*;

    /// 造一把测试密钥 + 一张**旧前缀**签名码（模拟改名前的用户手里的码）。
    fn legacy_code() -> (String, String) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).expect("测试密钥");
        let kp = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析测试密钥");
        let pk = jmail_license::public_key_b64(&kp);
        let payload = jmail_license::LicensePayload {
            email: "legacy@example.com".into(),
            tier: "pro".into(),
            issued_at: 1_767_000_000,
            expires_at: None,
        };
        (pk, jmail_license::sign(&kp, &payload, jmail_license::PREFIX_V0))
    }

    fn temp_dir(tag: &str) -> String {
        std::env::temp_dir()
            .join(format!("jmail_vip_{}_{}", tag, std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    /// 只有旧 key `pro:license` 时仍按 VIP 计（-1）；清空后回落免费档 5。
    #[tokio::test]
    async fn legacy_pro_license_key_still_counts_then_falls_back() {
        let core = JmailCore::new_ephemeral(temp_dir("legacy_key")).expect("core");
        let (pk, code) = legacy_code();
        core.keystore()
            .put(PRO_LICENSE_KEY, SecretVec::new(code.into_bytes()))
            .await
            .expect("put legacy key");
        assert_eq!(
            core.effective_account_limit_with_key(&pk).await,
            -1,
            "旧 key 命中必须仍按 VIP 计（不掉档）"
        );
        core.keystore()
            .put(PRO_LICENSE_KEY, SecretVec::new(Vec::new()))
            .await
            .expect("clear legacy key");
        assert_eq!(
            core.effective_account_limit_with_key(&pk).await,
            FREE_ACCOUNT_LIMIT,
            "清空后应回落 5"
        );
    }

    /// 新 key 非空即优先：旧 key 里的好码不得盖过新 key 里的坏码（读序唯一）。
    #[tokio::test]
    async fn new_key_takes_precedence_over_legacy_key() {
        let core = JmailCore::new_ephemeral(temp_dir("prefer_new")).expect("core");
        let (pk, code) = legacy_code();
        core.keystore()
            .put(PRO_LICENSE_KEY, SecretVec::new(code.into_bytes()))
            .await
            .expect("put legacy key");
        core.keystore()
            .put(VIP_LICENSE_KEY, SecretVec::new(b"JMAILVIP1.bad.bad".to_vec()))
            .await
            .expect("put new key");
        assert_eq!(
            core.effective_account_limit_with_key(&pk).await,
            FREE_ACCOUNT_LIMIT,
            "新 key 非空时必须只看新 key"
        );
    }

    /// 验签不通过时必须 fail-closed（不解锁账户上限）。
    ///
    /// 2026-12-13 起内置公钥已是真实生产公钥，本用例因此**不再**走"占位公钥"分支，
    /// 而是走"码不是本产品签发（公钥不匹配）"分支 —— 二者对上限的效果相同（都回落免费档）。
    /// 占位公钥分支本身的文案断言在 `vip.rs::placeholder_key_gives_specific_hint`（显式注入占位串）。
    #[tokio::test]
    async fn foreign_code_never_unlocks() {
        let core = JmailCore::new_ephemeral(temp_dir("placeholder_key")).expect("core");
        let (_pk, code) = legacy_code();
        core.keystore()
            .put(VIP_LICENSE_KEY, SecretVec::new(code.into_bytes()))
            .await
            .expect("put new key");
        assert_eq!(
            core.effective_account_limit().await,
            FREE_ACCOUNT_LIMIT,
            "占位公钥必须 fail-closed"
        );
    }

    /// 相关改进 到期软降级即时性：**同一张码**在到期边界两侧必须各给出正确档位。
    ///
    /// 为什么这条测试能立：`effective_account_limit` 每次查询都现读 keystore + 现验签，
    /// `is_expired` 用查询时刻的 `now_unix()` 判界（`jmail-license/src/lib.rs:166`），
    /// core 内没有任何缓存——因此「到期后下一次查询」必须立刻返回免费档，无需重启。
    /// 用真实墙钟跨边界（expires_at = now+3s：两侧都离开整数秒抖动区，判界
    /// `now > exp` 在断言①时刻（<3s 内）必不成立；sleep 3.5s 后必成立）：
    /// 断言①到期前 = -1（不限）；断言②到期后 = 免费档 5。
    #[tokio::test]
    async fn expiry_boundary_flips_limit_without_restart() {
        let core = JmailCore::new_ephemeral(temp_dir("expiry_flip")).expect("core");
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).expect("测试密钥");
        let kp = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析测试密钥");
        let pk = jmail_license::public_key_b64(&kp);
        let exp = jmail_license::now_unix() + 3;
        let payload = jmail_license::LicensePayload {
            email: "expiry@example.com".into(),
            tier: "vip".into(),
            issued_at: jmail_license::now_unix(),
            expires_at: Some(exp),
        };
        let code = jmail_license::sign(&kp, &payload, jmail_license::PREFIX_V1);
        core.keystore()
            .put(VIP_LICENSE_KEY, SecretVec::new(code.clone().into_bytes()))
            .await
            .expect("put expiry code");

        // 断言①：到期时刻前 = 不限（exp = now+3，本查询必在 3s 窗口内完成）
        assert_eq!(
            core.effective_account_limit_with_key(&pk).await,
            -1,
            "到期前必须按 VIP 计（-1 不限）"
        );

        // 跨过边界：整数秒判界 `now > exp` 需 now ≥ exp+1 = t0+4；sleep 4.5s 保证越过
        std::thread::sleep(std::time::Duration::from_millis(4500));

        // 断言②：到期后立即 = 免费档 5（同一次会话内，无需重启/无需重激活）
        assert_eq!(
            core.effective_account_limit_with_key(&pk).await,
            FREE_ACCOUNT_LIMIT,
            "到期后下一次查询必须立即回落免费档（软降级实时）"
        );
    }
}
