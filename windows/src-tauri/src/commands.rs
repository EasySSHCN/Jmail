// Jmail 开发阶段：Tauri invoke handlers → jmail-api 门面（同进程直调，04 §2.1）。
// UI 层（前端 TS）零协议零 SQL（架构规范 2）：本文件是唯一桥接层。
// 开发阶段：test_connection 升为门面正规用例（IMAP/SMTP 分探 + 20s 超时），壳侧
// jmail-protocol 直连依赖撤除；list_accounts 改门面投影（accounts.json 索引撤除）；
// 新增 set_message_flags / list_thread_messages / delete_account / list_outbox /
// get_outbox_item handlers（前端跟随接入由报告标注）。
use crate::AppState;
use jmail_api::{
    AccountConfig, ComposeInput, FolderRecord, ImportEmlFile, MessageRecord, SendReceipt,
    SyncEventRecord, ThreadSummaryRecord,
};
use jmail_model::{AuthType, Provider, Security, SpecialUse};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

// ── 壳侧 DTO（serde；门面 Record 未派生 serde，镜像转换属桥接层职责）────────────

fn sec_from_db(v: &str) -> Option<Security> {
    Security::from_db(v)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AccountConfigDto {
    pub provider: String,
    pub auth_type: String,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<i64>,
    pub imap_security: Option<String>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i64>,
    pub smtp_security: Option<String>,
    /// schema v9（相关改进）：POP3 接收侧；非 POP3 账户为 None
    #[serde(default)]
    pub pop3_host: Option<String>,
    #[serde(default)]
    pub pop3_port: Option<i64>,
    #[serde(default)]
    pub pop3_security: Option<String>,
    pub sync_window_days: i64,
}

impl AccountConfigDto {
    fn into_core(self) -> Result<AccountConfig, String> {
        let provider = Provider::from_db(&self.provider)
            .ok_or_else(|| format!("provider 非法: {}", self.provider))?;
        let auth_type = AuthType::from_db(&self.auth_type)
            .ok_or_else(|| format!("auth_type 非法: {}", self.auth_type))?;
        let imap_security = self
            .imap_security
            .as_deref()
            .map(sec_from_db)
            .flatten()
            .ok_or_else(|| "imap_security 非法".to_string())?;
        let smtp_security = self
            .smtp_security
            .as_deref()
            .map(sec_from_db)
            .flatten()
            .ok_or_else(|| "smtp_security 非法".to_string())?;
        Ok(AccountConfig {
            provider,
            auth_type,
            email: self.email,
            display_name: self.display_name,
            color: self.color,
            imap_host: self.imap_host,
            imap_port: self.imap_port,
            imap_security: Some(imap_security),
            smtp_host: self.smtp_host,
            smtp_port: self.smtp_port,
            smtp_security: Some(smtp_security),
            pop3_host: self.pop3_host,
            pop3_port: self.pop3_port,
            // POP3 三列为可选（非 POP3 账户为 None）；给了值才解析，非法值报错
            pop3_security: match self.pop3_security.as_deref() {
                None | Some("") => None,
                Some(v) => Some(sec_from_db(v).ok_or_else(|| format!("pop3_security 非法: {v}"))?),
            },
            sync_window_days: self.sync_window_days,
        })
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummaryDto {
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
    /// 最新邮件附件标记（相关改进 曲别针）。
    pub has_attachments: bool,
    /// 相关改进：最新邮件总大小（解码后总字节 = 正文 + 附件）。
    pub total_size: i64,
}

fn thread_dto(t: ThreadSummaryRecord) -> ThreadSummaryDto {
    ThreadSummaryDto {
        thread_id: t.thread_id,
        account_id: t.account_id,
        last_message_id: t.last_message_id,
        subject: t.subject,
        from_text: t.from_text,
        snippet: t.snippet,
        last_at: t.last_at,
        unread_count: t.unread_count,
        message_count: t.message_count,
        is_pinned: t.is_pinned,
        is_muted: t.is_muted,
        flags: t.flags,
        has_attachments: t.has_attachments,
        total_size: t.total_size,
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: i64,
    pub account_id: i64,
    pub remote_name: String,
    pub display_name: String,
    pub special_use: Option<String>,
    pub uidvalidity: i64,
    pub last_uid: i64,
    pub is_synced: bool,
    /// 开发阶段 相关改进：父文件夹（嵌套树；null = 顶层）。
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

fn folder_dto(f: FolderRecord) -> FolderDto {
    FolderDto {
        id: f.id,
        account_id: f.account_id,
        remote_name: f.remote_name,
        display_name: f.display_name,
        special_use: f.special_use.map(|s| s.as_str().to_string()),
        uidvalidity: f.uidvalidity,
        last_uid: f.last_uid,
        is_synced: f.is_synced,
        parent_id: f.parent_id,
        is_protected: f.is_protected,
        delimiter: f.delimiter,
        is_selectable: f.is_selectable,
        is_no_inferiors: f.is_no_inferiors,
    }
}

/// 开发阶段 相关改进：邮件统计 DTO（账号聚合 + 文件夹表格行）。
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatRowDto {
    pub folder_id: i64,
    pub name: String,
    pub messages: i64,
    pub bytes: i64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatsDto {
    pub account_id: i64,
    pub total_messages: i64,
    pub total_bytes: i64,
    pub folders: Vec<FolderStatRowDto>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentDto {
    pub id: i64,
    pub filename: String,
    pub mime_type: String,
    pub size: i64,
    pub content_id: Option<String>,
    pub is_inline: bool,
}

#[derive(Serialize, Clone)]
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
    pub fetch_state: String,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub orphaned: bool,
    pub safe_html: Option<String>,
    pub risk_flags: i64,
    /// 开发阶段 相关改进③：PGP 阅读三态（core get_message 自动解密/签名核验投影）
    pub is_encrypted: bool,
    pub pgp_signature_state: Option<String>,
    pub pgp_locked: bool,
    /// 相关改进：邮件总大小（解码后总字节 = 正文 + 附件）。
    pub total_size: i64,
    pub attachments: Vec<AttachmentDto>,
}

fn message_dto(m: MessageRecord) -> MessageDto {
    MessageDto {
        id: m.id,
        account_id: m.account_id,
        folder_id: m.folder_id,
        uid: m.uid,
        message_id_header: m.message_id_header,
        subject: m.subject,
        from_text: m.from_text,
        recipients: m.recipients,
        snippet: m.snippet,
        body_text: m.body_text,
        flags: m.flags,
        has_attachments: m.has_attachments,
        fetch_state: format!("{:?}", m.fetch_state).to_lowercase(),
        sent_at: m.sent_at,
        received_at: m.received_at,
        orphaned: m.orphaned,
        safe_html: m.safe_html,
        risk_flags: m.risk_flags,
        total_size: m.total_size,
        // 开发阶段 相关改进③：PGP 阅读三字段透传（core get_message 自动解密/签名核验数据面；
        // 前端徽章 + pgp_locked 口令保护编排消费）
        is_encrypted: m.is_encrypted,
        pgp_signature_state: m.pgp_signature_state,
        pgp_locked: m.pgp_locked,
        attachments: m
            .attachments
            .into_iter()
            .map(|a| AttachmentDto {
                id: a.id,
                filename: a.filename,
                mime_type: a.mime_type,
                size: a.size,
                content_id: a.content_id,
                is_inline: a.is_inline,
            })
            .collect(),
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ComposeDto {
    pub account_id: i64,
    pub identity_id: Option<i64>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: Option<String>,
    pub body_text: String,
    /// 开发阶段 接线（相关改进 P1①）：UTC epoch ms；None = 立即发送。
    /// Some(t) 时 send_mail 只入队（process_outbox 到点投递）。
    pub scheduled_at: Option<i64>,
    /// 开发阶段：PGP 加密发送（RFC 3156 分流）；旧前端不传时缺省 false（serde default 容忍）。
    #[serde(default)]
    pub encrypt: bool,
    /// 相关改进：HTML 正文（旧前端不传 = null = 纯文本发送，字节口径不变）。
    #[serde(default)]
    pub body_html: Option<String>,
}

impl ComposeDto {
    fn into_core(self) -> ComposeInput {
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

/// 外发附件入参（相关改进）：前端 rfd 选文件后读字节 b64 传入；
/// core 门面 send_mail_with_attachments 解码并 multipart/mixed 编码。
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentIn {
    pub filename: String,
    pub mime_type: String,
    pub data_b64: String,
}

impl AttachmentIn {
    fn into_core(self) -> jmail_api::MailAttachment {
        jmail_api::MailAttachment {
            filename: self.filename,
            mime_type: self.mime_type,
            data_b64: self.data_b64,
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SendReceiptDto {
    pub outbox_id: i64,
    pub state: String,
    pub message_row_id: i64,
    pub detail: String,
}

impl From<SendReceipt> for SendReceiptDto {
    fn from(r: SendReceipt) -> Self {
        SendReceiptDto {
            outbox_id: r.outbox_id,
            state: r.state,
            message_row_id: r.message_row_id,
            detail: r.detail,
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SyncEventDto {
    pub account_id: i64,
    pub kind: String,
    pub folder: Option<String>,
    pub detail: String,
}

impl From<SyncEventRecord> for SyncEventDto {
    fn from(e: SyncEventRecord) -> Self {
        SyncEventDto {
            account_id: e.account_id,
            kind: e.kind,
            folder: e.folder,
            detail: e.detail,
        }
    }
}

/// 同步进度事件桥：门面回调 → Tauri event `sync-event`（开发阶段 门面为完成后回放，实时转发见报告 §开发阶段 建议）。
struct EventBridge {
    app: AppHandle,
}

impl jmail_api::SyncProgressCallback for EventBridge {
    fn on_event(&self, event: SyncEventRecord) {
        let dto: SyncEventDto = event.into();
        let _ = self.app.emit("sync-event", &dto);
    }
}

/// 相关改进：事件桥 + 本次同步「新到达 rowid」收集。
/// 契约数据源 = core jmail-sync engine.rs `emit_new_message` 的 detail
/// 「新邮件落库 #{message_id}」（逐封新邮件事件；IDLE 汇总型 message_id=None
/// 不携带，不经此通道）。解析失败仅丢该条 id，不影响事件转发。
struct CollectingBridge {
    app: AppHandle,
    ids: Arc<Mutex<Vec<i64>>>,
}

impl jmail_api::SyncProgressCallback for CollectingBridge {
    fn on_event(&self, event: SyncEventRecord) {
        if let Some(mid) = parse_new_mail_rowid(&event.detail) {
            if let Ok(mut v) = self.ids.lock() {
                v.push(mid);
            }
        }
        let dto: SyncEventDto = event.into();
        let _ = self.app.emit("sync-event", &dto);
    }
}

/// 解析「新邮件落库 #N」为落库 rowid；其余 detail 恒 None。
fn parse_new_mail_rowid(detail: &str) -> Option<i64> {
    const PREFIX: &str = "新邮件落库 #";
    let rest = detail.trim().strip_prefix(PREFIX)?;
    let n: i64 = rest.trim().parse().ok()?;
    if n > 0 {
        Some(n)
    } else {
        None
    }
}

// ── 壳侧账户索引（开发阶段 撤除：门面已有 list_accounts 投影，数据真源唯一化 core DB）──
// （AccountIndexEntry 结构随 accounts.json 一并退役；向后兼容读取已无必要——
//  老索引文件不再被读取，也不删除用户磁盘文件，留待清理任务处理。）

// ── 应用信息 ─────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub data_dir: String,
    pub portable: bool,
    /// 数据根模式（相关改进）：portable | explicit | fallback。
    pub data_mode: String,
    /// %APPDATA% → 便携目录迁移来源（null = 未迁移）。
    pub migrated_from: Option<String>,
    /// 判定/迁移附注（状态栏提示）。
    pub data_note: Option<String>,
    pub keystore_kind: String,
    pub api_version: String,
    pub schema_version: i64,
}

#[tauri::command]
pub async fn app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    let keystore_kind = state.core()?.keystore_kind().await;
    Ok(AppInfo {
        data_dir: state.data_dir.to_string_lossy().to_string(),
        portable: state.portable,
        data_mode: state.data_mode.clone(),
        migrated_from: state
            .migrated_from
            .as_ref()
            .map(|p| p.to_string_lossy().to_string()),
        data_note: state.data_note.clone(),
        keystore_kind,
        api_version: jmail_api::api_version(),
        schema_version: jmail_api::schema_version(),
    })
}

// list_accounts（开发阶段 门面投影版）见上方「账户」区。

// ── UI 配置（相关改进：工具栏自定义；持久化 data\ui-config.json，随数据根便携）──

#[tauri::command]
pub async fn ui_config_get(state: State<'_, AppState>) -> Result<String, String> {
    let path = state.data_dir.join("ui-config.json");
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(s),
        Err(_) => Ok("null".to_string()), // 无配置 → 前端用默认集
    }
}

#[tauri::command]
pub async fn ui_config_set(state: State<'_, AppState>, json: String) -> Result<(), String> {
    let dir = &state.data_dir;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("ui-config.json");
    let tmp = dir.join("ui-config.json.tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

// ── 2026-12-17 项目负责人：主窗关闭行为对话框选择落地 ────────────────────────────────

/// 关闭对话框选「最小化到托盘」：偏好由前端 store 落盘后调用，这里保存窗口
/// 状态并隐藏主窗（托盘/后台保持）。
#[tauri::command]
pub fn minimize_main_to_tray(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    crate::minimize_main_to_tray(&app, &state.data_dir)
}

/// 关闭对话框选「完全关闭（托盘也退出）」：复用唯一退出入口 quit_app
/// （内部先落盘窗口状态 → app.exit(0) → 5s 兜底看门狗）。
#[tauri::command]
pub fn quit_from_close_dialog(app: AppHandle) {
    crate::quit_app(&app);
}

/// 2026-12-17 项目负责人：新邮件通知点击聚焦主窗（show + unminimize + set_focus + 前台加固）。
/// 前端 core:window:default 不含 allow-show/allow-unminimize/allow-set-focus，
/// 与托盘「显示主窗口」共用 crate::show_main_window（壳侧唯一实现）。
/// 相关改进：boot-log 打点 focus_main_window（测试通道 可据此判定命令是否真被调用；
/// 加固闭包另落 focus_main_window_forced / _failed）。
#[tauri::command]
pub fn focus_main_window(app: AppHandle, state: State<'_, AppState>) {
    boot_log(&state.data_dir, "focus_main_window");
    crate::show_main_window(&app);
}

// ── 代理（开发阶段 相关改进：网络 Tab 三按钮数据面；持久化 data\proxy.json
//    归门面——本区只做壳侧桥接，与 conn_test 同构）──────────────────────────────

#[tauri::command]
pub async fn proxy_config_get(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.core()?.proxy_config_get().await)
}

#[tauri::command]
pub async fn proxy_config_set(
    state: State<'_, AppState>,
    mode: String,
    kind: String,
    host: String,
    port: i64,
    username: Option<String>,
    password: Option<String>,
) -> Result<String, String> {
    let port = u16::try_from(port).map_err(|_| "端口越界（0~65535）".to_string())?;
    state
        .core()?
        .proxy_config_set(mode, kind, host, port, username, password)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn proxy_status(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.core()?.proxy_status().await)
}

#[tauri::command]
pub async fn proxy_config_test(state: State<'_, AppState>) -> Result<String, String> {
    state.core()?.proxy_config_test().await.map_err(|e| e.to_string())
}

// ── 账户（开发阶段：门面 list_accounts 投影，accounts.json 展示索引撤除）────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    pub id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub provider: String,
    pub auth_type: String,
    pub is_enabled: bool,
}

#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<AccountDto>, String> {
    let accs = state.core()?.list_accounts().await.map_err(|e| e.to_string())?;
    Ok(accs
        .into_iter()
        .map(|a| AccountDto {
            id: a.id,
            email: a.email,
            display_name: a.display_name,
            color: a.color,
            provider: a.provider.as_str().to_string(),
            auth_type: a.auth_type.as_str().to_string(),
            is_enabled: a.is_enabled,
        })
        .collect())
}

// ── 测试连接（开发阶段：直调门面正规用例；handler 名与 DTO 形状与 开发阶段 保持一致）─────

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnTestInput {
    pub imap_host: String,
    pub imap_port: i64,
    pub smtp_host: String,
    pub smtp_port: i64,
    pub security: String,
    pub email: String,
    pub secret: String,
    pub auth_type: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnTestResult {
    pub imap_ok: bool,
    pub smtp_ok: bool,
    pub imap_detail: String,
    pub smtp_detail: String,
}

#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    input: ConnTestInput,
) -> Result<ConnTestResult, String> {
    let sec = sec_from_db(&input.security).ok_or_else(|| "security 非法".to_string())?;
    let auth_type =
        AuthType::from_db(&input.auth_type).ok_or_else(|| format!("auth_type 非法: {}", input.auth_type))?;
    let cfg = AccountConfig {
        provider: Provider::Imap,
        auth_type,
        email: input.email,
        display_name: None,
        color: None,
        imap_host: Some(input.imap_host),
        imap_port: Some(input.imap_port),
        imap_security: Some(sec),
        smtp_host: Some(input.smtp_host),
        smtp_port: Some(input.smtp_port),
        smtp_security: Some(sec),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    };
    let r = state
        .core()?
        .test_connection(cfg, input.secret)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ConnTestResult {
        imap_ok: r.imap_ok,
        smtp_ok: r.smtp_ok,
        imap_detail: r.imap_detail,
        smtp_detail: r.smtp_detail,
    })
}

// ── 账户 / 同步 ──────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn add_account(
    state: State<'_, AppState>,
    cfg: AccountConfigDto,
    secret: String,
) -> Result<i64, String> {
    // 开发阶段：免费 5 账户上限已在门面权威校验（超限返回 Config 错误文案）；
    // accounts.json 展示索引撤除——前端列表直取 list_accounts（门面投影）。
    state
        .core()?
        .add_account(cfg.into_core()?, secret)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_account(
    state: State<'_, AppState>,
    app: AppHandle,
    account_id: i64,
) -> Result<SyncReportDto, String> {
    let bridge = Box::new(EventBridge { app });
    let core = state.core()?;
    let report = core
        .sync_account(account_id, bridge)
        .await
        .map_err(|e| e.to_string())?;
    // 开发阶段-1：sync 收尾自动投递到点 outbox 项（定时发送到点触发链——收取完成即投递，
    // 不依赖前端在线）。失败静默：投递错误在 outbox 页可见，retry 链兜底，不上抛阻断 sync 返回值。
    let _ = core.process_outbox(account_id, 20).await;
    Ok(SyncReportDto {
        pulled_new: report.pulled_new,
        flags_updated: report.flags_updated,
        orphaned: report.orphaned,
    })
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SyncReportDto {
    pub pulled_new: i64,
    pub flags_updated: i64,
    pub orphaned: i64,
}

#[tauri::command]
pub async fn list_folders(
    state: State<'_, AppState>,
    account_id: i64,
) -> Result<Vec<FolderDto>, String> {
    let folders = state
        .core()?
        .list_folders(account_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(folders.into_iter().map(folder_dto).collect())
}

/// 开发阶段①：各文件夹未读数投影（JSON 直通；Sidebar 文件夹徽章数据面）。
#[tauri::command]
pub async fn folder_unread_counts(
    state: State<'_, AppState>,
    account_id: i64,
) -> Result<String, String> {
    state
        .core()?
        .folder_unread_counts_json(account_id)
        .await
        .map_err(|e| e.to_string())
}

// ── 开发阶段 相关改进：文件夹右键菜单后端（CRUD/已读/统计/导入/映射）─────

/// 新建文件夹（远端 CREATE 先行 → 本地落库；返回新文件夹 DTO）。
#[tauri::command]
pub async fn create_folder(
    state: State<'_, AppState>,
    account_id: i64,
    parent_folder_id: Option<i64>,
    display_name: String,
) -> Result<FolderDto, String> {
    let f = state
        .core()?
        .create_folder(account_id, parent_folder_id, &display_name)
        .await
        .map_err(|e| e.to_string())?;
    Ok(folder_dto(f))
}

/// 重命名（保护夹只改显示名；远端 RENAME 先行）。
#[tauri::command]
pub async fn rename_folder(
    state: State<'_, AppState>,
    folder_id: i64,
    display_name: String,
) -> Result<(), String> {
    state
        .core()?
        .rename_folder(folder_id, &display_name)
        .await
        .map_err(|e| e.to_string())
}

/// 删除文件夹（远端 DELETE 先行 → 本地级联；保护夹拒绝；返回删除的子树 id）。
#[tauri::command]
pub async fn delete_folder(
    state: State<'_, AppState>,
    folder_id: i64,
) -> Result<Vec<i64>, String> {
    state
        .core()?
        .delete_folder(folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// 文件夹全部已读（本地批量 SEEN + 逐封 sync_op；返回受影响行数）。
#[tauri::command]
pub async fn mark_folder_read(
    state: State<'_, AppState>,
    folder_id: i64,
) -> Result<i64, String> {
    let r = state
        .core()?
        .mark_folder_read(folder_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.affected)
}

/// 邮件统计（账号总数/库内字节 + 各文件夹表格）。
#[tauri::command]
pub async fn folder_stats(
    state: State<'_, AppState>,
    account_id: i64,
) -> Result<FolderStatsDto, String> {
    let s = state
        .core()?
        .folder_stats(account_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(FolderStatsDto {
        account_id: s.account_id,
        total_messages: s.total_messages,
        total_bytes: s.total_bytes,
        folders: s
            .folders
            .into_iter()
            .map(|r| FolderStatRowDto {
                folder_id: r.folder_id,
                name: r.name,
                messages: r.messages,
                bytes: r.bytes,
            })
            .collect(),
    })
}

/// 导入 .eml 文件（本地 INBOX 入库 + APPEND sync_op；返回 (成功数, 失败名)）。
#[tauri::command]
pub async fn import_emls(
    state: State<'_, AppState>,
    account_id: i64,
    files: Vec<ImportEmlFileDto>,
) -> Result<ImportResultDto, String> {
    use base64::Engine as _;
    let mut decoded = Vec::new();
    for f in files {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(f.raw_b64.as_bytes())
            .map_err(|e| format!("base64 解码失败（{name}）: {e}", name = f.name))?;
        decoded.push(ImportEmlFile { name: f.name, raw });
    }
    let r = state
        .core()?
        .import_emls(account_id, decoded)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ImportResultDto { imported: r.imported, failed: r.failed })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportEmlFileDto {
    pub name: String,
    /// 原始字节经 base64 传输（前端 FileReader 读后编码）。
    pub raw_b64: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultDto {
    pub imported: u32,
    pub failed: Vec<String>,
}

/// special_use 映射编辑（folder.special_use 列；None = 清除绑定）。
#[tauri::command]
pub async fn set_folder_mapping(
    state: State<'_, AppState>,
    folder_id: i64,
    special_use: Option<String>,
    display_name: Option<String>,
) -> Result<(), String> {
    let su = special_use.as_deref().and_then(SpecialUse::from_db);
    state
        .core()?
        .set_folder_mapping(folder_id, su, display_name)
        .await
        .map_err(|e| e.to_string())
}

/// 开发阶段 相关改进：.eml 文件多选对话框（读文件 + base64——前端零 fs 权限，规范 2）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmlFileDto {
    pub name: String,
    pub raw_b64: String,
}

/// 开发阶段 相关改进：主窗就绪（前端 init 完成）——关 splash + show 主窗。
/// 开发阶段 相关改进②：boot-log 打点（main_window_ready = show 前最后一步；
/// 与前端 main_ready 打点构成开窗时延闭环）。
#[tauri::command]
pub async fn main_window_ready(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    boot_log(&state.data_dir, "main_window_ready");
    let _ = app.emit("boot-stage", "main_window_ready");
    // 相关改进：主窗首绘就绪标记——第二实例到来时可安全 show/focus 主窗
    // （未就绪前唤醒只前置 splash/unlock，防 开发阶段 实证的 WebView2 pre-paint 白屏）。
    crate::MAIN_READY.store(true, std::sync::atomic::Ordering::Release);
    if let Some(w) = app.get_webview_window("splash") {
        let _ = w.close();
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    // 0.8.18 结构加固：独立 updater 流程的健康确认回执——本进程是 --upgrade-id 指定的升级实例时，
    // 在主窗就绪后读当前 exe 的 SHA256（主判据）+ PE 版本（辅助）对照 pending-upgrade.json，
    // 通过才写 data\updater\boot-ok.json；独立 updater 轮询该文件确认 boot-ok（超时自动回滚）。
    if let Some(upgrade_id) = crate::UPGRADE_ID.get() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = crate::updater::state::record_boot_ack(&state.data_dir, upgrade_id, &exe);
        }
    }
    Ok(())
}

/// 相关改进⑬：阅读窗联动事件广播（Rust Emitter::emit 全局广播——与
/// boot-stage/sync-event 同通道，跨窗投递实证可靠；JS 侧跨窗 emit 在 v2
/// target 语义下不稳，统一收口本命令）。
#[tauri::command]
pub async fn reader_emit(
    app: AppHandle,
    event: String,
    payload: serde_json::Value,
) -> Result<(), String> {
    app.emit(&event, payload).map_err(|e| format!("事件广播失败: {e}"))
}

/// 相关改进②：子窗居中于 main 主窗外框矩形几何中心（物理像素口径：outer_position/
/// outer_size 与 PhysicalPosition 同为 Physical，不混 Logical）。
/// main 窗不存在（极早生命周期：如便携模式解锁窗先于主窗创建）或几何读取失败
/// 时回退屏幕居中（原 .center() 行为），绝不 panic；monitor 边界不处理
/// （Windows 允许出屏，主窗实测在屏内）；set_position 失败静默（窗口已可用）。
pub(crate) fn center_to_parent(app: &tauri::AppHandle, child: &tauri::WebviewWindow) {
    let Some(parent) = app.get_webview_window("main") else {
        let _ = child.center();
        return;
    };
    let (Ok(parent_pos), Ok(parent_size), Ok(child_size)) = (
        parent.outer_position(),
        parent.outer_size(),
        child.outer_size(),
    ) else {
        let _ = child.center();
        return;
    };
    let x = parent_pos.x + (parent_size.width as i32 - child_size.width as i32) / 2;
    let y = parent_pos.y + (parent_size.height as i32 - child_size.height as i32) / 2;
    let _ = child.set_position(tauri::PhysicalPosition::new(x, y));
}

/// 相关改进⑬：独立阅读窗（Foxmail 式双击列表行弹窗）——单窗复用语义：
/// label 固定 "reader-win"，已开则 show+聚焦+事件换载邮件，未开则创建（尺寸由
/// 前端 localStorage 记忆经参数传入）。同 WebView2 环境（设计决策：data_directory
/// 与 main/splash/syncwin 一致）+ CDP 测试钩子一致性（同 ensure_sync_window）。
#[tauri::command]
pub async fn open_reader_window(
    app: AppHandle,
    state: State<'_, AppState>,
    message_id: i64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let data_dir = state.data_dir.clone();
    let state_portable = state.portable;
    let state_data_mode = state.data_mode.clone();
    if let Some(w) = app.get_webview_window("reader-win") {
        eprintln!("Jmail: reader-win 已存在 → 广播换载 mid={message_id}");
        let _ = w.show();
        let _ = w.set_focus();
        let _ = app.emit("reader-win-load", message_id);
        return Ok(());
    }
    eprintln!("Jmail: 创建 reader-win mid={message_id}");
    let url = format!("index.html#win=reader&mid={message_id}");
    let mut b = tauri::WebviewWindowBuilder::new(&app, "reader-win", tauri::WebviewUrl::App(url.into()))
        .title("邮件阅读")
        .inner_size(width.max(480.0), height.max(360.0))
        .min_inner_size(480.0, 360.0)
        .resizable(true)
        .visible(true)
        .data_directory(data_dir.join("webview2"));
    if let Some(args) = crate::cdp_browser_args() {
        b = b.additional_browser_args(&args);
    }
    // 相关改进②：居中于主窗外框（替代原 builder .center() 屏幕居中；
    // main 缺失时 center_to_parent 内回退屏幕居中）
    let win = b.build().map_err(|e| format!("阅读窗创建失败: {e}"))?;
    center_to_parent(&app, &win);
    Ok(())
}

/// 开发阶段 相关改进：进度子窗（复用前端栈；存在则 show 复用，否则创建）。
/// 开发阶段：统一 `data_directory`（设计决策 修复：与 splash/main 同一 WebView2 环境，
/// 原缺失导致独立浏览器进程 + %LOCALAPPDATA% 用户目录泄漏）。
fn ensure_sync_window(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("syncwin") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let data_dir = app
        .try_state::<AppState>()
        .map(|s| s.data_dir.clone())
        .ok_or_else(|| "内部状态未初始化".to_string())?;
    let mut b = tauri::WebviewWindowBuilder::new(
        app,
        "syncwin",
        tauri::WebviewUrl::App("sync-progress.html".into()),
    )
    .title("收取邮件")
    .inner_size(420.0, 240.0)
    .decorations(false)
    .resizable(false)
    .visible(true)
    .data_directory(data_dir.join("webview2"));
    // 开发阶段：JMAIL_CDP_PORT 测试钩子（同进程 WebView2 环境参数必须一致）
    if let Some(args) = crate::cdp_browser_args() {
        b = b.additional_browser_args(&args);
    }
    // 相关改进②：居中于主窗外框（替代原 builder .center() 屏幕居中；
    // main 缺失时 center_to_parent 内回退屏幕居中）
    let win = b.build().map_err(|e| format!("进度子窗创建失败: {e}"))?;
    center_to_parent(app, &win);
    Ok(())
}

/// 开发阶段 相关改进：收取全部/单账号顺序编排——list_accounts 顺序逐账号
/// sync_account（前一完成再下一个）；每账号状态经 `sync-all-state` 事件推送
/// （主窗 + 进度子窗同频道收听）。取消 = cancel_sync 命令（真取消 core 链）。
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SyncAllState {
    pub account_id: i64,
    pub email: String,
    pub index: i64,
    pub total: i64,
    pub state: String, // running | done | cancelled | failed | all_done
    pub pulled_new: i64,
    pub detail: String,
    /// 相关改进：done 态 = 本账号本轮到达的 message rowid 集合（其余态恒空）
    pub new_mail_ids: Vec<i64>,
}

#[tauri::command]
pub async fn sync_all_sequential(
    app: AppHandle,
    state: State<'_, AppState>,
    account_ids: Vec<i64>,
) -> Result<(), String> {
    ensure_sync_window(&app)?;
    let emails: std::collections::HashMap<i64, String> = state
        .core()?
        .list_accounts()
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|a| (a.id, a.email))
        .collect();
    let total = account_ids.len() as i64;
    // F8（相关改进⑫）：失败聚合——收取路径的代理/网络错误必须以用户可见形式浮出。
    // 实证（C2 线死代理 127.0.0.1:1）：core 正确 Err 并发 failed 事件，但本命令
    // 恒返 Ok(()) 且收尾 all_done 照发——进度窗 failed 展示毫秒级被「任务成功
    // 完成」覆盖、主窗状态条假「收取完成」，错误全程不可见。改为聚合失败：
    // all_done.detail 携带摘要 + 存在失败时命令上抛 Err（前端 catch → showError）。
    let mut failed: Vec<String> = Vec::new();
    for (i, acc_id) in account_ids.iter().enumerate() {
        let email = emails.get(acc_id).cloned().unwrap_or_default();
        let _ = app.emit(
            "sync-all-state",
            SyncAllState {
                account_id: *acc_id,
                email: email.clone(),
                index: i as i64,
                total,
                state: "running".into(),
                pulled_new: 0,
                detail: String::new(),
                new_mail_ids: Vec::new(),
            },
        );
        let ids = Arc::new(Mutex::new(Vec::<i64>::new()));
        let bridge = Box::new(CollectingBridge {
            app: app.clone(),
            ids: Arc::clone(&ids),
        });
        let core = state.core()?;
        match core.sync_account(*acc_id, bridge).await {
            Ok(rep) => {
                // 开发阶段-1：每账户 sync 收尾自动投递到点 outbox 项（定时发送触发链；失败静默）。
                let _ = core.process_outbox(*acc_id, 20).await;
                // 区分取消（Cancelled 事件已由回调链推送；此处查旗标已注销——
                // 取消即无旗标 → is_syncing false 且 engine 发过 Cancelled。
                // 编排以 pulled + 事件流协作为准：done 态拉取数照报。
                // 相关改进：done 事件携带本轮到达 rowid 集合（去重，保序）。
                let new_mail_ids = ids
                    .lock()
                    .map(|mut v| {
                        v.sort_unstable();
                        v.dedup();
                        v.clone()
                    })
                    .unwrap_or_default();
                let _ = app.emit(
                    "sync-all-state",
                    SyncAllState {
                        account_id: *acc_id,
                        email,
                        index: i as i64,
                        total,
                        state: "done".into(),
                        pulled_new: rep.pulled_new,
                        detail: String::new(),
                        new_mail_ids,
                    },
                );
            }
            Err(e) => {
                let msg = e.to_string();
                let label = if email.is_empty() {
                    format!("账号 {}", acc_id)
                } else {
                    email.clone()
                };
                failed.push(format!("{label}：{msg}"));
                let _ = app.emit(
                    "sync-all-state",
                    SyncAllState {
                        account_id: *acc_id,
                        email,
                        index: i as i64,
                        total,
                        state: "failed".into(),
                        pulled_new: 0,
                        detail: msg,
                        new_mail_ids: Vec::new(),
                    },
                );
            }
        }
    }
    // F8：收尾终态——失败摘要随 all_done 推送（进度窗数据面可消费）；存在失败
    // 时命令上抛 Err，前端 catch 走 showError（状态条错误文案同款机制），
    // 杜绝「0 新邮件」式假成功收尾。
    let fail_summary = if failed.is_empty() {
        String::new()
    } else {
        format!("{} 个账号收取失败：{}", failed.len(), failed.join("；"))
    };
    let _ = app.emit(
        "sync-all-state",
        SyncAllState {
            account_id: 0,
            email: String::new(),
            index: total,
            total,
            state: "all_done".into(),
            pulled_new: 0,
            detail: fail_summary.clone(),
            new_mail_ids: Vec::new(),
        },
    );
    if failed.is_empty() {
        Ok(())
    } else {
        Err(fail_summary)
    }
}

/// 开发阶段 相关改进：取消当前账号同步（core cancel_sync → 安全终止保留已拉取数据）。
/// 开发阶段 起走延迟 core 访问（解锁前明确报错），返回值改 Result 包裹。
#[tauri::command]
pub fn cancel_sync_cmd(state: State<'_, AppState>, account_id: i64) -> Result<bool, String> {
    Ok(state.core()?.cancel_sync(account_id))
}

// ── 匿名设备统计（相关改进 · 0.8.22）：core stats 原语直通 + 启动事件接线 ──
// 规范（项目工程规范 §3.2）：网络/加密/退避/离线排队全在 core stats.rs；本层零协议。
// fail-silent：开关关闭时 core 清空队列且零外发；任何失败只影响返回值。

#[tauri::command]
pub fn stats_enabled_cmd(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.core()?.stats_enabled())
}

#[tauri::command]
pub fn stats_set_enabled_cmd(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.core()?.stats_set_enabled(enabled);
    Ok(())
}

/// 启动事件记录（main.rs setup 内 core 就绪后调用；与 Android StatsReport / 鸿蒙
/// StatsReport 同构）：白名单字段 + 异步 flush（12h 去抖/退避在 core 内，fail-silent）。
/// 启动次数/首次上报持久化 `data_dir\stats-boot.json`（与 core stats.json 分离）。
/// 关闭态（stats_enabled=false）不计数、不外发——与 Android/Harmony 口径一致。
pub fn boot_stats_record(core: &Arc<jmail_api::JmailCore>, data_dir: &std::path::Path, version: &str) {
    // 关闭态：不记事件（与 Android/Harmony「enabled=false 直接 return」同构）
    if !core.stats_enabled() {
        return;
    }
    let boot_path = data_dir.join("stats-boot.json");
    let mut launches: i64 = 1;
    let mut first_seen = String::new();
    if let Ok(s) = std::fs::read_to_string(&boot_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            launches = v["launches"].as_i64().unwrap_or(0) + 1;
            first_seen = v["firstSeen"].as_str().unwrap_or("").to_string();
        }
    }
    if first_seen.is_empty() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // 首次上报格式 yyyy-MM-dd（与 Android/Harmony 接线一致；秒级时间戳换本地日期）
        let days = (now / 86_400) as i64;
        let mut y = 1970i64;
        let mut rem = days;
        loop {
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let len = if leap { 366 } else { 365 };
            if rem < len { break; }
            rem -= len;
            y += 1;
        }
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let ml = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut m = 0usize;
        while rem >= ml[m] { rem -= ml[m]; m += 1; }
        first_seen = format!("{y}-{:02}-{:02}", m + 1, rem + 1);
    }
    let _ = std::fs::write(
        &boot_path,
        serde_json::json!({ "launches": launches, "firstSeen": first_seen }).to_string(),
    );
    // 系统语言代码：复用 boot_fail 系统语言探测（zh / zh-TW / en，托盘同口径）
    let lang = crate::boot_fail::detect_lang();
    let fields = vec![
        "客户端类型".to_string(),
        "windows".to_string(),
        "软件版本".to_string(),
        version.to_string(),
        "系统架构".to_string(),
        std::env::consts::ARCH.to_string(),
        "系统语言代码".to_string(),
        lang.to_string(),
        "启动次数".to_string(),
        launches.to_string(),
        "首次上报".to_string(),
        first_seen,
    ];
    let _ = core.stats_report_event(fields);
    let flush_core = core.clone();
    tauri::async_runtime::spawn(async move {
        let _ = flush_core.stats_flush().await; // fail-silent
    });
}

/// 开发阶段 相关改进：转移邮件（远端 UID COPY + 源 \Deleted+CLOSE 先行 → 本地迁移）。
#[tauri::command]
pub async fn move_message(
    state: State<'_, AppState>,
    message_id: i64,
    target_folder_id: i64,
) -> Result<(), String> {
    state
        .core()?
        .move_message(message_id, target_folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// Windows 0.8.21（相关改进）：批量转移邮件到目标文件夹（单次 IPC；
/// 已同步目标夹按源夹分组共享一次 IMAP 连接，未同步目标夹本地先行入 sync_op）。
#[tauri::command]
pub async fn move_messages(
    state: State<'_, AppState>,
    message_ids: Vec<i64>,
    target_folder_id: i64,
) -> Result<jmail_api::MoveBatchResult, String> {
    state
        .core()?
        .move_messages_batch(message_ids, target_folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// 开发阶段 相关改进：复制邮件到目标文件夹（远端 COPY 不删源 + 本地目标夹副本行）。
#[tauri::command]
pub async fn copy_message(
    state: State<'_, AppState>,
    message_id: i64,
    target_folder_id: i64,
) -> Result<(), String> {
    state
        .core()?
        .copy_message(message_id, target_folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// 相关改进（Windows 专用新路径；非 UniFFI）：同账号移动——本地先行。
/// 同步完成本地迁移并立即返回；后台 IMAP 失败时经 Tauri 事件
/// `win-move-async-result` 推送具体错误（服务器原文）+ 已自动移回提示。
/// 成功静默（不发事件）。既有 `move_message`/`move_messages` 语义保持不变。
#[tauri::command]
pub async fn move_messages_local_first(
    app: AppHandle,
    state: State<'_, AppState>,
    message_ids: Vec<i64>,
    target_folder_id: i64,
    request_id: Option<String>,
) -> Result<jmail_api::WinMoveAccepted, String> {
    let core = state.core()?;
    let app_handle = app.clone();
    let cb: jmail_api::WinMoveEventCallback = std::sync::Arc::new(
        move |ev: jmail_api::WinMoveAsyncEvent| {
            let _ = app_handle.emit("win-move-async-result", &ev);
        },
    );
    core.win_move_messages_local_first(message_ids, target_folder_id, request_id, cb)
        .map_err(|e| e.to_string())
}

/// 相关改进 状态查询：按 batchId 读取异步移动最终状态（JSON；无记录 → null）。
#[tauri::command]
pub async fn move_messages_local_first_status(
    state: State<'_, AppState>,
    batch_id: String,
) -> Result<Option<serde_json::Value>, String> {
    state
        .core()?
        .win_async_move_status(&batch_id)
        .map_err(|e| e.to_string())
}

/// 相关改进（Windows 专用；非 UniFFI）：跨账号拖拽复制到目标 IMAP 账号文件夹。
/// 目标账号为 POP3（或非 IMAP）/OAuth2 时返回 Err（含原因）；批量逐项结果
/// （copied / skipped / failed）。源账号原邮件保留不动；同账号拖拽仍走移动。
#[tauri::command]
pub async fn copy_messages_to_account(
    state: State<'_, AppState>,
    message_ids: Vec<i64>,
    target_folder_id: i64,
) -> Result<jmail_api::CrossAccountCopyResult, String> {
    state
        .core()?
        .win_copy_messages_cross_account(message_ids, target_folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// 开发阶段 相关改进：隐藏进度子窗（仅隐藏，后台编排继续；不取消）。
#[tauri::command]
pub fn hide_sync_window(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("syncwin") {
        let _ = w.hide();
    }
    Ok(())
}

// ── 2026-12-14 §2.1-运维-日志/诊断包（部分落实 → 补"主动打包"入口）────────
// Windows 端诊断包：把散落的日志/状态聚合成单个文本件（不打包二进制、不外发——
// 项目负责人 23:1x 测试机纪律：禁外发数据）。口径对齐 Android DiagnosticsScreen（05 §4）。
// 内容：版本/数据根形态 + updater/update.log(.1) + error-log.txt（各截尾 200KB）。
// 脱敏：邮箱与 token 长串按 §9 打码（复用 Android DiagLog.redact 口径的正则近似）。
use std::io::Write;

const MAX_SECTION_BYTES: u64 = 200 * 1024;

fn redact_line(line: &str) -> String {
    // 邮箱打码：本地部分保留前 2 字符
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('@') {
        let start = rest[..at]
            .rfind(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_' || c == '-'))
            .map(|i| i + 1)
            .unwrap_or(0);
        out.push_str(&rest[..start]);
        let local = &rest[start..at];
        if local.len() > 2 {
            out.push_str(&local[..2]);
        }
        out.push_str("***@");
        let after = &rest[at..];
        let end = after
            .find(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_' || c == '-'))
            .unwrap_or(after.len());
        out.push_str(&after[1..end]);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn append_section(out: &mut String, title: &str, path: &std::path::Path) {
    out.push_str(&format!("\n===== {} ({}) =====\n", title, path.display()));
    match std::fs::read(path) {
        Ok(bytes) => {
            let mut slice: &[u8] = &bytes;
            if bytes.len() as u64 > MAX_SECTION_BYTES {
                slice = &bytes[bytes.len() - MAX_SECTION_BYTES as usize..];
                out.push_str("[... 截断：仅保留尾部 200KB ...]\n");
            }
            let text = String::from_utf8_lossy(slice);
            for line in text.lines() {
                out.push_str(&redact_line(line));
                out.push('\n');
            }
        }
        Err(_) => out.push_str("(不存在)\n"),
    }
}

/// 生成诊断包：data_dir\diagnostics\bundle-<UTC时间戳>.txt，返回完整路径。
/// 失败上抛（用户可感知——诊断打包是显式动作，静默反而误报"已导出"）。
#[tauri::command]
pub async fn export_diagnostic_bundle(
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let data_dir = state.data_dir.clone();
    let state_portable = state.portable;
    let state_data_mode = state.data_mode.clone();
    tokio::task::spawn_blocking(move || {
        let dir = data_dir.join("diagnostics");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建诊断目录失败: {e}"))?;
        let ts = crate::updater::log::utc_iso8601_now().replace([':', '-'], "");
        let path = dir.join(format!("bundle-{ts}.txt"));

        let mut out = String::with_capacity(64 * 1024);
        out.push_str("Jmail 诊断包（本地生成，未外发；邮箱/token 已打码）\n");
        out.push_str(&format!(
            "生成时间: {}\n数据根: {}\n便携: {}\n数据模式: {}\n",
            crate::updater::log::utc_iso8601_now(),
            data_dir.display(),
            state_portable,
            state_data_mode,
        ));

        append_section(
            &mut out,
            "updater/update.log",
            &data_dir.join("updater").join("update.log"),
        );
        append_section(
            &mut out,
            "updater/update.log.1",
            &data_dir.join("updater").join("update.log.1"),
        );
        append_section(&mut out, "error-log.txt", &data_dir.join("error-log.txt"));

        let stats_text = crate::updater::log::update_stats(&data_dir)
            .map(|(a, s)| format!("{s}/{a}"))
            .unwrap_or_else(|| "暂无升级尝试".into());
        out.push_str(&format!("\n===== 更新成功率（近 500 行） =====\n{stats_text}\n"));

        std::fs::write(&path, out.as_bytes()).map_err(|e| format!("写诊断包失败: {e}"))?;
        Ok(path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("诊断任务失败: {e}"))?
}

// ── 开发阶段 相关改进：在线升级三件套后端（latest.json 拉取 + 版本比较）─────
// ── 开发阶段 设计决策：升级动线落地（updater/ 六模块；本文件为唯一桥接层）──────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfoDto {
    pub version: String,
    pub notes: String,
    pub url: String,
    /// 开发阶段：低于清单 min_version 强更线 → 升级动线不可关闭（前端隐藏「稍后/忽略」）。
    pub forced: bool,
    pub min_version: String,
}

/// 检查更新：拉 latest.json（JMAIL_UPDATE_URL 可覆盖模拟清单）→ guard.rs 语义化版本
/// 比较（修复旧字符串序 1.1.10<1.1.9 隐患）→ min_version 强更线判定。
/// 旧「跳浏览器手动下载」通道保留（验签失败回退 + 设置页手动入口）。
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<UpdateInfoDto>, String> {
    let current = app.package_info().version.to_string();
    let result = crate::updater::check(&state, &current).await?;
    // ── S11 §11.5④：撤销清单同步随更新检查触发（父级站点托管，同 latest.json 目录）──
    // 非阻塞：spawn 独立任务，404/网络失败/超时静默保留旧表（接口标准 §11.3 语义）。
    if let Ok(core) = state.core() {
        tauri::async_runtime::spawn(async move {
            let _ = sync_revoke_manifest(&core).await;
        });
    }
    Ok(result.map(|r| UpdateInfoDto {
        version: r.version,
        notes: r.notes,
        url: r.url,
        forced: r.forced,
        min_version: r.min_version,
    }))
}

// ── S11 §11.5④：撤销清单消费接线（revoke.json 拉取 → core 验签合并）────────────

/// 撤销清单唯一拉取点（父级站点托管，与 latest.json 同目录同缓存策略；S11 §11.3.1）。
pub const REVOKE_MANIFEST_URL: &str = "https://jmail.cn/update/revoke.json";
/// 拉取超时（接口标准 §11.3.1：≤5s；超时按网络失败 = 保留旧表）。
const REVOKE_FETCH_TIMEOUT_SECS: u64 = 5;

/// 拉取并应用撤销清单：200 → core 解析/验签/合并（`apply_revoke_manifest`）；
/// 404 / 网络失败 / 超时 → **保留旧表**（返回 None，静默）。
/// 返回值脱敏：只有 accepted / generation / entries / reason_code，无清单内容与码本体。
pub async fn sync_revoke_manifest(
    core: &jmail_api::JmailCore,
) -> Option<jmail_api::vip::RevokeApplyResult> {
    let body = match tokio::time::timeout(
        std::time::Duration::from_secs(REVOKE_FETCH_TIMEOUT_SECS),
        core.fetch_latest_update_json(REVOKE_MANIFEST_URL),
    )
    .await
    {
        Ok(Ok(body)) => body,
        Ok(Err(e)) => {
            // 404 / 非 200 / TLS 失败一律走这里：保留旧表，不判无效（§11.3.7 非 fail-closed）
            eprintln!("[revoke] fetch failed (kept old table): {e}");
            return None;
        }
        Err(_) => {
            eprintln!("[revoke] fetch timeout (>{}s, kept old table)", REVOKE_FETCH_TIMEOUT_SECS);
            return None;
        }
    };
    let r = jmail_api::vip::apply_revoke_manifest(body.as_bytes(), jmail_api::vip::now_unix(), "");
    eprintln!(
        "[revoke] accepted={} generation={} entries={} reason={}",
        r.accepted, r.generation, r.entries, r.reason_code
    );
    Some(r)
}

/// 手动/诊断入口（设置页与自动化判据用）：立即同步一次撤销清单。
#[tauri::command]
pub async fn sync_revoke(
    state: State<'_, AppState>,
) -> Result<Option<jmail_api::vip::RevokeApplyResult>, String> {
    let core = state.core()?;
    Ok(sync_revoke_manifest(&core).await)
}

/// 开发阶段 设计决策：完整升级动线（清单验签 → 下载 → sha256+Authenticode → rename-swap →
/// 分离重启）。进度/结果经 tauri event 推前端：update-progress{phase,percent,message}
/// / update-result{ok,phase,message,manualFallback}。Err = "PHASE|message" 供 invoke
/// Promise 复位按钮态；manualFallback=true 时前端提供跳浏览器手动下载回退。
#[tauri::command]
pub async fn perform_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let current = app.package_info().version.to_string();
    let app_for_result = app.clone();
    match crate::updater::run_update(app, &state, &current).await {
        Ok(()) => {
            // swap 已发起分离重启（新 exe --upgraded 启动）——本进程延迟退出交接，
            // 给分离进程留出启动窗口（EasySSH update_flow APP_FOR_QUIT 同款时序）。
            let a = app_for_result.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                // 相关改进：升级退出也走唯一退出入口 quit_app（先移除托盘并等待
                // Explorer 处理 NIM_DELETE 再 app.exit），避免升级后残留 ghost tray。
                crate::quit_app(&a);
            });
            Ok(())
        }
        Err(f) => {
            let _ = app_for_result.emit(
                "update-result",
                crate::updater::UpdateResultEvent {
                    ok: false,
                    phase: f.phase,
                    message: f.message.clone(),
                    manual_fallback: f.manual_fallback,
                },
            );
            Err(format!("{}|{}", f.phase, f.message))
        }
    }
}

#[tauri::command]
pub async fn pick_eml_files(window: tauri::WebviewWindow) -> Result<Vec<EmlFileDto>, String> {
    use base64::Engine as _;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // 相关改进②：原生文件对话框挂主窗 parent——Windows IFileDialog
        // 默认定位在屏幕中央（项目负责人 窗口非最大化时「弹窗在屏幕中央」真身）；
        // set_parent 后对话框锚定主窗（随主窗 BoundingRectangle 居中）。
        rfd::FileDialog::new()
            .add_filter("EML 邮件文件", &["eml"])
            .set_parent(&window)
            .pick_files()
    })
    .await
    .map_err(|e| format!("文件对话框任务失败: {e}"))?;
    let mut out = Vec::new();
    for p in picked.unwrap_or_default() {
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "import.eml".into());
        let raw = std::fs::read(&p).map_err(|e| format!("读取 {name} 失败: {e}"))?;
        out.push(EmlFileDto {
            name,
            raw_b64: base64::engine::general_purpose::STANDARD.encode(raw),
        });
    }
    Ok(out)
}

/// 撰写附件多选对话框（相关改进①）：任意文件类型多选，壳侧读取 +
/// base64（取消 = []）。单文件 ≤25MB 防御（SMTP 附件实用上限口径）。
#[tauri::command]
pub async fn pick_attachment_files(window: tauri::WebviewWindow) -> Result<Vec<EmlFileDto>, String> {
    use base64::Engine as _;
    const MAX_ATT_BYTES: u64 = 25 * 1024 * 1024;
    // 相关改进②：原生对话框挂主窗 parent（屏中定位真身修复，同 pick_eml_files）
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new().set_parent(&window).pick_files()
    })
    .await
    .map_err(|e| format!("文件对话框任务失败: {e}"))?;
    let mut out = Vec::new();
    for p in picked.unwrap_or_default() {
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "attachment.bin".into());
        let meta = std::fs::metadata(&p).map_err(|e| format!("读取 {name} 信息失败: {e}"))?;
        if meta.len() > MAX_ATT_BYTES {
            return Err(format!("附件 {name} 超过 25MB 上限，请分段压缩后添加"));
        }
        let raw = std::fs::read(&p).map_err(|e| format!("读取 {name} 失败: {e}"))?;
        out.push(EmlFileDto {
            name,
            raw_b64: base64::engine::general_purpose::STANDARD.encode(raw),
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn list_threads(
    state: State<'_, AppState>,
    account_id: i64,
    folder_id: Option<i64>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ThreadSummaryDto>, String> {
    let rows = state
        .core()?
        .list_threads(account_id, folder_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(thread_dto).collect())
}

#[tauri::command]
pub async fn list_messages(
    state: State<'_, AppState>,
    folder_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<MessageDto>, String> {
    let msgs = state
        .core()?
        .list_messages(folder_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(msgs.into_iter().map(message_dto).collect())
}

#[tauri::command]
pub async fn search_threads(
    state: State<'_, AppState>,
    query: String,
    account_id: Option<i64>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ThreadSummaryDto>, String> {
    let rows = state
        .core()?
        .search_threads(query, account_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(thread_dto).collect())
}

/// 开发阶段 相关改进：会话总数（列表分页条「共 Z 条」）。
#[tauri::command]
pub async fn list_threads_count(
    state: State<'_, AppState>,
    account_id: i64,
    folder_id: Option<i64>,
) -> Result<i64, String> {
    state
        .core()?
        .list_threads_count(account_id, folder_id)
        .await
        .map_err(|e| e.to_string())
}

/// 开发阶段 相关改进：搜索命中会话数（搜索分页条）。
#[tauri::command]
pub async fn search_threads_count(
    state: State<'_, AppState>,
    query: String,
    account_id: Option<i64>,
) -> Result<i64, String> {
    state
        .core()?
        .search_threads_count(query, account_id)
        .await
        .map_err(|e| e.to_string())
}

// ── 逐封平铺（相关改进「会话聚合开关」off 态；每封邮件独立一行）──

#[tauri::command]
pub async fn list_threads_flat(
    state: State<'_, AppState>,
    account_id: i64,
    folder_id: Option<i64>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ThreadSummaryDto>, String> {
    let rows = state
        .core()?
        .list_threads_flat(account_id, folder_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(thread_dto).collect())
}

#[tauri::command]
pub async fn list_threads_flat_count(
    state: State<'_, AppState>,
    account_id: i64,
    folder_id: Option<i64>,
) -> Result<i64, String> {
    state
        .core()?
        .list_threads_count_flat(account_id, folder_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_threads_flat(
    state: State<'_, AppState>,
    query: String,
    account_id: Option<i64>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ThreadSummaryDto>, String> {
    let rows = state
        .core()?
        .search_threads_flat(query, account_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(thread_dto).collect())
}

#[tauri::command]
pub async fn search_threads_flat_count(
    state: State<'_, AppState>,
    query: String,
    account_id: Option<i64>,
) -> Result<i64, String> {
    state
        .core()?
        .search_threads_count_flat(query, account_id)
        .await
        .map_err(|e| e.to_string())
}

// ── 阅读视图（07 §13 净化链壳侧落地：纯文本 → 转义 HTML + 链接清单，iframe sandbox 渲染）──

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 提取正文中的 http(s) 链接（去重保序；07 §13：点击一律确认后经系统浏览器打开）。
fn extract_links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let terms = ["http://", "https://"];
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &text[i..];
        // 两个 scheme 都可能出现：取最先出现者，避免 https 先于 http 时被跳过
        let Some(pos) = terms.iter().filter_map(|t| rest.find(t)).min() else {
            break;
        };
        let start = i + pos;
        let tail = &text[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || c == ')' || c == '>' || c == '"')
            .unwrap_or(tail.len());
        let url = tail[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']).to_string();
        if !url.is_empty() && !out.contains(&url) {
            out.push(url);
        }
        i = start + end.max(1);
    }
    out
}

/// 链接投影行（相关改进）：url = 真实地址；text = 锚文本（裸 URL 链接
/// text 与 url 同值）；risky = 显示文本与实际地址不一致（反钓鱼警示条）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LinkItem {
    pub url: String,
    pub text: String,
    pub risky: bool,
}

/// 从净化 HTML 提取 `<a href>` + 锚文本（保序去重；href 限 http/https/mailto
/// 由净化管线保证）。风险判定：锚文本含「域名样 token」（x.y 形态）且与 href
/// host 不一致 → risky（显示文本 www.bank.com 实际指向 evil 的经典仿冒形态）。
fn extract_link_items(safe_html: &str) -> Vec<LinkItem> {
    let mut out: Vec<LinkItem> = Vec::new();
    // 相关改进②（P0 闪退根修）：原 `to_lowercase()` 对非 ASCII 做 Unicode
    // 小写化**可改变字节长度**（İ→i̇ 等膨胀字符），lower 与 safe_html 字节索引
    // 错位 → `lower[i+1..]` 切进多字节字符中间 → panic abort（c0000409）——
    // 「点击阅读正文含膨胀字符的邮件必崩」即 项目负责人 真实环境闪退根因。
    // 改 ASCII-only 小写化：字节长度恒等、边界与原串一致，全部切片安全。
    let lower = safe_html.to_ascii_lowercase();
    let bytes = safe_html.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        // 找下一个 <a（大小写不敏感，字节级匹配 "<a " / "<a>"）
        let tag_start = if lower_bytes[i..].starts_with(b"<a ") || lower_bytes[i..].starts_with(b"<a>") {
            Some(i)
        } else {
            // 相关改进②真根修（二次）：i 停在多字节字符首字节（`</a>` 后
            // 紧跟汉字等形态）时，原 `lower[i + 1..]` 盲切进字符中间 → panic
            // abort（c0000409）——项目负责人「点击阅读闪退」实锤崩点。改从 i 起整体
            // find（i 恒为边界 → 切片恒合法；命中点 `<` 为 ASCII 自是边界）。
            lower[i..].find("<a ").map(|p| i + p)
        };
        let Some(tag) = tag_start else { break };
        let after_tag = tag + 2;
        let Some(close_gt) = lower[after_tag..].find('>') else { break };
        let open_end = after_tag + close_gt + 1;
        // href="..." / href='...'
        let open_tag = &safe_html[tag..open_end];
        let href = find_href_attr(open_tag);
        // 锚文本 = </a> 前内容（大小写不敏感找结束标签）
        let text_end = lower[open_end..].find("</a>").map(|p| open_end + p).unwrap_or(bytes.len());
        let text = html_unescape(safe_html[open_end..text_end].trim());
        i = text_end + 4;
        let Some(url) = href else { continue };
        let url = url.trim().to_string();
        if url.is_empty() || out.iter().any(|l| l.url == url) {
            continue;
        }
        let risky = is_link_text_mismatched(&text, &url);
        out.push(LinkItem { url, text, risky });
    }
    out
}

/// 开标签内抠 href 属性值（引号/无引号两形态；大小写不敏感）。
fn find_href_attr(open_tag: &str) -> Option<String> {
    // 相关改进②同雷：lower 与 open_tag 字节索引混切，ASCII 化保长度恒等
    let lower = open_tag.to_ascii_lowercase();
    // 属性边界：href 出现且前面是空白（防 name 匹配误中 data-href 等）
    let mut search_from = 0usize;
    let pos = loop {
        let p = lower[search_from..].find("href")? + search_from;
        if p == 0 || open_tag.as_bytes()[p - 1] == b' ' || open_tag.as_bytes()[p - 1] == b'\t' {
            break p;
        }
        search_from = p + 4;
    };
    let rest = &lower[pos + 4..];
    let eq = rest.find('=')?;
    // 值区间按 lower 定位、按原始切片取（保 URL 大小写）
    let val_start_in_rest = eq + 1;
    let val_skip = rest[val_start_in_rest..].len() - rest[val_start_in_rest..].trim_start().len();
    let after_raw = &open_tag[pos + 4 + val_start_in_rest + val_skip..];
    let first = after_raw.chars().next()?;
    if first == '"' || first == '\'' {
        let end = after_raw[1..].find(first).map(|p| p + 1)?;
        return Some(after_raw[1..end].to_string());
    }
    let end = after_raw.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(after_raw.len());
    Some(after_raw[..end].to_string())
}

/// HTML 实体反转义（锚文本显示用；净化输出常见的五个实体）。
fn html_unescape(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// 锚文本是否含与 href host 不一致的「域名样 token」（反钓鱼：显示文本仿冒）。
fn is_link_text_mismatched(text: &str, url: &str) -> bool {
    let host = url_host(url);
    // 文本中的域名样 token（含点、字母数字连字符、非纯数字/版本号）
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "()[]{}<>\"'，。；：！？".contains(c))
        .filter(|t| {
            let t = t.trim_matches(|c: char| c == '.' || c == '-');
            t.contains('.')
                && t.len() >= 4
                && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
                && !t.chars().all(|c| c.is_ascii_digit() || c == '.')
                && !t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)
        })
        .collect();
    let Some(host) = host else { return false };
    let host_l = host.to_lowercase();
    tokens.iter().any(|t| {
        let t = t.trim_matches(|c: char| c == '.' || c == '-').to_lowercase();
        !t.is_empty() && t != host_l && !host_l.ends_with(&t) && !t.ends_with(&host_l)
    })
}

/// URL host 抠取（http/https；宽松：到第三个 / 或端口前）。
fn url_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let end = rest.find('/').unwrap_or(rest.len());
    let hostport = &rest[..end];
    let host = hostport.rsplit_once(':').map(|(h, _)| h).unwrap_or(hostport);
    let host = host.split('@').next().unwrap_or(host);
    Some(host.to_lowercase())
}

/// 纯文本正文 → 净化 HTML（开发阶段 数据面正文只有 text/plain；HTML 邮件氨化管线留 开发阶段 `jmail-mail://`）。
/// 契约（07 §13）：无脚本、无远程引用、无 <a>（链接以清单确认制）；配合前端 sandbox iframe。
/// 相关改进：CSP 增 `script-src 'unsafe-inline'`——唯一放行的脚本是前端注入的
/// **链接点击拦截器**（preventDefault + postMessage 出确认框）；邮件自身脚本不可执行
/// （氨化剥除 + 事件属性剥除 + iframe 无 allow-same-origin 的不透明源），报告在案。
fn text_to_safe_html(text: &str) -> String {
    let mut body = String::with_capacity(text.len() + 128);
    for line in text.lines() {
        body.push_str("<p style=\"margin:0 0 8px 0;white-space:pre-wrap;\">");
        body.push_str(&escape_html(line));
        body.push_str("</p>");
    }
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'\">\
<style>body{{font-family:'Segoe UI','Microsoft YaHei',sans-serif;font-size:14px;\
margin:12px;line-height:1.6}}</style></head><body>{body}</body></html>"
    )
}

/// 给纯文本形态 HTML 的裸 URL 加链接包装（相关改进：可点样式色值由前端按 tokens
/// 注入 iframe 文档 <style>——壳侧零硬编码色值，规范 4）。
/// 开发阶段 相关改进 失效层修复（双层之一）：**无 href 化**——锚点用
/// `data-jurl` 携带真实地址、不再携带 `href`，点击**不可能产生任何默认导航**
/// （拦截器即使被 CSP 禁掉，WebView 内也永不出现「已阻止此内容」页）；
/// 拦截器活着时读 data-jurl 报确认框。壳侧 on_navigation 兜底保持不变。
fn linkify_plain_html(plain_html: &str, links: &[LinkItem]) -> String {
    let mut out = plain_html.to_string();
    for l in links {
        let esc = escape_html(&l.url);
        let styled = format!("<a data-jurl=\"{esc}\">{esc}</a>");
        if out.contains(&esc) {
            out = out.replace(&esc, &styled);
        }
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub record: MessageDto,
    /// 纯文本形态安全 HTML（相关改进 lead 细化：默认视图——HTML 邮件也先显示它）。
    pub plain_html: String,
    /// 净化 HTML（HTML 邮件才有；用户确认「仍要显示 HTML」后才使用）。
    pub safe_html: Option<String>,
    pub links: Vec<LinkItem>,
}

#[tauri::command]
pub async fn get_message(
    state: State<'_, AppState>,
    message_id: i64,
) -> Result<MessageView, String> {
    let m = state.core()?.get_message(message_id).await.map_err(|e| e.to_string())?;
    // 相关改进 返工：净化 HTML（core 已氨化 + style/script 预剥离）必须随
    // MessageView 出——开发阶段 曾硬编码 None，「显示 HTML 邮件」按钮在 HTML 邮件默认
    // 视图永不出现（验收方 截图未见按钮的根因）。此处透传，默认视图仍为 plain_html。
    let safe_html = m.safe_html.clone();
    // 链接投影（相关改进）：净化 HTML 的 <a href>（含锚文本/风险判定）优先；
    // 纯文本裸 URL（extract_links）并入去重。
    let html_links = m
        .safe_html
        .as_deref()
        .map(extract_link_items)
        .unwrap_or_default();
    let mut links = html_links;
    for url in extract_links(&m.body_text) {
        if !links.iter().any(|l| l.url == url) {
            links.push(LinkItem { url, text: String::new(), risky: false });
        }
    }
    // 相关改进（lead 细化）：默认纯文本视图——plain_html 永远给出（裸 URL 包可点样式）；
    // safe_html 仅 HTML 邮件存在（前端「显示 HTML 邮件」确认后切换）。
    let plain_html = linkify_plain_html(&text_to_safe_html(&m.body_text), &links);
    Ok(MessageView {
        record: message_dto(m),
        plain_html,
        safe_html,
        links,
    })
}

// ── 相关改进：附件下载（rfd 保存对话框 + 门面按需拉取）───────────────────

/// 保存对话框（rfd = Tauri dialog 插件底层直用；Windows IFileDialog 原生）：
/// 默认 下载 目录 + 附件文件名预填；返回用户选定的完整路径（取消 = None）。
#[tauri::command]
pub async fn attachment_save_path(
    window: tauri::WebviewWindow,
    filename: String,
) -> Result<Option<String>, String> {
    // FileDialog 需专属线程（COM STA 语义由 rfd 内部处理）；blocking 池执行
    let dir = std::env::var("USERPROFILE")
        .map(|p| std::path::PathBuf::from(p).join("Downloads"))
        .ok();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // 相关改进②：原生保存框挂主窗 parent（屏中定位真身修复）
        let mut dialog = rfd::FileDialog::new().set_file_name(&filename).set_parent(&window);
        if let Some(d) = dir {
            if d.exists() {
                dialog = dialog.set_directory(d);
            }
        }
        dialog.save_file()
    })
    .await
    .map_err(|e| format!("对话框任务失败: {e}"))?;
    Ok(picked.map(|p| p.to_string_lossy().into_owned()))
}

/// 开发阶段 相关改进：目录选择对话框（批量下载一次选目录；取消 = None）。
#[tauri::command]
pub async fn directory_pick_path(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let dir = std::env::var("USERPROFILE")
        .map(|p| std::path::PathBuf::from(p).join("Downloads"))
        .ok();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        // 相关改进②：原生目录框挂主窗 parent（屏中定位真身修复）
        let mut dialog = rfd::FileDialog::new().set_parent(&window);
        if let Some(d) = dir {
            if d.exists() {
                dialog = dialog.set_directory(d);
            }
        }
        dialog.pick_folder()
    })
    .await
    .map_err(|e| format!("目录对话框任务失败: {e}"))?;
    Ok(picked.map(|p| p.to_string_lossy().into_owned()))
}

/// 开发阶段 相关改进：重名自动加序号——`name.ext` 冲突则 `name-1.ext`、`name-2.ext`…
/// 基于当前文件系统实况探测（逐个下载后下一封探测自然递增，无需批量事务）。
#[tauri::command]
pub fn resolve_unique_path(dir: String, filename: String) -> Result<String, String> {
    let dirp = std::path::PathBuf::from(&dir);
    if !dirp.is_dir() {
        return Err(format!("目录不存在: {dir}"));
    }
    let sanitize = |c: char| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    let clean: String = filename.chars().filter(|c| sanitize(*c)).collect();
    let clean = clean.trim();
    let clean = if clean.is_empty() { "attachment" } else { clean };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (clean.to_string(), String::new()),
    };
    let candidate = |n: usize| -> std::path::PathBuf {
        if n == 0 {
            dirp.join(format!("{stem}{ext}"))
        } else {
            dirp.join(format!("{stem}-{n}{ext}"))
        }
    };
    for n in 0..9999usize {
        let p = candidate(n);
        if !p.exists() {
            return Ok(p.to_string_lossy().into_owned());
        }
    }
    Err("重名序号耗尽".to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSavedDto {
    pub saved_path: String,
    pub size: i64,
    pub sha256: String,
}

#[tauri::command]
pub async fn download_attachment(
    state: State<'_, AppState>,
    message_id: i64,
    attachment_id: i64,
    save_path: String,
) -> Result<AttachmentSavedDto, String> {
    let r = state
        .core()?
        .download_attachment(message_id, attachment_id, save_path)
        .await
        .map_err(|e| e.to_string())?;
    Ok(AttachmentSavedDto { saved_path: r.saved_path, size: r.size, sha256: r.sha256 })
}

/// 存量邮件附件清单补提取（懒式联网；离线明确报错）。
#[tauri::command]
pub async fn refresh_attachments(
    state: State<'_, AppState>,
    message_id: i64,
) -> Result<Vec<AttachmentDto>, String> {
    let atts = state
        .core()?
        .refresh_attachments(message_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(atts
        .into_iter()
        .map(|a| AttachmentDto {
            id: a.id,
            filename: a.filename,
            mime_type: a.mime_type,
            size: a.size,
            content_id: a.content_id,
            is_inline: a.is_inline,
        })
        .collect())
}

/// 读原邮件附件字节（相关改进③）：回复/转发勾选「带原邮件附件」时
/// 前端逐附件取字节（b64）随发送入参带回（blob 直读或联网 FETCH；离线报错）。
#[tauri::command]
pub async fn get_attachment_bytes(
    state: State<'_, AppState>,
    message_id: i64,
    attachment_id: i64,
) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = state
        .core()?
        .get_attachment_bytes(message_id, attachment_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// 文件夹全部未读（相关改进⑤：下级自定义夹右键项；返回受影响行数）。
#[tauri::command]
pub async fn mark_folder_unread(
    state: State<'_, AppState>,
    folder_id: i64,
) -> Result<i64, String> {
    state
        .core()?
        .mark_folder_unread(folder_id)
        .await
        .map(|r| r.affected)
        .map_err(|e| e.to_string())
}

// ── 开发阶段 新增 handlers（门面缺口 #3/#4/#5/#6 落地；前端跟随接入清单见报告）────────

#[tauri::command]
pub async fn list_thread_messages(
    state: State<'_, AppState>,
    thread_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<MessageDto>, String> {
    let msgs = state
        .core()?
        .list_thread_messages(thread_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(msgs.into_iter().map(message_dto).collect())
}

#[tauri::command]
pub async fn set_message_flags(
    state: State<'_, AppState>,
    message_id: i64,
    flags: i64,
) -> Result<(), String> {
    state
        .core()?
        .set_message_flags(message_id, flags)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAccountResult {
    pub mode: String,
    pub blob_files_removed: i64,
}

/// 开发阶段 相关改进①：重新授权（密码重验证——test_connection 复用 + KeyStore 覆盖）。
#[tauri::command]
pub async fn update_account_secret(
    state: State<'_, AppState>,
    account_id: i64,
    new_secret: String,
) -> Result<(), String> {
    state
        .core()?
        .update_account_secret(account_id, new_secret)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_account(
    state: State<'_, AppState>,
    account_id: i64,
    purge: bool,
) -> Result<DeleteAccountResult, String> {
    let r = state
        .core()?
        .delete_account(account_id, purge)
        .await
        .map_err(|e| e.to_string())?;
    Ok(DeleteAccountResult { mode: r.mode, blob_files_removed: r.blob_files_removed })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxDto {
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

fn outbox_dto(o: jmail_api::OutboxRecord) -> OutboxDto {
    OutboxDto {
        id: o.id,
        account_id: o.account_id,
        state: o.state,
        attempts: o.attempts,
        last_error: o.last_error,
        next_retry_at: o.next_retry_at,
        scheduled_at: o.scheduled_at,
        sent_message_id: o.sent_message_id,
        recipients: o.recipients,
    }
}

#[tauri::command]
pub async fn list_outbox(
    state: State<'_, AppState>,
    account_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<OutboxDto>, String> {
    let items = state
        .core()?
        .list_outbox(account_id, offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(items.into_iter().map(outbox_dto).collect())
}

#[tauri::command]
pub async fn get_outbox_item(
    state: State<'_, AppState>,
    outbox_id: i64,
) -> Result<OutboxDto, String> {
    let o = state
        .core()?
        .get_outbox_item(outbox_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(outbox_dto(o))
}

// ── 撰写 / 发送（outbox 状态机可见性由 SendReceipt + 前端状态条承载）───────────────

#[tauri::command]
pub async fn save_draft(state: State<'_, AppState>, compose: ComposeDto) -> Result<i64, String> {
    state
        .core()?
        .save_draft(compose.into_core())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
/// 相关改进：附件（None/空 = 原纯文本口径；非空走 multipart/mixed）。
pub async fn send_mail(
    state: State<'_, AppState>,
    compose: ComposeDto,
    attachments: Option<Vec<AttachmentIn>>,
) -> Result<SendReceiptDto, String> {
    let atts: Vec<jmail_api::MailAttachment> = attachments
        .unwrap_or_default()
        .into_iter()
        .map(|a| a.into_core())
        .collect();
    let r = state
        .core()?
        .send_mail_with_attachments(compose.into_core(), atts)
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.into())
}

/// 开发阶段 接线（相关改进 P1①）：定时发送显式用例（语义等价 send_mail + scheduledAt；
/// 前端定时 UI 亦可走 send_mail 分流，本命令保持门面五用例面完整）。
/// 相关改进：附件参数同步支持（定时到点投递含附件）。
#[tauri::command]
pub async fn schedule_send(
    state: State<'_, AppState>,
    compose: ComposeDto,
    scheduled_at: i64,
    attachments: Option<Vec<AttachmentIn>>,
) -> Result<SendReceiptDto, String> {
    let atts: Vec<jmail_api::MailAttachment> = attachments
        .unwrap_or_default()
        .into_iter()
        .map(|a| a.into_core())
        .collect();
    let r = state
        .core()?
        .send_mail_with_attachments(
            {
                let mut c = compose.into_core();
                c.scheduled_at = Some(scheduled_at);
                c
            },
            atts,
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.into())
}

#[tauri::command]
pub async fn process_outbox(
    state: State<'_, AppState>,
    account_id: i64,
    max_items: i64,
) -> Result<i64, String> {
    state
        .core()?
        .process_outbox(account_id, max_items)
        .await
        .map_err(|e| e.to_string())
}

// ── 外链（07 §13：确认后经系统浏览器；仅 https，禁 file:/shell:）─────────────────

#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("仅允许 https 外链（已拦截）: {url}"));
    }
    // explorer.exe <url> → 系统默认浏览器打开（零插件依赖；capability shell-open 等价口径）
    std::process::Command::new("explorer")
        .arg(url)
        .spawn()
        .map_err(|e| format!("打开浏览器失败: {e}"))?;
    Ok(())
}

// ── 开发阶段 相关改进②：boot 时延计量（boot-log.csv；零点 = main 首行 PROCESS_START）────

/// 追加一行 `(elapsed_ms,stage)`（进程入口相对毫秒）；失败静默（测量不打扰功能）。
pub fn boot_log(data_dir: &std::path::Path, stage: &str) {
    let elapsed = crate::PROCESS_START
        .get()
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(0);
    let line = format!("{elapsed},{stage}\n");
    // 相关改进：升级拉起的新进程与旧进程共存期间 boot-log 可能短暂被占用；
    // 共享追加 + 短重试（4 次 × 15ms），失败静默（日志永不阻断启动/升级主链）。
    let _ = crate::io_retry::append_line_with_retry(
        &data_dir.join("boot-log.csv"),
        &line,
        crate::io_retry::LOG_APPEND_ATTEMPTS,
        std::time::Duration::from_millis(15),
    );
}

/// 前端打点（splash 可见/主窗首帧等 UI 侧阶段；壳侧阶段直接调 boot_log）。
#[tauri::command]
pub fn boot_marker(state: State<'_, AppState>, stage: String) -> Result<(), String> {
    boot_log(&state.data_dir, &stage);
    Ok(())
}

/// 相关改进 v2（开发阶段 二轮）：splash 首绘就绪显窗——splash 页面加载完成后（mount+
/// 120ms，DOM 已提交 LOGO/进度/文案）调用；壳侧打点 splash_visible（语义 =
/// **真实可见**）并 show 窗口。配合 build_splash 的 visible(false)，白窗
/// （pre-paint 期窗口先显后绘）在结构上不可能出现。
#[tauri::command]
pub fn splash_ready(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    boot_log(&state.data_dir, "splash_visible");
    if let Some(w) = app.get_webview_window("splash") {
        let _ = w.show();
    }
    Ok(())
}

/// 开发阶段 诊断基建：前端 JS 错误落盘（window.onerror/unhandledrejection/ErrorBoundary
/// 三路回调传入；追加 data\error-log.txt，epoch-ms 时间戳；诊断白屏/崩溃专用）。
#[tauri::command]
pub fn write_error_log(state: State<'_, AppState>, message: String) -> Result<(), String> {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let line = format!("[{ms}] {message}\n");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.data_dir.join("error-log.txt"))
        .map_err(|e| e.to_string())?;
    use std::io::Write as _;
    f.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

// ── 开发阶段 开发阶段#2：便携主密码三选一命令组 + 解锁窗 ──────────────────────────────

/// ui-config.json credMode 就地更新（读-改-写，保留既有字段）。
fn set_cred_mode(data_dir: &std::path::Path, mode: &str) -> Result<(), String> {
    let path = data_dir.join("ui-config.json");
    let mut cfg: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(serde_json::json!({}));
    cfg["credMode"] = serde_json::Value::String(mode.to_string());
    let tmp = data_dir.join("ui-config.json.tmp");
    let s = serde_json::to_string(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn master_password_mode(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.core()?.master_password_mode().await)
}

/// 设置便携主密码（DPAPI → portable 重包装；credMode=portable 落盘，
/// 下次启动出解锁窗）。旧 DPAPI per-cred 文件残留（不可解；报告注明）。
#[tauri::command]
pub async fn master_password_set(
    state: State<'_, AppState>,
    new_password: String,
) -> Result<(), String> {
    state
        .core()?
        .set_master_password(new_password)
        .await
        .map_err(|e| e.to_string())?;
    set_cred_mode(&state.data_dir, "portable")
}

/// 修改便携主密码（旧密码验证 → 同 db_key 重包装；失败零写盘）。
#[tauri::command]
pub async fn master_password_change(
    state: State<'_, AppState>,
    old_password: String,
    new_password: String,
) -> Result<(), String> {
    state
        .core()?
        .change_master_password(old_password, new_password)
        .await
        .map_err(|e| e.to_string())
}

/// 切回安装模式（portable → DPAPI；credMode=dpapi 落盘，重启生效）。
#[tauri::command]
pub async fn master_password_remove(state: State<'_, AppState>, password: String) -> Result<(), String> {
    state
        .core()?
        .remove_master_password(password)
        .await
        .map_err(|e| e.to_string())?;
    set_cred_mode(&state.data_dir, "dpapi")
}

/// 便携主密码解锁（解锁窗专用）：PortableStore 解锁 → core 延迟置位 →
/// 关解锁窗 → 建主窗（隐藏，main_window_ready 时显示）。自愈路径：credMode
/// 标 portable 但 secrets.enc 实为 DPAPI（配置漂移）→ None 初始化成功即纠正
/// credMode=dpapi 并继续。「记得我」= 会话级（进程内存；未勾选解锁后即弃）。
#[tauri::command]
pub async fn unlock_app(
    app: AppHandle,
    state: State<'_, AppState>,
    password: String,
    remember: bool,
) -> Result<(), String> {
    if state.core.get().is_some() {
        return Ok(());
    }
    let db_path = state.data_dir.join("jmail.db");
    let build = |pw: Option<String>| {
        jmail_api::JmailCore::new(
            db_path.to_string_lossy().to_string(),
            state.data_dir.to_string_lossy().to_string(),
            pw,
        )
    };
    // 相关改进：升级后首次解锁可能与旧进程退出窗口重叠 → 仅对 SQLite busy/lock 重试。
    let core = match crate::io_retry::retry_on_busy(
        crate::io_retry::DB_OPEN_ATTEMPTS,
        crate::io_retry::DB_OPEN_RETRY_DELAY,
        || build(Some(password.trim().to_string())),
        |n, msg| {
            boot_log(&state.data_dir, "db_open_busy_retry");
            crate::updater::log::append(
                &state.data_dir,
                "DB_OPEN_BUSY_RETRY",
                &format!("attempt={n} err={msg}（解锁阶段：等待旧进程退出后重试）"),
            );
        },
    ) {
        Ok(c) => Arc::new(c),
        Err(portable_err) => match crate::io_retry::retry_on_busy(
            crate::io_retry::DB_OPEN_ATTEMPTS,
            crate::io_retry::DB_OPEN_RETRY_DELAY,
            || build(None),
            |n, msg| {
                boot_log(&state.data_dir, "db_open_busy_retry");
                crate::updater::log::append(
                    &state.data_dir,
                    "DB_OPEN_BUSY_RETRY",
                    &format!("attempt={n} err={msg}（解锁回退阶段：等待旧进程退出后重试）"),
                );
            },
        ) {
            Ok(c) => {
                let _ = set_cred_mode(&state.data_dir, "dpapi");
                Arc::new(c)
            }
            Err(_) => return Err(format!("主密码错误或数据损坏: {portable_err}")),
        },
    };
    let _ = state.core.set(core);
    if remember {
        if let Ok(mut g) = state.session_master_password.lock() {
            *g = Some(password);
        }
    }
    let _ = app.emit("boot-stage", "db_opened");
    let _ = app.emit("boot-stage", "migration_done");
    boot_log(&state.data_dir, "unlock_ok");
    if let Some(w) = app.get_webview_window("unlock") {
        let _ = w.close();
    }
    crate::spawn_main_window(&app, &state.data_dir)
        .map_err(|e| format!("主窗创建失败: {e}"))?;
    boot_log(&state.data_dir, "main_built");
    Ok(())
}

// ── 开发阶段 开发阶段#4：jmail-img:// 图片代理（拉取 → img-cache/<sha256> → 协议直出）──

/// 缓存键 = sha256(url) hex（07 §13 blobs/img-cache/<sha256> 口径）。
fn img_hash_hex(url: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(url.trim().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 魔数嗅探 Content-Type（png/jpeg/gif/webp/bmp；未知 → octet-stream）。
fn image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else {
        "application/octet-stream"
    }
}

/// uri → 缓存 hash（两形态：Windows WebView2 `http://jmail-img.localhost/<hash>`；
/// 直写 `jmail-img://<hash>`；host 非 localhost 且 64 hex 亦收）。
fn extract_img_hash(uri: &tauri::http::Uri) -> Option<String> {
    let is_hex64 = |s: &str| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit());
    if let Some(h) = uri.host() {
        let hl = h.to_ascii_lowercase();
        if is_hex64(&hl) {
            return Some(hl);
        }
    }
    uri.path()
        .split('/')
        .find(|seg| is_hex64(seg))
        .map(|seg| seg.to_ascii_lowercase())
}

/// 自定义协议 handler（Tauri2 直返 Response 形态）：缓存命中 200 + 魔数 MIME；
/// 未命中 404（前端先 invoke fetch_remote_image 预热再设置 src——协议侧零网络，
/// 07 §13 口径）。
pub fn serve_jmail_img(
    data_dir: &std::path::Path,
    uri: &tauri::http::Uri,
) -> tauri::http::Response<Vec<u8>> {
    let not_found = || {
        let mut r = tauri::http::Response::new(b"jmail-img: not cached".to_vec());
        *r.status_mut() = tauri::http::StatusCode::NOT_FOUND;
        r.headers_mut().insert(
            "Content-Type",
            tauri::http::HeaderValue::from_static("text/plain"),
        );
        r
    };
    let Some(hash) = extract_img_hash(uri) else {
        return not_found();
    };
    let Ok(bytes) = std::fs::read(data_dir.join("img-cache").join(&hash)) else {
        return not_found();
    };
    let mime = image_mime(&bytes);
    let mut resp = tauri::http::Response::new(bytes);
    resp.headers_mut().insert(
        "Content-Type",
        tauri::http::HeaderValue::from_str(mime).expect("静态 MIME 头合法"),
    );
    resp.headers_mut().insert(
        "Cache-Control",
        tauri::http::HeaderValue::from_static("max-age=604800"),
    );
    resp.headers_mut().insert(
        "Access-Control-Allow-Origin",
        tauri::http::HeaderValue::from_static("*"),
    );
    resp
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageFetchedDto {
    pub hash: String,
    pub size: i64,
}

/// 远程图片拉取（经门面代理：无 cookie/10MB/15s/UA 纪律）→ 落 img-cache →
/// 返回 hash（前端拼 jmail-img://<hash> 设置 src）。
#[tauri::command]
pub async fn fetch_remote_image(
    state: State<'_, AppState>,
    url: String,
) -> Result<ImageFetchedDto, String> {
    let bytes = state
        .core()?
        .fetch_remote_image(url.clone())
        .await
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("远程图片为空".into());
    }
    let hash = img_hash_hex(&url);
    let dir = state.data_dir.join("img-cache");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&hash), &bytes).map_err(|e| e.to_string())?;
    Ok(ImageFetchedDto { hash, size: bytes.len() as i64 })
}

// ── 开发阶段 开发阶段#3：发件队列独立页命令（count / 单条重试 / 单条取消）───────────────

#[tauri::command]
pub async fn list_outbox_count(state: State<'_, AppState>, account_id: i64) -> Result<i64, String> {
    state
        .core()?
        .list_outbox_count(account_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn retry_outbox_item(
    state: State<'_, AppState>,
    outbox_id: i64,
) -> Result<SendReceiptDto, String> {
    let r = state
        .core()?
        .retry_outbox_item(outbox_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(r.into())
}

#[tauri::command]
pub async fn cancel_outbox_item(state: State<'_, AppState>, outbox_id: i64) -> Result<(), String> {
    state
        .core()?
        .cancel_outbox_item(outbox_id)
        .await
        .map_err(|e| e.to_string())
}

// ── 开发阶段 接线（开发阶段）：规则 CRUD 门面五用例 ─────────────────────────

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RuleConditionDto {
    pub field: String,
    pub op: String,
    pub value: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RuleActionDto {
    pub kind: String,
    pub param: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RuleInputDto {
    pub account_id: Option<i64>,
    pub name: String,
    pub priority: i64,
    pub trigger: String,
    pub conditions: Vec<RuleConditionDto>,
    pub actions: Vec<RuleActionDto>,
    pub stop_processing: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RuleRecordDto {
    pub id: i64,
    pub account_id: Option<i64>,
    pub name: String,
    pub priority: i64,
    pub enabled: bool,
    pub trigger: String,
    pub conditions: Vec<RuleConditionDto>,
    pub actions: Vec<RuleActionDto>,
    pub stop_processing: bool,
}

fn rule_conds_in(v: Vec<RuleConditionDto>) -> Vec<jmail_api::RuleConditionSpec> {
    v.into_iter()
        .map(|c| jmail_api::RuleConditionSpec { field: c.field, op: c.op, value: c.value })
        .collect()
}

fn rule_actions_in(v: Vec<RuleActionDto>) -> Vec<jmail_api::RuleActionSpec> {
    v.into_iter()
        .map(|a| jmail_api::RuleActionSpec { kind: a.kind, param: a.param })
        .collect()
}

fn rule_input_dto(i: RuleInputDto) -> jmail_api::RuleInput {
    jmail_api::RuleInput {
        account_id: i.account_id,
        name: i.name,
        priority: i.priority,
        trigger: i.trigger,
        conditions: rule_conds_in(i.conditions),
        actions: rule_actions_in(i.actions),
        stop_processing: i.stop_processing,
    }
}

fn rule_record_dto(r: jmail_api::RuleRecord) -> RuleRecordDto {
    RuleRecordDto {
        id: r.id,
        account_id: r.account_id,
        name: r.name,
        priority: r.priority,
        enabled: r.enabled,
        trigger: r.trigger,
        conditions: r
            .conditions
            .into_iter()
            .map(|c| RuleConditionDto { field: c.field, op: c.op, value: c.value })
            .collect(),
        actions: r
            .actions
            .into_iter()
            .map(|a| RuleActionDto { kind: a.kind, param: a.param })
            .collect(),
        stop_processing: r.stop_processing,
    }
}

#[tauri::command]
pub async fn rules_list(
    state: State<'_, AppState>,
    account_id: Option<i64>,
) -> Result<Vec<RuleRecordDto>, String> {
    let rules = state
        .core()?
        .list_rules(account_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rules.into_iter().map(rule_record_dto).collect())
}

#[tauri::command]
pub async fn rules_create(
    state: State<'_, AppState>,
    input: RuleInputDto,
) -> Result<RuleRecordDto, String> {
    let r = state
        .core()?
        .create_rule(rule_input_dto(input))
        .await
        .map_err(|e| e.to_string())?;
    Ok(rule_record_dto(r))
}

#[tauri::command]
pub async fn rules_update(
    state: State<'_, AppState>,
    rule_id: i64,
    input: RuleInputDto,
) -> Result<RuleRecordDto, String> {
    let r = state
        .core()?
        .update_rule(rule_id, rule_input_dto(input))
        .await
        .map_err(|e| e.to_string())?;
    Ok(rule_record_dto(r))
}

#[tauri::command]
pub async fn rules_delete(state: State<'_, AppState>, rule_id: i64) -> Result<(), String> {
    state
        .core()?
        .delete_rule(rule_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn rules_toggle(
    state: State<'_, AppState>,
    rule_id: i64,
    enabled: bool,
) -> Result<(), String> {
    state
        .core()?
        .set_rule_enabled(rule_id, enabled)
        .await
        .map_err(|e| e.to_string())
}

// ── 开发阶段 接线（相关改进 P3⑦）：OpenPGP 管理页命令 ───────────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PgpKeypairDto {
    pub email: String,
    pub public_armored: String,
    pub secret_armored: String,
    pub fingerprint: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PgpKeyImportedDto {
    pub email: String,
    pub fingerprint: String,
    pub source: String,
    pub replaced: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PgpKeyRecordDto {
    pub id: i64,
    pub email: String,
    pub key_armored: String,
    pub fingerprint: String,
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn pgp_key_record_dto(k: jmail_api::PgpKeyRecord) -> PgpKeyRecordDto {
    PgpKeyRecordDto {
        id: k.id,
        email: k.email,
        key_armored: k.key_armored,
        fingerprint: k.fingerprint,
        source: k.source,
        created_at: k.created_at,
        updated_at: k.updated_at,
    }
}

#[tauri::command]
pub async fn pgp_generate_keypair(
    state: State<'_, AppState>,
    email: String,
    display_name: String,
    passphrase: String,
) -> Result<PgpKeypairDto, String> {
    // 同步 CPU 密集（RSA/Ed25519 生成）→ spawn_blocking 防止阻塞异步 worker
    let core = state.core()?;
    let (email_c, dn_c, pp_c) = (email.clone(), display_name.clone(), passphrase.clone());
    let r = tauri::async_runtime::spawn_blocking(move || {
        core.pgp_generate_keypair(email_c, dn_c, pp_c).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("PGP 任务失败: {e}"))??;
    Ok(PgpKeypairDto {
        email: r.email,
        public_armored: r.public_armored,
        secret_armored: r.secret_armored,
        fingerprint: r.fingerprint,
    })
}

#[tauri::command]
pub async fn pgp_import_public_key(
    state: State<'_, AppState>,
    email: String,
    armored: String,
    source: String,
) -> Result<PgpKeyImportedDto, String> {
    let r = state
        .core()?
        .pgp_import_public_key(email, armored, source)
        .await
        .map_err(|e| e.to_string())?;
    Ok(PgpKeyImportedDto {
        email: r.email,
        fingerprint: r.fingerprint,
        source: r.source,
        replaced: r.replaced,
    })
}

#[tauri::command]
pub async fn pgp_export_public_key(
    state: State<'_, AppState>,
    email: String,
) -> Result<PgpKeyRecordDto, String> {
    let r = state
        .core()?
        .pgp_export_public_key(email)
        .await
        .map_err(|e| e.to_string())?;
    Ok(pgp_key_record_dto(r))
}

#[tauri::command]
pub async fn pgp_list_keys(state: State<'_, AppState>) -> Result<Vec<PgpKeyRecordDto>, String> {
    let keys = state.core()?.pgp_list_keys().await.map_err(|e| e.to_string())?;
    Ok(keys.into_iter().map(pgp_key_record_dto).collect())
}

#[tauri::command]
pub async fn pgp_delete_key(state: State<'_, AppState>, email: String) -> Result<(), String> {
    state
        .core()?
        .pgp_delete_key(email)
        .await
        .map_err(|e| e.to_string())
}

// ── 开发阶段 接线（相关改进 P3⑨）：Pro 设备绑定命令 ────────────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub id: i64,
    pub account_id: i64,
    pub device_id: String,
    pub device_name: String,
    pub is_active: bool,
    pub first_seen: i64,
    pub last_seen: i64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRegisterDto {
    pub device: DeviceDto,
    pub active_count: i64,
    pub revoked_device_id: Option<String>,
    pub revoked_any: bool,
}

fn device_dto(d: jmail_api::DeviceRecord) -> DeviceDto {
    DeviceDto {
        id: d.id,
        account_id: d.account_id,
        device_id: d.device_id,
        device_name: d.device_name,
        is_active: d.is_active,
        first_seen: d.first_seen,
        last_seen: d.last_seen,
    }
}

#[tauri::command]
pub async fn register_device(
    state: State<'_, AppState>,
    account_id: i64,
    device_id: String,
    device_name: String,
) -> Result<DeviceRegisterDto, String> {
    let r = state
        .core()?
        .register_device(account_id, device_id, device_name)
        .await
        .map_err(|e| e.to_string())?;
    Ok(DeviceRegisterDto {
        device: device_dto(r.device),
        active_count: r.active_count,
        revoked_device_id: r.revoked_device_id,
        revoked_any: r.revoked_any,
    })
}

#[tauri::command]
pub async fn list_devices(
    state: State<'_, AppState>,
    account_id: i64,
) -> Result<Vec<DeviceDto>, String> {
    let devs = state.core()?.list_devices(account_id).await.map_err(|e| e.to_string())?;
    Ok(devs.into_iter().map(device_dto).collect())
}

#[tauri::command]
pub async fn deactivate_device(state: State<'_, AppState>, device_id: String) -> Result<(), String> {
    state
        .core()?
        .deactivate_device(device_id)
        .await
        .map_err(|e| e.to_string())
}

// ── 2026-12-13 §2.1-同步-冲突提示：同步冲突清单与裁决桥接 ──────────────────
// 门面：`jmail_api::JmailApi::list_conflicts(offset, limit)`（core/crates/jmail-api/
// src/lib.rs:4864）与 `resolve_conflict(op_id, KeepSide)`（:4875）。此前 Windows
// 壳侧无对应 command（windows/src 全树 conflict 0 命中），本次照设备绑定命令写法补齐。

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConflictDto {
    pub op_id: i64,
    pub account_id: i64,
    pub folder_id: Option<i64>,
    pub message_id: Option<i64>,
    /// flags | move | delete | append
    pub op_type: String,
    /// 本地意图载荷（JSON 原文）
    pub payload_json: String,
    pub attempts: i64,
    pub created_at: i64,
}

fn conflict_dto(c: jmail_api::ConflictRecord) -> ConflictDto {
    ConflictDto {
        op_id: c.op_id,
        account_id: c.account_id,
        folder_id: c.folder_id,
        message_id: c.message_id,
        op_type: c.op_type,
        payload_json: c.payload_json,
        attempts: c.attempts,
        created_at: c.created_at,
    }
}

/// 冲突操作清单（`OpState::Conflict`；按 id 升序分页）。
#[tauri::command]
pub async fn list_conflicts(
    state: State<'_, AppState>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ConflictDto>, String> {
    let rows = state
        .core()?
        .list_conflicts(offset, limit)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(conflict_dto).collect())
}

/// 冲突裁决：`keep_local=true` → 重置 pending（下次回放以本地为准）；
/// `false`（保远端）→ 标记 done（丢弃本地意图）。返回是否命中冲突行。
#[tauri::command]
pub async fn resolve_conflict(
    state: State<'_, AppState>,
    op_id: i64,
    keep_local: bool,
) -> Result<bool, String> {
    let keep = if keep_local {
        jmail_api::KeepSide::Local
    } else {
        jmail_api::KeepSide::Remote
    };
    state
        .core()?
        .resolve_conflict(op_id, keep)
        .await
        .map_err(|e| e.to_string())
}

// ── 开发阶段 接线（相关改进 P3⑧）：Windows Hello（探测 + 认证调用）───────────────────
// 实现通道：WinRT UserConsentVerifier（Windows Security 认证中心 API——
// Microsoft account/Hello 框架统一弹窗），零第三方 plugin 依赖。
// 语义边界：Hello 只证明「本人在场」；便携主密码模式的数据密钥仍需主密码解密
// （密码不由生物特征替代）——验证通过后仅当会话内已记住主密码或核心已就绪时
// 才完成解锁链，否则返回明确提示（报告 §Hello 语义边界注明）。

#[cfg(windows)]
fn hello_verify_blocking() -> Result<bool, String> {
    use windows::core::HSTRING;
    use windows::Security::Credentials::UI::{
        UserConsentVerifier, UserConsentVerificationResult, UserConsentVerifierAvailability,
    };
    // ① 探测（认证中心可用性）
    let avail = UserConsentVerifier::CheckAvailabilityAsync()
        .and_then(|op| op.get())
        .map(|a| a == UserConsentVerifierAvailability::Available)
        .unwrap_or(false);
    if !avail {
        return Err("Windows Hello 当前不可用（未配置或设备不支持）".into());
    }
    // ② 认证调用（windows 0.61 投影仅 message 形参——弹窗自动归属前台窗）
    let message = HSTRING::from("解锁 Jmail");
    match UserConsentVerifier::RequestVerificationAsync(&message) {
        Ok(op) => match op.get() {
            Ok(r) => Ok(r == UserConsentVerificationResult::Verified),
            Err(e) => Err(format!("Hello 认证调用失败: {e}")),
        },
        Err(e) => Err(format!("Hello 认证启动失败: {e}")),
    }
}

/// Hello 可用性探测（布尔；任何错误形态一律 false——探测语义不打扰用户）。
#[tauri::command]
pub async fn hello_probe() -> Result<bool, String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use windows::Security::Credentials::UI::{UserConsentVerifier, UserConsentVerifierAvailability};
            Ok::<bool, String>(
                UserConsentVerifier::CheckAvailabilityAsync()
                    .and_then(|op| op.get())
                    .map(|a| a == UserConsentVerifierAvailability::Available)
                    .unwrap_or(false),
            )
        })
        .await
        .map_err(|e| format!("Hello 探测任务失败: {e}"))?
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// Hello 解锁：WinRT 认证 → 通过后按会话态完成解锁链（会话记住的主密码 /
/// 核心已就绪 / 便携模式无密码 → 明确提示）。
#[tauri::command]
pub async fn hello_unlock(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    #[cfg(windows)]
    {
        let verified = tauri::async_runtime::spawn_blocking(hello_verify_blocking)
            .await
            .map_err(|e| format!("Hello 任务失败: {e}"))??;
        if !verified {
            return Err("Windows Hello 验证未通过".into());
        }
    }
    // ── 验证通过：完成解锁链（同 unlock_app 收尾路径）──
    if state.core.get().is_some() {
        if let Some(w) = app.get_webview_window("unlock") {
            let _ = w.close();
        }
        crate::spawn_main_window(&app, &state.data_dir).map_err(|e| format!("主窗创建失败: {e}"))?;
        return Ok(());
    }
    let remembered = state.session_master_password.lock().ok().and_then(|g| g.clone());
    if let Some(pw) = remembered {
        let db_path = state.data_dir.join("jmail.db");
        let build = |p: Option<String>| {
            jmail_api::JmailCore::new(
                db_path.to_string_lossy().to_string(),
                state.data_dir.to_string_lossy().to_string(),
                p,
            )
        };
        let core = match build(Some(pw)) {
            Ok(c) => Arc::new(c),
            Err(_) => match build(None) {
                Ok(c) => {
                    let _ = set_cred_mode(&state.data_dir, "dpapi");
                    Arc::new(c)
                }
                Err(e) => return Err(format!("Hello 通过但核心解锁失败: {e}")),
            },
        };
        let _ = state.core.set(core);
        let _ = app.emit("boot-stage", "db_opened");
        let _ = app.emit("boot-stage", "migration_done");
        boot_log(&state.data_dir, "unlock_ok_hello");
        if let Some(w) = app.get_webview_window("unlock") {
            let _ = w.close();
        }
        crate::spawn_main_window(&app, &state.data_dir).map_err(|e| format!("主窗创建失败: {e}"))?;
        boot_log(&state.data_dir, "main_built");
        return Ok(());
    }
    Err("Hello 验证已通过；当前为便携主密码模式，首次解锁仍需输入主密码（数据密钥不由生物特征替代）".into())
}

// ── 开发阶段：文本文件读写（PGP 公钥/私钥 armor 导入导出用；UTF-8 文本限定）────────

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("保存路径为空".into());
    }
    if let Some(p) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(&path, content.as_bytes()).map_err(|e| format!("写入失败: {e}"))
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("读取失败: {e}"))?;
    String::from_utf8(bytes).map_err(|_| "文件不是 UTF-8 文本".into())
}

// ── 开发阶段 任务1：托盘菜单语言切换（三语；方案 A = 语言变化时重建托盘菜单）──────

/// 前端 i18n 引擎（localStorage "jmail.lang"，zh/zh-TW/en 循环）在语言初始化与
/// 切换时调用：归一化存入 AppState.tray_lang（会话态，持久真源在前端），并经
/// TrayIcon::set_menu 原地重建托盘菜单（图标/事件监听保持，见 main.rs
/// set_tray_menu）。归一化容错：zh-TW 变体归 zh-TW，其余非 en 值一律归 zh。
#[tauri::command]
pub fn set_tray_language(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> Result<(), String> {
    let norm = match lang.as_str() {
        "zh-TW" | "zh_HK" | "zh-HK" | "zh_TW" => "zh-TW",
        "en" => "en",
        _ => "zh",
    };
    {
        let mut g = state
            .tray_lang
            .write()
            .map_err(|_| "托盘语言状态锁不可用".to_string())?;
        *g = norm.to_string();
    }
    crate::set_tray_menu(&app, norm).map_err(|e| format!("托盘菜单重建失败: {e}"))
}

// ── 2026-12-26：托盘未读态 + 新邮件浮动提醒（设计 §2.1 固定接口）──────────────

/// 与前端 `MailAlertPayload`（mailAlert.ts）逐字段一致；serde camelCase。
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MailAlertPayload {
    pub account_id: i64,
    pub folder_id: Option<i64>,
    pub thread_id: Option<i64>,
    pub message_id: Option<i64>,
    pub account_email: String,
    pub sender: String,
    pub subject: String,
    pub extra_count: u32,
    pub total_unread: u32,
    pub lang: String,
    pub theme: String,
}

/// 主窗 `mail-alert-open` 事件 payload：四字段均为 camelCase。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MailAlertOpenPayload {
    pub account_id: i64,
    pub folder_id: Option<i64>,
    pub thread_id: Option<i64>,
    pub message_id: Option<i64>,
}

/// 提醒窗就绪门：页面先挂监听再调 mail_alert_ready。就绪前到达的 payload
/// 只保留最新一条待补发；就绪后每次 show 取出并下发。页面重建时 reset_ready。
#[derive(Default)]
pub struct MailAlertGate {
    ready: bool,
    pending: Option<MailAlertPayload>,
}

impl MailAlertGate {
    fn queue(&mut self, payload: MailAlertPayload) {
        self.pending = Some(payload);
    }

    fn mark_ready(&mut self) {
        self.ready = true;
    }

    pub(crate) fn reset_ready(&mut self) {
        self.ready = false;
    }

    /// 清空待补发 payload（保留 ready）：hide 后旧提醒不再于后续 ready 补发。
    fn clear_pending(&mut self) {
        self.pending = None;
    }

    fn take_if_ready(&mut self) -> Option<MailAlertPayload> {
        if self.ready {
            self.pending.take()
        } else {
            None
        }
    }
}

/// 托盘双态图标（32px 主用）：普通 = 红底白 J `tray-32.png`；提示 = 白底红 J
/// `tray-blink-32.png`（由品牌反白板 logo-plate-dark.png 生成，纯图标无角标/红点/数字）。
fn tray_icon(phase: crate::tray_blink::BlinkPhase) -> tauri::image::Image<'static> {
    use crate::tray_blink::BlinkPhase;
    match phase {
        BlinkPhase::Normal => tauri::include_image!("icons/tray-32.png"),
        BlinkPhase::Blink => tauri::include_image!("icons/tray-blink-32.png"),
    }
}

/// tooltip 空值兜底回普通态文案；非空原样使用（三语 unread 文案由前端 i18n 生成）。
fn tray_tooltip(tooltip: &str, version: &str) -> String {
    let trimmed = tooltip.trim();
    if trimmed.is_empty() {
        format!("Jmail v{version}")
    } else {
        trimmed.to_string()
    }
}

/// 直接设置托盘图标（失败返回错误，由调用方走降级）。
fn set_tray_icon(
    app: &AppHandle,
    phase: crate::tray_blink::BlinkPhase,
) -> Result<(), String> {
    let tray = app
        .tray_by_id(crate::single_instance::TRAY_ID)
        .ok_or_else(|| "托盘图标尚未创建".to_string())?;
    tray.set_icon(Some(tray_icon(phase)))
        .map_err(|e| format!("托盘闪烁图标切换失败: {e}"))
}

/// 图标写入失败时的降级（必须在已持有 `tray_blink` 操作锁时调用，不再次加锁防死锁）：
/// 记录日志 → 状态机降级（停止闪烁）+ 退回静态 `tray-blink-32.png`。
fn degrade_after_icon_failure(
    app: &AppHandle,
    state: &mut crate::tray_blink::TrayBlinkState,
    phase: crate::tray_blink::BlinkPhase,
    err: String,
) {
    use crate::tray_blink::BlinkPhase;
    eprintln!(
        "[jmail] 托盘图标切换失败（{phase:?}），停止闪烁并降级静态 tray-blink-32.png: {err}"
    );
    state.degrade();
    if let Err(e2) = set_tray_icon(app, BlinkPhase::Blink) {
        eprintln!("[jmail] 托盘降级静态提示图标设置失败: {e2}");
    }
}

/// 在已持有操作锁（`AppState.tray_blink` 的 Mutex）时执行状态机计划：
/// 「状态迁移 + set_icon（+ 降级回退）」在同一临界区串行化，ack/清零后不会被旧 tick
/// 或降级回退覆盖。`state` 必须是锁内的 TrayBlinkState；本函数绝不再次加锁（防死锁）。
fn execute_tray_blink_plan_locked(
    app: &AppHandle,
    state: &mut crate::tray_blink::TrayBlinkState,
    plan: crate::tray_blink::TrayBlinkPlan,
) -> Result<(), String> {
    use crate::tray_blink::{BlinkPhase, TrayBlinkPlan};
    match plan {
        TrayBlinkPlan::None => Ok(()),
        TrayBlinkPlan::Normal => match set_tray_icon(app, BlinkPhase::Normal) {
            Ok(()) => Ok(()),
            Err(e) => {
                degrade_after_icon_failure(app, state, BlinkPhase::Normal, e.clone());
                Err(e)
            }
        },
        TrayBlinkPlan::EnsureRunning { generation } => {
            // 起始相位 = 普通图标；成功后才派生循环（失败已降级并停在静态提示图标）。
            match set_tray_icon(app, BlinkPhase::Normal) {
                Ok(()) => {
                    spawn_tray_blink_loop(app.clone(), generation);
                    Ok(())
                }
                Err(e) => {
                    degrade_after_icon_failure(app, state, BlinkPhase::Normal, e.clone());
                    Err(e)
                }
            }
        }
    }
}

/// 把一次托盘闪烁操作（状态迁移 + set_icon [+ 降级回退]）投递到主线程执行并取回结果。
///
/// 并发/死锁约定（INDEPENDENT-REVIEW-r6b §1.2）：Tauri `TrayIcon::set_icon` 只在主线程
/// 内联执行；从非主线程调用会经 `run_item_main_thread!` 投递并阻塞等主线程。因此任何
/// `TrayIcon::set_icon` 都必须在主线程调用，且调用时持有 `tray_blink` 操作锁：
/// - 本函数调用线程不持有 `tray_blink` 锁，只等待完成通道；
/// - 主线程闭包内取锁并同步完成 set_icon（主线程调用是内联执行，不等待其他线程）。
/// 故不存在「某线程持锁等主线程 / 主线程等锁」的互等。若已在主线程调用，
/// `run_on_main_thread` 内联执行后通道立即有结果（与 tauri 的 `run_item_main_thread!` 同构）。
fn run_tray_blink_on_main_thread<F>(app: &AppHandle, op: F) -> Result<(), String>
where
    F: FnOnce(&AppHandle) -> Result<(), String> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let app_for_task = app.clone();
    app.run_on_main_thread(move || {
        let result = op(&app_for_task);
        let _ = tx.send(result);
    })
    .map_err(|e| format!("托盘主线程操作投递失败: {e}"))?;
    rx.recv()
        .map_err(|_| "托盘主线程操作结果通道已关闭".to_string())?
}

/// 主线程内执行一次 600ms 节拍（只允许在主线程调用）：
/// 取 `tray_blink` 操作锁 → `tick_and_write`（锁内取相位 + 主线程内联 set_icon）→
/// 失败时在同一把锁内降级静态 `tray-blink-32.png`。返回 true 继续下一拍，false 停止。
fn tick_tray_blink_on_main_thread(app: &AppHandle, generation: u64) -> bool {
    let Some(st) = app.try_state::<AppState>() else {
        return false;
    };
    let Ok(mut b) = st.tray_blink.lock() else {
        return false;
    };
    match b.tick_and_write(generation, |phase| set_tray_icon(app, phase)) {
        None => false, // 代次失效 / 已停止：不写图标
        Some((_, Ok(()))) => true,
        Some((phase, Err(e))) => {
            // 失败降级也在同一操作锁内完成（静态 tray-blink-32.png）。
            degrade_after_icon_failure(app, &mut b, phase, e);
            false
        }
    }
}

/// 单一异步循环：worker 只负责每 600ms 把「节拍 + set_icon」投递到主线程执行；
/// **worker 从不持有 `tray_blink` 锁，也不直接调用 `set_icon`**（避免持锁等待主线程）。
/// `run_on_main_thread` 从非主线程调用是非阻塞投递；`in_flight` 防止主线程繁忙时任务堆积，
/// `stop` 由主线程闭包在代次失效/失败后置位，worker 下一拍退出。防重仍由状态机
/// running/generation 保证：同一时刻最多一个有效循环。
fn spawn_tray_blink_loop(app: AppHandle, generation: u64) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    tauri::async_runtime::spawn(async move {
        let in_flight = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(
                crate::tray_blink::BLINK_INTERVAL_MS,
            ))
            .await;
            if stop.load(Ordering::Acquire) {
                break; // 代次失效 / 降级 / 退出：循环结束
            }
            // 上一拍主线程闭包尚未执行完 → 本轮跳过（不阻塞等待、不堆积主线程任务）。
            if in_flight.swap(true, Ordering::AcqRel) {
                continue;
            }
            let app_main = app.clone();
            let in_flight_main = Arc::clone(&in_flight);
            let stop_main = Arc::clone(&stop);
            let posted = app.run_on_main_thread(move || {
                let keep = tick_tray_blink_on_main_thread(&app_main, generation);
                if !keep {
                    stop_main.store(true, Ordering::Release);
                }
                in_flight_main.store(false, Ordering::Release);
            });
            if posted.is_err() {
                break; // 事件循环已关闭（退出清理）
            }
        }
    });
}

/// 只原地切托盘图标（按闪烁状态机）与 tooltip；不重建托盘、不动菜单/左键事件。
/// 签名保持（unread, tooltip）：unread>0 且未 paused → 起闪/继续；unread=0 →
/// 停闪、普通图标、复位 paused（与降级标记）。
#[tauri::command]
pub fn set_tray_unread_state(
    app: AppHandle,
    unread: bool,
    tooltip: String,
) -> Result<(), String> {
    // 状态迁移 + 图标/tooltip 写入全部投递到主线程执行：调用线程不持 tray_blink 锁；
    // 主线程闭包内取锁并内联 set_icon（不作跨线程等待），杜绝锁-主线程互等。
    run_tray_blink_on_main_thread(&app, move |app| {
        let tray = app
            .tray_by_id(crate::single_instance::TRAY_ID)
            .ok_or_else(|| "托盘图标尚未创建".to_string())?;
        let icon_result = {
            let state = app.state::<AppState>();
            let mut b = state
                .tray_blink
                .lock()
                .map_err(|_| "托盘闪烁状态锁不可用".to_string())?;
            let plan = b.set_unread_state(unread);
            execute_tray_blink_plan_locked(app, &mut b, plan)
        };
        let version = app.package_info().version.to_string();
        let tip = tray_tooltip(&tooltip, &version);
        let tip_result = tray
            .set_tooltip(Some(tip))
            .map_err(|e| format!("托盘 tooltip 更新失败: {e}"));
        icon_result.and(tip_result)
    })
}

/// 查看/打开/标已读：停止闪烁、静态普通图标、paused=true（托盘左键也走这里）。
/// 状态迁移 + set_icon 在同一把操作锁内、且都在主线程完成（ack 返回后图标必为普通静态）。
pub(crate) fn tray_blink_ack_impl(app: &AppHandle) -> Result<(), String> {
    run_tray_blink_on_main_thread(app, |app| {
        let state = app.state::<AppState>();
        let mut b = state
            .tray_blink
            .lock()
            .map_err(|_| "托盘闪烁状态锁不可用".to_string())?;
        let plan = b.ack();
        execute_tray_blink_plan_locked(app, &mut b, plan)
    })
}

/// 前端 openThread 成功 / 标记已读相关路径调用：停止闪烁并恢复静态普通图标。
#[tauri::command]
pub fn tray_blink_ack(app: AppHandle) -> Result<(), String> {
    tray_blink_ack_impl(&app)
}

/// 新邮件到达：清除 paused（及降级标记）；unread>0 则起闪。
#[tauri::command]
pub fn tray_notify_new_mail(app: AppHandle) -> Result<(), String> {
    // 状态迁移 + 图标写入在主线程同一把操作锁内完成（新邮件清 paused 并/或起闪）。
    run_tray_blink_on_main_thread(&app, |app| {
        let state = app.state::<AppState>();
        let mut b = state
            .tray_blink
            .lock()
            .map_err(|_| "托盘闪烁状态锁不可用".to_string())?;
        let plan = b.notify_new_mail();
        execute_tray_blink_plan_locked(app, &mut b, plan)
    })
}

/// 退出/清理：让闪烁循环代次失效（循环最迟下一拍退出），不留下继续 set_icon 的任务。
pub(crate) fn shutdown_tray_blink(app: &tauri::AppHandle) {
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(mut b) = st.tray_blink.lock() {
            b.shutdown();
        }
    }
}

fn queue_mail_alert(app: &AppHandle, payload: MailAlertPayload) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut gate = state
        .mail_alert
        .lock()
        .map_err(|_| "提醒窗状态锁不可用".to_string())?;
    gate.queue(payload);
    Ok(())
}

fn take_mail_alert_if_ready(app: &AppHandle) -> Result<Option<MailAlertPayload>, String> {
    let state = app.state::<AppState>();
    let mut gate = state
        .mail_alert
        .lock()
        .map_err(|_| "提醒窗状态锁不可用".to_string())?;
    Ok(gate.take_if_ready())
}

fn mark_mail_alert_ready(app: &AppHandle) -> Result<Option<MailAlertPayload>, String> {
    let state = app.state::<AppState>();
    let mut gate = state
        .mail_alert
        .lock()
        .map_err(|_| "提醒窗状态锁不可用".to_string())?;
    gate.mark_ready();
    Ok(gate.take_if_ready())
}

/// 定位 → emit `mail-alert-show` → NOACTIVATE show（无 set_focus）。
fn deliver_mail_alert(
    app: &AppHandle,
    alert: &tauri::WebviewWindow,
    payload: &MailAlertPayload,
) -> Result<(), String> {
    crate::position_mail_alert_window(app, alert)?;
    app.emit_to(crate::MAIL_ALERT_LABEL, "mail-alert-show", payload.clone())
        .map_err(|e| format!("发送提醒内容事件失败: {e}"))?;
    crate::show_mail_alert_no_activate(alert)
}

/// 显示浮动提醒：确保隐藏窗存在 → 入队 → 已就绪则立即补发并显示；
/// 页面尚未 ready 时保持隐藏，待 mail_alert_ready 补发（不丢首批）。
/// 投递失败直接返回 Err 并丢弃已取的 pending（不回队）：前端收到 Err 后
/// 回退系统通知，避免后续 ready 再把同一封补成浮动窗造成双弹。
#[tauri::command]
pub fn show_mail_alert_window(app: AppHandle, payload: MailAlertPayload) -> Result<(), String> {
    let data_dir = app.state::<AppState>().data_dir.clone();
    let alert = crate::ensure_mail_alert_window(&app, &data_dir)?;
    queue_mail_alert(&app, payload)?;
    if let Some(pending) = take_mail_alert_if_ready(&app)? {
        deliver_mail_alert(&app, &alert, &pending)?;
    }
    Ok(())
}

/// 提醒窗加载完成：标记就绪并补发待显示 payload（若有）。
/// 投递失败同 show：丢弃已取 pending、返回 Err，不把失败 payload 留待重放。
#[tauri::command]
pub fn mail_alert_ready(app: AppHandle) -> Result<(), String> {
    let data_dir = app.state::<AppState>().data_dir.clone();
    let alert = crate::ensure_mail_alert_window(&app, &data_dir)?;
    if let Some(pending) = mark_mail_alert_ready(&app)? {
        deliver_mail_alert(&app, &alert, &pending)?;
    }
    Ok(())
}

/// 隐藏提醒窗（幂等；窗缺失按已隐藏处理）；同时清空待补发 pending，
/// 保证通知开关关闭/主动隐藏后旧 payload 不会在下一次 ready 补发。
#[tauri::command]
pub fn mail_alert_hide(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut gate = state
            .mail_alert
            .lock()
            .map_err(|_| "提醒窗状态锁不可用".to_string())?;
        gate.clear_pending();
    }
    if let Some(alert) = app.get_webview_window(crate::MAIL_ALERT_LABEL) {
        // r6d：Win32 隐藏（与 show_no_activate 配对）——tauri hide() 会因内部可见状态
        // 与 Win32 实际可见性不一致而 no-op（r6c 实测空壳仍 VISIBLE 拦截托盘）。
        crate::foreground::hide_no_activate(&alert)?;
    }
    // r6i-7 r5 RCA（QUEUE-DEVICE-RCA.md）：提醒窗 hide 完成后向主窗回执
    // `mail-alert-hidden`，主窗据此事件驱动推进 mailAlertQueue（原 6300ms 定时器
    // 保留为兜底）。hide 以「提醒窗渲染完成」为锚（6220ms 链），主窗 advance 以
    // 「show 命令 resolve」为锚——设备实测渲染延迟 ~100ms 级 > 80ms 余量，定时器
    // 推进会先于 hide 到达，show() 的 clearTimers() 取消上一条 hide ⇒ 两条提醒
    // 在可见性上无缝拼接（实测单段可见 12501ms = 2×6250）。事件回执彻底关闭竞态。
    app.emit_to("main", "mail-alert-hidden", ())
        .map_err(|e| format!("发送提醒隐藏回执事件失败: {e}"))
}

/// 点击提醒：隐藏自身 → 复用 show_main_window 前置主窗 → 向主窗下发定位事件。
#[tauri::command]
pub fn mail_alert_activate(
    app: AppHandle,
    account_id: i64,
    folder_id: Option<i64>,
    thread_id: Option<i64>,
    message_id: Option<i64>,
) -> Result<(), String> {
    if app.get_webview_window("main").is_none() {
        return Err("主窗口尚未就绪".to_string());
    }
    if let Some(alert) = app.get_webview_window(crate::MAIL_ALERT_LABEL) {
        // r6d：统一走 Win32 隐藏（不再调用 tauri 隐藏 API，其可能 no-op）。
        let _ = crate::foreground::hide_no_activate(&alert);
    }
    crate::show_main_window(&app);
    app.emit_to(
        "main",
        "mail-alert-open",
        MailAlertOpenPayload {
            account_id,
            folder_id,
            thread_id,
            message_id,
        },
    )
    .map_err(|e| format!("发送提醒定位事件失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_html_neutralizes_tags() {
        assert_eq!(escape_html("<script>x&y</script>"), "&lt;script&gt;x&amp;y&lt;/script&gt;");
    }

    #[test]
    fn extract_links_dedup_and_trim() {
        let links = extract_links("see https://a.test/x?a=1. and http://b.test)\nagain https://a.test/x?a=1.");
        assert_eq!(links, vec!["https://a.test/x?a=1", "http://b.test"]);
    }

    #[test]
    fn safe_html_has_no_script_and_escapes() {
        let html = text_to_safe_html("<img src=x onerror=alert(1)> hi");
        // 开发阶段 修正断言语义：text_to_safe_html = 纯转义（无活性标签/事件属性执行面）
        // ——转义后文档**不含未转义 img 标签**即可（"onerror" 字样以文本存在无害，
        // sandbox iframe 不执行，此前断言误把字面量当执行面——首纳 cargo test 暴露）
        assert!(!html.contains("<img"));
        assert!(!html.contains("<script"));
        assert!(html.contains("&lt;img"));
        assert!(html.contains("&gt; hi"));
    }

    /// 相关改进：纯文本视图 CSP 必须放行内联脚本（前端注入的链接点击
    /// 拦截器依赖）——CSP 缺 script-src 时拦截器不执行，点击静默失效。
    #[test]
    fn r022w9_plain_view_csp_allows_interceptor_script() {
        let html = text_to_safe_html("正文");
        assert!(html.contains("script-src 'unsafe-inline'"), "CSP 缺 script-src: {html}");
        assert!(html.contains("default-src 'none'"), "远程加载仍全禁: {html}");
    }

    // ── 相关改进：链接投影 ────────────────────────────────────────────

    #[test]
    fn r019w8_link_items_extract_href_and_text() {
        let html = "<p>点 <a href=\"https://ok.test/a\" rel=\"noopener noreferrer nofollow\">点击这里</a> \
                    或 <a href=\"https://b.test/x\">b.test</a></p>";
        let items = extract_link_items(html);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].url, "https://ok.test/a");
        assert_eq!(items[0].text, "点击这里");
        assert!(!items[0].risky, "锚文本无域名 token → 非风险");
        assert_eq!(items[1].url, "https://b.test/x");
        assert_eq!(items[1].text, "b.test");
        assert!(!items[1].risky, "锚文本域名与 host 一致");
    }

    #[test]
    fn r019w8_link_text_mismatch_flagged() {
        // 经典仿冒形态：显示 www.bank.com 实际指向 evil
        let html = "<a href=\"https://evil.example/login\">www.bank.com 安全登录</a>";
        let items = extract_link_items(html);
        assert_eq!(items.len(), 1);
        assert!(items[0].risky, "显示文本域名 ≠ host → risky: {:?}", items[0]);
        // 子域/同站形态不误伤：secure.bank.com 显示 → host = bank.com
        let ok = "<a href=\"https://bank.com/x\">secure.bank.com 登录</a>";
        assert!(!extract_link_items(ok)[0].risky, "同站子域不误伤");
    }

    #[test]
    fn r019w8_find_href_attr_case_and_quotes() {
        // 开发阶段：find_href_attr 返回 Option<String>——断言显式unwrap比较
        //（壳 tests 首次纳入 cargo test 编译运行——历史仅 check/build 覆盖）
        assert_eq!(
            find_href_attr("<A HREF=\"https://X.test/A\" rel=\"x\">").as_deref(),
            Some("https://X.test/A")
        );
        assert_eq!(find_href_attr("<a href='https://y.test'>").as_deref(), Some("https://y.test"));
        assert_eq!(find_href_attr("<a href=https://z.test>").as_deref(), Some("https://z.test"));
        assert_eq!(find_href_attr("<a data-href=\"nope\" href=\"real\">").as_deref(), Some("real"));
    }

    // ── 相关改进（lead 细化）：默认纯文本视图 ─────────────────────────

    #[test]
    fn r017w8_get_message_defaults_to_plain_view_and_keeps_safe_html_separate() {
        // get_message 投影层为纯函数组合——此处锁 linkify 行为（plain 视图裸 URL 包
        // **data-jurl 锚点（无 href）**，可点样式色值由前端按 tokens 注入）
        let links = vec![LinkItem { url: "https://a.test/x".into(), text: String::new(), risky: false }];
        let plain = text_to_safe_html("正文 https://a.test/x 结束");
        let linked = linkify_plain_html(&plain, &links);
        assert!(linked.contains("<a data-jurl=\"https://a.test/x\">"), "裸 URL 包 data-jurl 锚点: {linked}");
        // 开发阶段 相关改进：纯文本视图正文**零 href**——拦截器失效也不产生导航
        assert!(!linked.contains("<a href=\"http"), "视图正文不得携带 href（零默认导航）: {linked}");
    }

    // ── 2026-12-26：托盘未读态 + 浮动提醒纯逻辑 ──────────────────────────────

    fn sample_mail_alert(message_id: i64) -> MailAlertPayload {
        MailAlertPayload {
            account_id: 7,
            folder_id: Some(11),
            thread_id: Some(13),
            message_id: Some(message_id),
            account_email: "user@example.test".into(),
            sender: "Sender <sender@example.test>".into(),
            subject: "新邮件主题".into(),
            extra_count: 2,
            total_unread: 5,
            lang: "zh".into(),
            theme: "light".into(),
        }
    }

    #[test]
    fn mail_alert_gate_queues_until_ready_then_flushes_once() {
        let mut gate = MailAlertGate::default();
        gate.queue(sample_mail_alert(101));
        assert!(gate.take_if_ready().is_none(), "未 ready 时保持隐藏/等待补发");
        gate.mark_ready();
        let first = gate.take_if_ready().expect("ready 后补发待显示 payload");
        assert_eq!(first.message_id, Some(101));
        assert!(gate.take_if_ready().is_none(), "同一 payload 只补发一次");
        gate.queue(sample_mail_alert(102));
        let second = gate.take_if_ready().expect("ready 后新 payload 即时下发");
        assert_eq!(second.message_id, Some(102));
    }

    #[test]
    fn mail_alert_gate_reset_requires_ready_again() {
        let mut gate = MailAlertGate::default();
        gate.mark_ready();
        gate.reset_ready();
        gate.queue(sample_mail_alert(201));
        assert!(gate.take_if_ready().is_none(), "页面重建后回到等待态");
        gate.mark_ready();
        assert_eq!(gate.take_if_ready().unwrap().message_id, Some(201));
    }

    #[test]
    fn mail_alert_gate_hide_clears_pending_idempotently() {
        let mut gate = MailAlertGate::default();
        gate.mark_ready();
        gate.queue(sample_mail_alert(401));
        gate.clear_pending();
        gate.clear_pending(); // hide 幂等：重复调用无副作用
        assert!(
            gate.take_if_ready().is_none(),
            "hide 后旧 pending 不得在下一次 ready 补发"
        );
        gate.queue(sample_mail_alert(402));
        assert_eq!(
            gate.take_if_ready().unwrap().message_id,
            Some(402),
            "clear_pending 保留 ready，后续新提醒仍可即时下发"
        );
    }

    #[test]
    fn mail_alert_gate_failed_delivery_is_not_replayed() {
        let mut gate = MailAlertGate::default();
        gate.mark_ready();
        gate.queue(sample_mail_alert(501));
        let failed = gate.take_if_ready().expect("投递前先从 gate 取出");
        // 模拟 deliver_mail_alert 返回 Err：按命令路径只丢弃，不调用 queue 回队
        let delivery: Result<(), String> = Err("模拟提醒事件发送失败".into());
        assert!(delivery.is_err());
        drop(failed);
        gate.mark_ready(); // 后续 ready 重入
        assert!(
            gate.take_if_ready().is_none(),
            "失败 payload 不回队；否则前端回退系统通知后还会再弹浮动窗"
        );
        gate.queue(sample_mail_alert(502));
        assert_eq!(
            gate.take_if_ready().unwrap().message_id,
            Some(502),
            "失败丢弃不影响后续新提醒"
        );
    }

    #[test]
    fn mail_alert_payload_serializes_camel_case_contract() {
        let value = serde_json::to_value(sample_mail_alert(301)).unwrap();
        for key in [
            "accountId",
            "folderId",
            "threadId",
            "messageId",
            "accountEmail",
            "sender",
            "subject",
            "extraCount",
            "totalUnread",
            "lang",
            "theme",
        ] {
            assert!(value.get(key).is_some(), "缺少契约字段 {key}: {value}");
        }
        assert_eq!(value["accountId"], 7);
        assert_eq!(value["folderId"], 11);
        assert_eq!(value["messageId"], 301);
        assert_eq!(value["extraCount"], 2);
        assert_eq!(value["totalUnread"], 5);
        assert!(value.get("account_id").is_none(), "不得混入 snake_case 键");
    }

    #[test]
    fn mail_alert_open_payload_serializes_camel_case_four_fields() {
        let value = serde_json::to_value(MailAlertOpenPayload {
            account_id: 8,
            folder_id: Some(12),
            thread_id: None,
            message_id: Some(404),
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "accountId": 8,
                "folderId": 12,
                "threadId": null,
                "messageId": 404
            })
        );
    }

    #[test]
    fn tray_blink_icon_is_pure_distinct_32px_brand_asset() {
        use crate::tray_blink::BlinkPhase;
        let normal = tray_icon(BlinkPhase::Normal);
        let blink = tray_icon(BlinkPhase::Blink);
        assert_eq!((normal.width(), normal.height()), (32, 32));
        assert_eq!((blink.width(), blink.height()), (32, 32));
        assert_ne!(normal.rgba(), blink.rgba(), "普通/提示双态必须像素可区分");
        let red_dominant = |img: &tauri::image::Image<'_>| {
            img.rgba()
                .chunks_exact(4)
                .filter(|p| p[3] > 200 && p[0] > 180 && p[1] < 100 && p[2] < 100)
                .count()
        };
        let white_dominant = |img: &tauri::image::Image<'_>| {
            img.rgba()
                .chunks_exact(4)
                .filter(|p| p[3] > 200 && p[0] > 235 && p[1] > 235 && p[2] > 235)
                .count()
        };
        let n_red = red_dominant(&normal);
        let n_white = white_dominant(&normal);
        let b_red = red_dominant(&blink);
        let b_white = white_dominant(&blink);
        assert!(
            n_red > n_white,
            "普通态应为红底白 J（red={n_red}, white={n_white}）"
        );
        assert!(
            b_white > b_red,
            "提示态应为白底红 J（white={b_white}, red={b_red}）"
        );
    }

    #[test]
    fn tray_blink_assets_sizes_and_no_overlay_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
        let banned_prefix = ["tray", "unread"].join("-");
        let mut stale = Vec::new();
        for ent in std::fs::read_dir(&dir).expect("icons dir") {
            let name = ent.expect("entry").file_name().to_string_lossy().into_owned();
            if name.starts_with(&banned_prefix) {
                stale.push(name);
            }
        }
        assert!(
            stale.is_empty(),
            "旧 overlay 图标应已从 icons/ 移除: {stale:?}"
        );
        for size in [16u32, 24, 32, 48] {
            let p = dir.join(format!("tray-blink-{size}.png"));
            let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("缺少 {}: {e}", p.display()));
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{} 非 PNG", p.display());
            let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!((w, h), (size, size), "{} 尺寸不符", p.display());
        }
        assert!(dir.join("tray-32.png").exists(), "普通态仍用 tray-32.png");
    }

    #[test]
    fn tray_blink_sources_no_longer_reference_overlay_icon() {
        let banned = ["tray", "unread"].join("-");
        for (name, src) in [
            ("commands.rs", include_str!("commands.rs")),
            ("main.rs", include_str!("main.rs")),
        ] {
            assert!(
                !src.contains(&banned),
                "{name} 仍引用旧 overlay 图标: {banned}"
            );
        }
    }

    #[test]
    fn tray_blink_commands_registered_and_left_click_acks() {
        let main_src = include_str!("main.rs");
        assert!(main_src.contains("commands::tray_blink_ack"));
        assert!(main_src.contains("commands::tray_notify_new_mail"));
        assert!(main_src.contains("commands::tray_blink_ack_impl(app)"));
    }

    /// 独立复核 r6b §1.2：worker 不得持 `tray_blink` 锁调用会阻塞等主线程的
    /// `TrayIcon::set_icon`（tauri `run_item_main_thread!` 的 `rx.recv()` 与主线程
    /// 左键 ack 抢同一把锁 → UI 冻结）。约束：worker 只投递主线程任务；所有
    /// tick/ack/清零/新邮件/降级的 set_icon 都在主线程闭包内取锁并内联执行。
    #[test]
    fn tray_blink_icon_writes_are_main_thread_only_and_worker_holds_no_lock() {
        let src = include_str!("commands.rs");
        let between = |start: &str, end: &str| -> &str {
            let s = src.find(start).unwrap_or_else(|| panic!("缺少 {start}"));
            let e = src[s..]
                .find(end)
                .map(|i| s + i)
                .unwrap_or_else(|| panic!("缺少结束标记 {end}"));
            &src[s..e]
        };

        // 1) 异步循环 worker 体：只 sleep + 原子标志 + 投递主线程，绝不持锁/写图标/
        //    同步等待主线程任务完成（rx.recv 不得出现在 worker 里）。
        let worker = between("fn spawn_tray_blink_loop", "/// 只原地切托盘图标");
        assert!(worker.contains("app.run_on_main_thread("));
        assert!(!worker.contains(".tray_blink"), "worker 不得访问 tray_blink 锁");
        assert!(!worker.contains("tick_and_write"), "worker 不得直接执行 tick");
        assert!(!worker.contains("set_tray_icon("), "worker 不得直接 set_icon");
        assert!(!worker.contains("rx.recv()"), "worker 不得同步等待主线程");
        assert!(!worker.contains("sync_channel"));

        // 2) 主线程节拍闭包：锁内 tick_and_write + set_icon（主线程内联），降级同锁内。
        let tick = between("fn tick_tray_blink_on_main_thread", "/// 单一异步循环");
        assert!(tick.contains("tray_blink.lock()"));
        assert!(tick.contains("b.tick_and_write(generation, |phase| set_tray_icon(app, phase))"));
        assert!(tick.contains("degrade_after_icon_failure(app, &mut b, phase, e)"));

        // 3) 全部同步入口把「状态迁移 + set_icon」投递到主线程（调用线程不持锁）。
        for body in [
            between("pub fn set_tray_unread_state", "/// 查看/打开/标已读"),
            between("pub(crate) fn tray_blink_ack_impl", "/// 前端 openThread"),
            between("pub fn tray_notify_new_mail", "/// 退出/清理"),
        ] {
            assert!(
                body.contains("run_tray_blink_on_main_thread("),
                "入口必须经主线程投递: {body}"
            );
            assert!(body.contains(".lock()"));
            assert!(body.contains("execute_tray_blink_plan_locked("));
        }

        // 4) 主线程投递助手：调用线程不持有 tray_blink 锁，只等待完成通道；
        //    run_on_main_thread 自身非阻塞投递（主线程上内联），不存在持锁互等。
        let helper = between(
            "fn run_tray_blink_on_main_thread",
            "/// 主线程内执行一次 600ms 节拍",
        );
        assert!(helper.contains("app.run_on_main_thread("));
        assert!(helper.contains("rx.recv()"));
        assert!(!helper.contains(".lock()"), "投递助手不得持有任何状态锁");
        assert!(!helper.contains("tray_blink.lock"));
    }

    /// 测试通道 r6c 缺陷（r6d 修复）：提醒窗自动隐藏后仍 VISIBLE 并拦截托盘点击（空壳
    /// 380×112）。根因：`show_no_activate` 用 Win32 显示绕开 tao 可见状态，
    /// `alert.hide()`（tao set_visible(false)）diff 为空成 no-op。约束：所有提醒窗
    /// 隐藏路径统一调用 `foreground::hide_no_activate`（Win32 SW_HIDE +
    /// SWP_HIDEWINDOW|SWP_NOACTIVATE），禁止再对提醒窗调用 tauri `.hide()`。
    #[test]
    fn mail_alert_hide_paths_use_win32_hide_no_activate_not_tauri_hide() {
        let src = include_str!("commands.rs");
        let between = |start: &str, end: &str| -> &str {
            let s = src.find(start).unwrap_or_else(|| panic!("缺少 {start}"));
            let e = src[s..]
                .find(end)
                .map(|i| s + i)
                .unwrap_or_else(|| panic!("缺少结束标记 {end}"));
            &src[s..e]
        };

        // mail_alert_hide（前端自动隐藏/通知开关关闭）→ Win32 hide_no_activate。
        let hide_fn = between("pub fn mail_alert_hide", "/// 点击提醒：隐藏自身");
        assert!(hide_fn.contains("crate::foreground::hide_no_activate(&alert)"));
        assert!(!hide_fn.contains(".hide()"), "不得再走 tauri alert.hide() no-op: {hide_fn}");

        // mail_alert_activate（点击提醒）→ Win32 隐藏自身 + 原主窗置前/定位不变。
        let activate_fn = between("pub fn mail_alert_activate", "}\n\n#[cfg(test)]");
        assert!(activate_fn.contains("crate::foreground::hide_no_activate(&alert)"));
        assert!(!activate_fn.contains(".hide()"), "点击提醒也不得走 tauri alert.hide(): {activate_fn}");
        assert!(activate_fn.contains("crate::show_main_window(&app);"));
        assert!(activate_fn.contains("\"main\""));
        assert!(activate_fn.contains("\"mail-alert-open\""));

        // 创建失败清理路径（main.rs ensure_mail_alert_window）同样统一 Win32 隐藏。
        let main_src = include_str!("main.rs");
        let ensure_fn = {
            let s = main_src
                .find("pub(crate) fn ensure_mail_alert_window")
                .expect("ensure_mail_alert_window");
            let e = main_src[s..]
                .find("/// 不激活显示提醒窗")
                .map(|i| s + i)
                .expect("ensure fn end");
            &main_src[s..e]
        };
        assert!(ensure_fn.contains("foreground::hide_no_activate(&win)"));
        assert!(!ensure_fn.contains("win.hide()"), "创建失败清理不得走 tauri win.hide(): {ensure_fn}");

        // 显示/隐藏成对存在：hide 实现不得含任何显示/激活 API。
        let fg = include_str!("foreground.rs");
        let hide_start = fg
            .find("#[cfg(windows)]\npub(crate) fn hide_no_activate")
            .expect("hide_no_activate");
        let hide_end = fg[hide_start..]
            .find("#[cfg(not(windows))]")
            .map(|i| hide_start + i)
            .expect("hide fallback");
        let hide_impl = &fg[hide_start..hide_end];
        assert!(hide_impl.contains("ShowWindow(hwnd, SW_HIDE)"));
        assert!(hide_impl.contains("SWP_HIDEWINDOW"));
        assert!(!hide_impl.contains("SW_SHOW"));
        assert!(!hide_impl.contains("SetForegroundWindow"));
    }

    #[test]
    fn tray_tooltip_falls_back_when_blank() {
        assert_eq!(tray_tooltip("", "0.8.25"), "Jmail v0.8.25");
        assert_eq!(tray_tooltip("   ", "0.8.25"), "Jmail v0.8.25");
        assert_eq!(
            tray_tooltip("Jmail · 您有 3 封未读邮件", "0.8.25"),
            "Jmail · 您有 3 封未读邮件"
        );
    }
}


// ---------------------------------------------------------------- Pro 激活码（2026-12-12）
//
// 走 core 的离线验签（Ed25519），不依赖服务端。激活码落 core 的 keystore。

/// 校验激活码（不落盘），供 UI 做"先验后存"。
#[tauri::command]
pub async fn verify_license_cmd(
    state: State<'_, AppState>,
    code: String,
) -> Result<serde_json::Value, String> {
    let c = state.core()?;
    let r = c.verify_license_ffi(code);
    Ok(serde_json::to_value(&r).map_err(|e| e.to_string())?)
}

/// 激活 Pro：验签通过才写入 keystore。
#[tauri::command]
pub async fn activate_pro_cmd(
    state: State<'_, AppState>,
    code: String,
) -> Result<serde_json::Value, String> {
    let c = state.core()?;
    let r = c.activate_pro_ffi(code).await.map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(&r).map_err(|e| e.to_string())?)
}

/// 当前 Pro 状态（读 keystore + 验签）。
#[tauri::command]
pub async fn pro_status_cmd(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let c = state.core()?;
    let r = c.pro_status_ffi().await;
    Ok(serde_json::to_value(&r).map_err(|e| e.to_string())?)
}

/// 解除激活。
#[tauri::command]
pub async fn deactivate_pro_cmd(state: State<'_, AppState>) -> Result<(), String> {
    let c = state.core()?;
    c.deactivate_pro_ffi().await.map_err(|e| e.to_string())
}

/// 有效账户上限（Pro 激活后 -1）。
#[tauri::command]
pub async fn effective_account_limit_cmd(state: State<'_, AppState>) -> Result<i64, String> {
    let c = state.core()?;
    Ok(c.effective_account_limit_ffi().await)
}
