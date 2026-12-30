//! 同步引擎（07 §3 / 增量同步 / 冲突回放）：全量首同步（folders + 最近 N=500 封 + FTS 索引）、
//! UIDVALIDITY generation 处理（旧代置 orphaned → 全量重拉）、IDLE 事件 → 增量拉取、
//! 29 分钟重连预算 + 退避阶梯（1s/5s/15s/1m 封顶 5 分钟）。
//! 每账户单飞行互斥由门面层保证（02 §5.2）；批次 500（`BATCH_SIZE`）。

use jmail_model::{FetchState, Security};
use jmail_protocol::{IdleEvent, MailProvider, ProtocolError, IDLE_MAX_DURATION};
use jmail_store::{InsertOutcome, NewMessage, Store};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, watch};

/// 共享库句柄（rusqlite Connection !Sync → Mutex 包装）。
pub type Db = Arc<Mutex<Store>>;

/// 同步错误。
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("protocol: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("store: {0}")]
    Store(#[from] jmail_store::StoreError),
    #[error("db poisoned: {0}")]
    DbPoison(String),
    #[error("配置缺失: {0}")]
    Config(String),
}

/// 同步进度事件（tokio mpsc → 门面 UniFFI 回调）。
/// 开发阶段 接线（相关改进 规则执行链）：`message_id` = 新邮件落库 rowid（仅
/// `MessageFetched` 逐封事件携带；门面据此在新邮件上应用过滤规则，
/// 汇总型 MessageFetched（IDLE 批量口径）恒 None）。内部类型，非 FFI 面。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEvent {
    pub account_id: i64,
    pub kind: SyncEventKind,
    pub folder: Option<String>,
    pub detail: String,
    /// 新邮件落库 rowid（开发阶段；非逐封事件 = None）。
    pub message_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEventKind {
    Started,
    /// 相关改进：单夹开始同步（SELECT 之前 emit）——状态栏/进度子窗
    /// 「正在收取 <夹>」的及时性事件源（旧实现夹开始无事件，显示上一夹）。
    /// FFI 面经 `SyncEventRecord.kind`（String，`format!("{:?}")`）透传为
    /// `"FolderStarted"`，字符串字段无需重生成 UniFFI。
    FolderStarted,
    FolderSynced,
    MessageFetched,
    Completed,
    Failed,
    /// 开发阶段 相关改进：用户取消（已拉取数据一致落库；编排据此推进下一账号）。
    Cancelled,
    /// 开发阶段 开发阶段#1：pending sync_op 回放执行完成（detail 含 done/failed/retried 统计）。
    OpsReplayed,
}

/// 相关改进：单夹同步阶段结果（供 full_sync 分派事件）。
enum FolderSyncResult {
    Synced { pulled: u64 },
    Empty,
    Cancelled,
}

/// 相关改进：整夹 FETCH 分块大小——大夹一次性 `FETCH 1:*` 可被慢滴流
/// 拖任意久且无进度；按块拉取，每块 emit 一次 `MessageFetched` 汇总进度
/// （message_id=None，与 IDLE 批量口径同形），行为兼容（单块失败即当轮
/// 夹失败，已拉块逐条落库、重试幂等）。
const FETCH_CHUNK_SIZE: usize = 50;

/// 相关改进：按 LIST delimiter 取 wire 名末段（NIL/空分隔符 = 整名为叶）。
fn wire_leaf<'a>(name: &'a str, delimiter: Option<&str>) -> &'a str {
    match delimiter.filter(|d| !d.is_empty()) {
        Some(d) => name.rsplit_once(d).map(|(_, leaf)| leaf).unwrap_or(name),
        None => name,
    }
}

/// 父路径 = 去掉末段的完整前缀；根夹/末段为空返回 None。
fn parent_wire_name(name: &str, delimiter: Option<&str>) -> Option<String> {
    let d = delimiter.filter(|d| !d.is_empty())?;
    let (parent, leaf) = name.rsplit_once(d)?;
    if parent.is_empty() || leaf.is_empty() {
        None
    } else {
        Some(parent.to_string())
    }
}

/// B 修复：仅「服务器正常响应但该封无正文」按缺失处理（保持 header-only 语义）；
/// 超时/断线/畸形 literal 等协议错误返回 false → 调用方上抛（不再 `.ok()` 吞）。
fn is_missing_body_err(e: &ProtocolError) -> bool {
    match e {
        ProtocolError::NotFound(_) => true,
        ProtocolError::Proto(m) => m.contains("响应未含 BODY"),
        _ => false,
    }
}

/// 展示名：特殊夹用本地化固定名；普通夹只取名解码后的末段叶名。
fn folder_display_name(f: &jmail_protocol::RemoteFolder) -> String {
    if let Some(u) = f.special_use {
        return match u {
            jmail_model::SpecialUse::Inbox => "收件箱",
            jmail_model::SpecialUse::Sent => "已发送",
            jmail_model::SpecialUse::Drafts => "草稿箱",
            jmail_model::SpecialUse::Trash => "已删除",
            jmail_model::SpecialUse::Junk => "垃圾邮件",
            jmail_model::SpecialUse::Archive => "归档",
            jmail_model::SpecialUse::All => "所有邮件",
            jmail_model::SpecialUse::Flagged => "已加星标",
            jmail_model::SpecialUse::Important => "重要",
        }
        .to_string();
    }
    jmail_mail::decode_modified_utf7(wire_leaf(&f.name, f.delimiter.as_deref()))
}

/// 缺失父路径补建虚拟容器（不可 SELECT、不抓取），递归到根；
/// 已存在（真实 LIST 夹或旧虚拟容器）则直接复用其 id。
fn ensure_parent_folder(
    db: &Store,
    account_id: i64,
    wire: &str,
    delimiter: &str,
    by_name: &mut std::collections::HashMap<String, i64>,
    sort_order: i64,
) -> Result<i64, SyncError> {
    if let Some(id) = by_name.get(wire) {
        return Ok(*id);
    }
    let display = jmail_mail::decode_modified_utf7(wire_leaf(wire, Some(delimiter)));
    let parent_id = match parent_wire_name(wire, Some(delimiter)) {
        Some(p) => Some(ensure_parent_folder(db, account_id, &p, delimiter, by_name, sort_order)?),
        None => None,
    };
    let id = db.upsert_folder_full(
        account_id,
        wire,
        &display,
        None,
        sort_order,
        parent_id,
        Some(delimiter),
        false,
        false,
    )?;
    by_name.insert(wire.to_string(), id);
    Ok(id)
}
/// 重登录凭据（IDLE 断线重连用；从 KeyStore 解出后注入，DB/日志零落地）。
#[derive(Debug, Clone)]
pub struct LoginCreds {
    pub username: String,
    pub secret: String,
    pub xoauth2: bool,
}

/// 同步引擎。
pub struct SyncEngine<'a, P: MailProvider> {
    pub provider: &'a mut P,
    pub db: Db,
    pub account_id: i64,
    /// 首同步窗口（02 §5.2：默认近 90 天 / 批次 500 封口径，开发阶段 以封数截断）。
    pub first_sync_limit: u32,
    pub events: mpsc::UnboundedSender<SyncEvent>,
    pub creds: Option<LoginCreds>,
    /// blob 存储句柄（开发阶段 HTML part 落 blobs；None = 测试态不存 HTML）。
    pub blob: Option<std::sync::Arc<jmail_store::BlobStore>>,
    /// 开发阶段 相关改进：取消旗标（门面注册；Some = 支持取消。AtomicBool 置位后
    /// full_sync 在文件夹/消息边界安全终止——已拉取数据逐条落库，无半写）。
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// P1-8：本机接收域（账号地址域名；`Authentication-Results` 的 authserv-id
    /// 校验基准）。空 = 不施加域名约束（测试态）。
    pub receiver_domains: Vec<String>,
    /// T2（相关改进 收信窗口生效）：账户设置的收信窗口天数。
    /// `0` 或 `>=36500` = 全量；`30`/`90` = 近 N 天。**只**在首同步（新文件夹/
    /// 新 generation）转成 IMAP `SINCE` 裁剪；增量（last_uid 之后）永不裁剪。
    /// 默认 0 = 不裁剪（未注入账户窗口 → 保持既有「最近 N 封」行为）。
    pub sync_window_days: i64,
    /// P5（相关改进）：OAuth2 内存会话（access token + 过期时刻）。
    /// `auth_type=oauth2` 账户由 [`SyncEngine::login_with_oauth`] 填充；
    /// 密码/授权码账户恒为空（access token 不落 DB、不落日志，07 §6）。
    pub oauth: OAuthSession,
}

impl<'a, P: MailProvider> SyncEngine<'a, P> {
    pub fn new(
        provider: &'a mut P,
        db: Db,
        account_id: i64,
        events: mpsc::UnboundedSender<SyncEvent>,
    ) -> Self {
        Self {
            provider,
            db,
            account_id,
            first_sync_limit: 500,
            events,
            creds: None,
            blob: None,
            cancel: None,
            receiver_domains: Vec::new(),
            sync_window_days: 0,
            oauth: OAuthSession::default(),
        }
    }

    /// 开发阶段 相关改进：取消是否已请求（每次检查 = 一次原子 load，开销可忽略）。
    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false)
    }

    fn emit(&self, kind: SyncEventKind, folder: Option<String>, detail: impl Into<String>) {
        let _ = self.events.send(SyncEvent {
            account_id: self.account_id,
            kind,
            folder,
            detail: detail.into(),
            message_id: None,
        });
    }

    /// 开发阶段：逐封新邮件事件（携带落库 rowid——门面规则引擎消费点）。
    fn emit_new_message(&self, folder: Option<String>, message_id: i64) {
        let _ = self.events.send(SyncEvent {
            account_id: self.account_id,
            kind: SyncEventKind::MessageFetched,
            folder,
            detail: format!("新邮件落库 #{message_id}"),
            message_id: Some(message_id),
        });
    }

    fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, Store>, SyncError> {
        self.db.lock().map_err(|e| SyncError::DbPoison(e.to_string()))
    }

    /// T2（相关改进）：首同步的**时间窗口**裁剪——把 `sync_window_days`
    /// 转成 IMAP `SINCE` 求窗口内最小 uid，与封数窗口取「更严者」。
    ///
    /// 契约：
    /// - `0` 或 `>=36500` → 全量（`imap_since_date` 返回 None，直回封数窗口）；
    /// - `30`/`90` → 近 N 天：`from = max(封数窗口起点, SINCE 命中最小 uid)`；
    /// - SINCE 零命中（`Ok(None)`）→ 该夹本轮不拉历史（返回 `max_uid+1`，
    ///   进度仍推进到 `max_uid`，下次按增量续拉）；
    /// - 提供方不支持/检索失败 → **不裁剪**，按封数窗口继续（窗口裁剪绝不把
    ///   同步搞挂；错误原文进事件 detail）。
    ///
    /// 只在非增量路径被调用——增量按 last_uid 续拉，天然不受窗口影响。
    async fn apply_since_window(
        &mut self,
        folder: &str,
        count_from: u32,
        max_uid: u32,
    ) -> Result<u32, SyncError> {
        let Some(since) = imap_since_date(self.sync_window_days, jmail_model::now_epoch_ms()) else {
            return Ok(count_from); // 全量口径：不裁剪
        };
        match self.provider.first_uid_since(folder, &since).await {
            Ok(Some(min_uid)) => {
                let from = apply_since_uid(count_from, max_uid, Some(min_uid));
                if from > count_from && from <= max_uid {
                    self.emit(
                        SyncEventKind::FolderSynced,
                        Some(folder.to_string()),
                        format!(
                            "首同步窗口：近 {} 天（SINCE {since}）→ 起始 uid {from}（跳过更早存量）",
                            self.sync_window_days
                        ),
                    );
                }
                Ok(from)
            }
            Ok(None) => {
                self.emit(
                    SyncEventKind::FolderSynced,
                    Some(folder.to_string()),
                    format!(
                        "首同步窗口：近 {} 天（SINCE {since}）内无邮件 → 跳过该夹历史存量",
                        self.sync_window_days
                    ),
                );
                Ok(apply_since_uid(count_from, max_uid, None))
            }
            Err(e) => {
                self.emit(
                    SyncEventKind::FolderSynced,
                    Some(folder.to_string()),
                    format!(
                        "收信窗口不可用（{e}）：回退最近 {} 封口径",
                        self.first_sync_limit
                    ),
                );
                Ok(count_from)
            }
        }
    }

    /// 全量首同步 + 增量（UIDVALIDITY 相等时按 last_uid+1 续拉，07 §3.2）。
    /// 开发阶段 相关改进：每个文件夹边界与消息批次检查取消旗标——取消时已拉取数据
    /// 已逐条一致落库（单条 insert 原子），返回已完成 Outcome（pulledNew 等）。
    pub async fn full_sync(&mut self) -> Result<outcome::Outcome, SyncError> {
        self.emit(SyncEventKind::Started, None, "full_sync 开始");
        let mut outcome = outcome::Outcome::default();
        // P0（0.8.21）：取消旗标注入 provider——ImapClient 在 literal 读循环每个
        // chunk 前/后检查，取消后 ≤1 chunk（或 3s 空闲超时）内中断大 literal 读取。
        if let Some(c) = self.cancel.clone() {
            self.provider.set_cancel_flag(Some(c));
        }
        // 开发阶段 相关改进：同步开头清一次同 special_use 存量重复行
        //（历史双「归档」形态；幂等，无重复时零开销）。
        {
            let db = self.lock_db()?;
            let merged = db.dedupe_special_use_folders(self.account_id)?;
            if merged > 0 {
                self.emit(SyncEventKind::FolderSynced, None, format!("归档去重：合并 {merged} 个重复文件夹"));
            }
        }
        let folders = self.provider.list_folders().await?;
        let folder_count = folders.len();
        // 相关改进 阶段一：LIST 后先全量落库所有文件夹（含 special_use），
        // 再做抓取——单夹 SELECT/FETCH 失败不会导致后续标准夹/自定义夹缺行。
        let mut folder_ids: Vec<i64> = Vec::with_capacity(folder_count);
        for (i, f) in folders.iter().enumerate() {
            // 相关改进：LIST 返回的 mailbox 名是 RFC 3501 modified UTF-7
            // 原编码（remote_name 原样入库，SELECT/EXAMINE 协议操作仍用它）；
            // 相关改进：普通夹 display_name = 解码后的末段叶名（层次子夹只显
            // 叶名，不显示全路径）；特殊夹用本地化固定名；delimiter 与
            // Noselect/Noinferiors 标志一并落库。
            let display = folder_display_name(f);
            let folder_id = {
                let db = self.lock_db()?;
                db.upsert_folder_full(
                    self.account_id,
                    &f.name,
                    &display,
                    f.special_use,
                    i as i64,
                    None,
                    f.delimiter.as_deref(),
                    f.is_selectable(),
                    f.is_noinferiors(),
                )?
            };
            // 开发阶段 相关改进 → 相关改进 白名单收窄：仅归档夹参与合并去重
            //（五默认夹 \Inbox/\Drafts/\Sent/\Trash/\Junk 永不合并——P0 回归
            // 教训；且 merge_folders 内置 is_protected 保险丝双保险）。
            if f.special_use == Some(jmail_model::SpecialUse::Archive) {
                let others = {
                    let db = self.lock_db()?;
                    db.list_other_folder_ids_by_special_use(
                        self.account_id,
                        jmail_model::SpecialUse::Archive,
                        folder_id,
                    )?
                };
                for dup_id in others {
                    let db = self.lock_db()?;
                    db.merge_folders(folder_id, dup_id)?;
                }
            }
            folder_ids.push(folder_id);
        }
        // 相关改进 阶段一·建树：全部 LIST 行先落库（父可能后到），再按各夹
        // LIST delimiter 拆 wire 全名计算 parent_id；父缺失补建 Noselect 虚拟容器。
        {
            let db = self.lock_db()?;
            let mut by_name: std::collections::HashMap<String, i64> = db
                .list_folders(self.account_id)?
                .into_iter()
                .map(|f| (f.remote_name, f.id))
                .collect();
            for (i, f) in folders.iter().enumerate() {
                let parent_id = match parent_wire_name(&f.name, f.delimiter.as_deref()) {
                    Some(parent_wire) => {
                        let delim = f.delimiter.as_deref().unwrap_or("");
                        Some(ensure_parent_folder(
                            &db,
                            self.account_id,
                            &parent_wire,
                            delim,
                            &mut by_name,
                            i as i64,
                        )?)
                    }
                    None => None,
                };
                db.set_folder_parent(folder_ids[i], parent_id)?;
                by_name.insert(f.name.clone(), folder_ids[i]);
            }
        }
        // 阶段二：逐夹抓取。单夹失败隔离：记录事件 → 用 creds 重连 → 自动重试一次；
        // 重试后仍失败则继续其余夹，该夹保持 is_synced=false（下一轮 full_sync 可重试）。
        //
        // P0（0.8.21）：部分夹失败不再拖垮整个账户——只要本轮有夹成功（或成功走完），
        // full_sync 返回 Ok(outcome)（outcome.folders_failed 记失败夹数；失败明细经
        // Failed 事件含夹名可见，`sync_account` 因此返回成功 → 添加账号流程不会被
        // 一两个大邮件夹拖成「添加账号失败」）。仅当本轮没有任何夹成功（离线/凭据
        // 失效等整体失败）才保持 Err。
        let mut failures: Vec<String> = Vec::new();
        let mut completed_folders: usize = 0;
        let mut connection_dead = false;
        for (i, f) in folders.iter().enumerate() {
            if self.cancelled() {
                self.emit(
                    SyncEventKind::Cancelled,
                    None,
                    format!("用户取消（已完成 {i}/{folder_count} 文件夹；已拉取数据已落库）"),
                );
                return Ok(outcome);
            }
            let folder_id = folder_ids[i];
            // 相关改进：\Noselect 节点仅作容器——不 SELECT、不抓取。
            if !f.is_selectable() {
                self.emit(
                    SyncEventKind::FolderSynced,
                    Some(f.name.clone()),
                    format!("文件夹 {}/{}：Noselect 容器，跳过抓取", i + 1, folder_count),
                );
                completed_folders += 1;
                continue;
            }
            let name = jmail_mail::decode_modified_utf7(&f.name);
            // 相关改进：夹开始事件（Noselect 判断之后、SELECT 之前 emit）——
            // 状态栏/进度窗「正在收取 X」按真实夹名推进的事件源。
            self.emit(
                SyncEventKind::FolderStarted,
                Some(f.name.clone()),
                format!("文件夹 {}/{}：开始同步 {name}", i + 1, folder_count),
            );
            let mut result = self.sync_one_folder(f, folder_id, &mut outcome).await;
            // 第一次失败：重连 + 自动重试一次（瞬时断线/协议错通常一次即恢复）。
            if let Err(e) = &result {
                // 用户取消（含大 literal 读取中途取消）：不重连不重试，直接收敛。
                if self.cancelled() {
                    self.emit(
                        SyncEventKind::Cancelled,
                        None,
                        format!("用户取消：文件夹 {name} 读取中断（已拉取数据已落库）"),
                    );
                    return Ok(outcome);
                }
                let first = e.to_string();
                self.emit(
                    SyncEventKind::Failed,
                    Some(f.name.clone()),
                    format!("文件夹 {name} 同步失败：{first}；重连后自动重试一次"),
                );
                match self.reconnect_provider().await {
                    Ok(()) => {
                        result = self.sync_one_folder(f, folder_id, &mut outcome).await;
                    }
                    Err(re) => {
                        self.emit(
                            SyncEventKind::Failed,
                            Some(f.name.clone()),
                            format!("文件夹 {name} 重连失败：{re}；跳过该夹"),
                        );
                        failures.push(format!("{name}: {first}；重连失败: {re}"));
                        connection_dead = true;
                        break;
                    }
                }
            }
            match result {
                Ok(FolderSyncResult::Synced { pulled }) => {
                    completed_folders += 1;
                    self.emit(
                        SyncEventKind::FolderSynced,
                        Some(f.name.clone()),
                        format!("文件夹 {}/{}：拉新 {pulled}", i + 1, folder_count),
                    );
                }
                Ok(FolderSyncResult::Empty) => {
                    completed_folders += 1;
                }
                Ok(FolderSyncResult::Cancelled) => return Ok(outcome),
                Err(e) => {
                    // 自动重试期间用户取消 → 同样直接收敛（不记失败夹）。
                    if self.cancelled() {
                        self.emit(
                            SyncEventKind::Cancelled,
                            None,
                            format!("用户取消：文件夹 {name} 读取中断（已拉取数据已落库）"),
                        );
                        return Ok(outcome);
                    }
                    // 自动重试后仍失败：记录并重连继续其余夹；该夹 is_synced 保持 false。
                    self.emit(
                        SyncEventKind::Failed,
                        Some(f.name.clone()),
                        format!(
                            "文件夹 {name} 同步失败（自动重试一次后仍失败）：{e}；继续其余夹，该夹可重试"
                        ),
                    );
                    failures.push(format!("{name}: {e}"));
                    if let Err(re) = self.reconnect_provider().await {
                        failures.push(format!("重连失败: {re}"));
                        connection_dead = true;
                        break;
                    }
                }
            }
        }
        if !failures.is_empty() {
            let failed = failures.len();
            let msg = format!("{failed} 个文件夹同步失败：{}", failures.join("；"));
            self.emit(
                SyncEventKind::Failed,
                None,
                format!("本轮文件夹部分失败（其余夹已完成）：{msg}"),
            );
            // 部分夹失败仍需跑存量 base64 修复（否则早退会把修复整段跳过）；
            // 修复自身失败只记事件，不覆盖本轮文件夹错误。
            match self.repair_legacy_base64_bodies().await {
                Ok(n) if n > 0 => self.emit(
                    SyncEventKind::FolderSynced,
                    None,
                    format!("存量 base64 正文修复：{n} 封（按远端外层头 CTE 核验）"),
                ),
                Ok(_) => {}
                Err(e) => self.emit(
                    SyncEventKind::Failed,
                    None,
                    format!("存量 base64 正文修复失败：{e}"),
                ),
            }
            outcome.folders_failed = failed as u32;
            if completed_folders == 0 {
                // 本轮没有任何夹成功（离线/凭据失效等整体失败）——保持 Err 语义。
                return Err(SyncError::Protocol(ProtocolError::Proto(msg)));
            }
            if connection_dead {
                // 连接已不可用：跳过 sync_op 回放（留待下一轮），账户本轮仍按部分成功返回。
                self.emit(
                    SyncEventKind::Failed,
                    None,
                    format!("本轮连接不可用，跳过 sync_op 回放；{msg}"),
                );
                self.emit(
                    SyncEventKind::Completed,
                    None,
                    format!(
                        "部分完成：拉新 {} 封；{failed} 个文件夹失败（可重试）",
                        outcome.pulled_new
                    ),
                );
                return Ok(outcome);
            }
        }
        // 探针 P-01（相关改进 排查，2026-12-12）：replay 开始
        if cfg!(debug_assertions) {
            eprintln!("[JMAIL-PROBE] replay-start account={} folder_count={}", self.account_id, folder_count);
        }
        // 开发阶段 开发阶段#1：同步收尾回放 pending sync_op（UID STORE FLAGS 上行；
        // 在 Completed 事件前执行——本轮网络会话即回放，无需等待下一轮）。
        let ops = self.replay_pending_ops().await?;
        outcome.ops_done = ops.done;
        outcome.ops_failed = ops.failed;
        outcome.ops_retried = ops.retried;
        if ops.done + ops.failed + ops.retried > 0 {
            self.emit(
                SyncEventKind::OpsReplayed,
                None,
                format!("sync_op 回放：成功 {} / 失败 {} / 退避 {}", ops.done, ops.failed, ops.retried),
            );
        }
        // base64-body-rc 存量修复（一次）：已入库的裸 base64 body_text 不会随新
        // 拉取自动纠正——按远端外层头核验 CTE 后重解码回写；失败不影响本轮同步。
        match self.repair_legacy_base64_bodies().await {
            Ok(n) if n > 0 => self.emit(
                SyncEventKind::FolderSynced,
                None,
                format!("存量 base64 正文修复：{n} 封（按远端外层头 CTE 核验）"),
            ),
            Ok(_) => {}
            Err(e) => self.emit(
                SyncEventKind::Failed,
                None,
                format!("存量 base64 正文修复失败：{e}"),
            ),
        }
        self.emit(
            SyncEventKind::Completed,
            None,
            format!(
                "全量完成：拉新 {} 封{}{}",
                outcome.pulled_new,
                if ops.done + ops.failed + ops.retried > 0 {
                    format!("；上推 {} 条", ops.done)
                } else {
                    String::new()
                },
                if outcome.folders_failed > 0 {
                    format!("；{} 个文件夹失败（可重试）", outcome.folders_failed)
                } else {
                    String::new()
                }
            ),
        );
        Ok(outcome)
    }

    /// base64-body-rc 存量修复（按账户幂等完成标记
    /// `legacy_base64_body_repair:<account_id>=v2`）：
    /// 已入库 body_text 命中 base64 **形状**候选（`looks_like_base64_body_text`）的行，
    /// 逐封 SELECT 夹 + 按同 UID 重新取远端 `BODY[HEADER]` 与 `BODY[TEXT]`；
    /// 仅当远端外层头 CTE 为 base64/QP、重解文本与库内不同且非空才回写
    /// （`text_from_body_section_with_headers`）。旧库不存 header 列，远端头是唯一依据；
    /// 外层头缺失/CTE 非编码传输 → 原文不动（不做无条件猜 base64）。
    /// 令牌语义：只有全部候选都得到终态（成功回写 / 核验无需改）才写 `v2`；
    /// 网络错误、header/body 缺失、UIDVALIDITY 不符等未决项一律保留未完成标记，
    /// 下一轮 full_sync 继续重试。**注意 `v1` 是 0.8.14 的旧令牌（无候选也写）**——
    /// 升级到 v2 后旧库会重新扫描一次。
    pub async fn repair_legacy_base64_bodies(&mut self) -> Result<usize, SyncError> {
        const DONE: &str = "v2";
        // 按账户隔离：meta 是库级表；多账户共库时旧实现用全局键，先同步的
        // 账户会把全局令牌置位 → 其它账户的旧行永久不再扫描。
        let meta_key = format!("legacy_base64_body_repair:{}", self.account_id);
        {
            let db = self.lock_db()?;
            if db.meta_get(&meta_key)?.as_deref() == Some(DONE) {
                return Ok(0);
            }
        }
        let candidates = {
            let db = self.lock_db()?;
            db.list_legacy_base64_body_candidates(self.account_id)?
        };
        let total = candidates.len();
        let mut fixed = 0usize;
        let mut noop = 0usize;
        let mut unresolved = 0usize;
        let mut reasons: std::collections::BTreeMap<&'static str, usize> =
            std::collections::BTreeMap::new();
        // 相关改进：按文件夹分组批量取——旧实现逐候选 `SELECT`，同一夹
        // 多个候选会连续 SELECT，0.8.15 测试通道 实测触发服务端断连（select_failed
        // 208/245）。逐夹策略：每个夹只 SELECT 一次（uidvalidity 夹级校验一次），
        // 夹内候选逐封取 header/body 重解；SELECT 失败计到该夹全部候选
        // （诊断口径不变），未决候选保留 pending 下轮重试（令牌语义不变）。
        let mut groups: std::collections::BTreeMap<i64, Vec<(i64, u32, i64, String)>> =
            std::collections::BTreeMap::new();
        for (id, folder_id, uid, uidvalidity, stored) in candidates {
            // store 侧 uid 列为 i64；provider trait（jmail-protocol）fetch_envelope/fetch_body 收 u32，
            // 此处收窄（候选查询已过滤 uid > 0，非负安全）。
            groups.entry(folder_id).or_default().push((id, uid as u32, uidvalidity, stored));
        }
        for (folder_id, items) in groups {
            let folder = {
                let db = self.lock_db()?;
                db.get_folder(folder_id)?
            };
            let Some(folder) = folder else {
                unresolved += items.len();
                for _ in 0..items.len() {
                    *reasons.entry("folder_missing").or_insert(0) += 1;
                }
                continue;
            };
            let sel = match self.provider.select(&folder.remote_name).await {
                Ok(s) => s,
                Err(_) => {
                    unresolved += items.len();
                    for _ in 0..items.len() {
                        *reasons.entry("select_failed").or_insert(0) += 1;
                    }
                    continue;
                }
            };
            if sel.uidvalidity as i64 != items[0].2 {
                unresolved += items.len();
                for _ in 0..items.len() {
                    *reasons.entry("uidvalidity_mismatch").or_insert(0) += 1;
                }
                continue;
            }
            for (id, uid, uidvalidity, stored) in items {
                if sel.uidvalidity as i64 != uidvalidity {
                    // 兜底：分组内候选代际（理论上同夹同代；防御性保留）。
                    unresolved += 1;
                    *reasons.entry("uidvalidity_mismatch").or_insert(0) += 1;
                    continue;
                }
                let header = match self.provider.fetch_envelope(&folder.remote_name, uid).await {
                    Ok(m) => m.header,
                    Err(_) => {
                        unresolved += 1;
                        *reasons.entry("header_fetch_failed").or_insert(0) += 1;
                        continue;
                    }
                };
                let Some(header) = header else {
                    unresolved += 1;
                    *reasons.entry("header_missing").or_insert(0) += 1;
                    continue;
                };
                let remote_body = match self.provider.fetch_body(&folder.remote_name, uid).await {
                    Ok(b) => b,
                    Err(_) => {
                        unresolved += 1;
                        *reasons.entry("body_fetch_failed").or_insert(0) += 1;
                        continue;
                    }
                };
                let decoded = jmail_mail::text_from_body_section_with_headers(&remote_body, &header);
                let remote_raw = String::from_utf8_lossy(&remote_body).trim().to_string();
                // 外层头未验证出编码传输（CTE 非 base64/QP 或无 MIME 上下文）时
                // 解码函数按原文返回；不把它当作可改写依据，保留原文（不误伤正常文本）。
                if decoded == remote_raw {
                    noop += 1;
                    continue;
                }
                if decoded == stored {
                    noop += 1;
                    continue;
                }
                if decoded.trim().is_empty() {
                    unresolved += 1;
                    *reasons.entry("decoded_empty").or_insert(0) += 1;
                    continue;
                }
                let db = self.lock_db()?;
                db.update_message_body(id, &decoded, "", jmail_model::FetchState::Full)?;
                fixed += 1;
            }
        }
        if unresolved == 0 {
            let db = self.lock_db()?;
            db.meta_set(&meta_key, DONE)?;
        }
        if total > 0 || unresolved > 0 {
            let reason_text = if reasons.is_empty() {
                "无".to_string()
            } else {
                reasons
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("，")
            };
            let detail = format!(
                "存量 base64 修复诊断：候选 {total}，成功 {fixed}，核验无需改 {noop}，未决 {unresolved}（{reason_text}）；{}",
                if unresolved == 0 { "全部终态，记 v2" } else { "保留未完成标记，下轮重试" }
            );
            self.emit(SyncEventKind::FolderSynced, None, detail);
            // 诊断日志（GUI 无控制台时仍可经事件流/日志采集观察）。
            eprintln!(
                "[JMAIL-REPAIR] legacy-base64 candidates={total} fixed={fixed} noop={noop} unresolved={unresolved} reasons={reason_text} meta={}",
                if unresolved == 0 { DONE } else { "pending" }
            );
        }
        Ok(fixed)
    }

    /// 相关改进：阶段二单夹同步（SELECT → 增量/首同步抓取 → 进度落库）。
    /// 任何错误向上返回，由 `full_sync` 隔离、重连并继续其余夹。
    async fn sync_one_folder(
        &mut self,
        f: &jmail_protocol::RemoteFolder,
        folder_id: i64,
        outcome: &mut outcome::Outcome,
    ) -> Result<FolderSyncResult, SyncError> {
        if !f.is_selectable() {
            return Ok(FolderSyncResult::Empty);
        }
        let sel = self.provider.select(&f.name).await?;
        let remote_uv = sel.uidvalidity as i64;
        let local = {
            let db = self.lock_db()?;
            db.get_folder(folder_id)?
        };
        let local_uv = local.as_ref().map(|x| x.uidvalidity).unwrap_or(0);
        let local_last_uid = local.as_ref().map(|x| x.last_uid).unwrap_or(0);

        // generation：UIDVALIDITY 不等且本地已有该代邮件 → 旧代置 orphaned + 全量重拉（增量同步）
        if local_uv != 0 && local_uv != remote_uv {
            let db = self.lock_db()?;
            let (n, _) = db.mark_orphaned_generation(folder_id, local_uv)?;
            outcome.orphaned += n as u64;
        }

        if sel.exists == 0 {
            let db = self.lock_db()?;
            db.update_folder_progress(folder_id, remote_uv, 0, sel.highest_modseq.unwrap_or(0) as i64, true)?;
            self.emit(SyncEventKind::FolderSynced, Some(f.name.clone()), "空文件夹");
            return Ok(FolderSyncResult::Empty);
        }
        let max_uid = if sel.uidnext > 1 { sel.uidnext - 1 } else { sel.exists };
        // 增量：last_uid+1 续拉；首同步（或新 generation）：UID 集合窗口（A 修复）
        let incremental = local_uv == remote_uv && local_last_uid > 0;
        let mut pulled = 0u64;
        if incremental {
            // T2：增量路径**不叠加**时间窗口（只按 last_uid 续拉，07 §3.2）
            let from = (local_last_uid as u32).saturating_add(1);
            if from <= max_uid {
                let uids: Vec<u32> = (from..=max_uid).collect();
                match self
                    .ingest_uids_chunked(f, folder_id, remote_uv, sel.highest_modseq, &uids, outcome, true)
                    .await?
                {
                    FolderSyncResult::Cancelled => return Ok(FolderSyncResult::Cancelled),
                    FolderSyncResult::Synced { pulled: p } => pulled = p,
                    FolderSyncResult::Empty => {}
                }
            }
        } else {
            let count_from = count_window_from(max_uid, self.first_sync_limit);
            let since = imap_since_date(self.sync_window_days, jmail_model::now_epoch_ms());
            match self.first_sync_uid_set(&f.name, count_from, max_uid, since.as_deref()).await? {
                Some(uids) => {
                    // A 修复主路径：只抓 SINCE/ALL 命中的 UID 集合（`UID FETCH 3,5,6`），
                    // 窗口外旧邮件（其 UID 落在 [min..max] 区间内）不再被 FETCH。
                    match self
                        .ingest_uids_chunked(f, folder_id, remote_uv, sel.highest_modseq, &uids, outcome, false)
                        .await?
                    {
                        FolderSyncResult::Cancelled => return Ok(FolderSyncResult::Cancelled),
                        FolderSyncResult::Synced { pulled: p } => pulled = p,
                        FolderSyncResult::Empty => {}
                    }
                }
                None => {
                    // 提供方不支持 UID 集合检索 → 保持旧「SINCE 最小 UID 起连续区间」口径。
                    let from = self.apply_since_window(&f.name, count_from, max_uid).await?;
                    if from <= max_uid {
                        let uids: Vec<u32> = (from..=max_uid).collect();
                        match self
                            .ingest_uids_chunked(f, folder_id, remote_uv, sel.highest_modseq, &uids, outcome, true)
                            .await?
                        {
                            FolderSyncResult::Cancelled => return Ok(FolderSyncResult::Cancelled),
                            FolderSyncResult::Synced { pulled: p } => pulled = p,
                            FolderSyncResult::Empty => {}
                        }
                    }
                }
            }
        }
        {
            let db = self.lock_db()?;
            db.update_folder_progress(
                folder_id,
                remote_uv,
                max_uid as i64,
                sel.highest_modseq.unwrap_or(0) as i64,
                true,
            )?;
            db.set_account_last_sync(self.account_id, jmail_model::now_epoch_ms())?;
        }
        Ok(FolderSyncResult::Synced { pulled })
    }

    /// 相关改进：整夹 UID 分块抓取 + 逐块落库（分块进度事件源）。
    /// `use_range_fetch=true` 走 `fetch_uid_range`/`fetch_body_range`（增量与
    /// 回退路径的连续区间，与旧口径逐 UID 一致）；false 走 `fetch_uid_set`/
    /// `fetch_body_set`（首同步 UID 集合路径，不引入集合外 UID）。
    /// 每块成功取回后 emit 一次 `MessageFetched`（message_id=None 汇总型，
    /// 与 IDLE 批量口径同形）分块进度；单块失败即当轮夹失败（错误上抛），
    /// 已拉块逐条落库、重试幂等。
    async fn ingest_uids_chunked(
        &mut self,
        f: &jmail_protocol::RemoteFolder,
        folder_id: i64,
        remote_uv: i64,
        highest_modseq: Option<u64>,
        uids: &[u32],
        outcome: &mut outcome::Outcome,
        use_range_fetch: bool,
    ) -> Result<FolderSyncResult, SyncError> {
        let mut pulled = 0u64;
        let total_chunks = uids.len().div_ceil(FETCH_CHUNK_SIZE);
        for (ci, chunk) in uids.chunks(FETCH_CHUNK_SIZE).enumerate() {
            if self.cancelled() {
                return Ok(FolderSyncResult::Cancelled);
            }
            let (from, to) = (chunk[0], *chunk.last().unwrap_or(chunk.first().unwrap()));
            let msgs = if use_range_fetch {
                self.provider.fetch_uid_range(&f.name, from, to).await?
            } else {
                self.provider.fetch_uid_set(&f.name, chunk).await?
            };
            let bodies: std::collections::HashMap<u32, Vec<u8>> = if use_range_fetch {
                self.provider
                    .fetch_body_range(&f.name, from, to)
                    .await?
                    .into_iter()
                    .collect()
            } else {
                self.provider
                    .fetch_body_set(&f.name, chunk)
                    .await?
                    .into_iter()
                    .collect()
            };
            // 分块进度（汇总型 MessageFetched，message_id=None——规则引擎只
            // 消费带 rowid 的逐封事件，不受影响）。
            self.emit(
                SyncEventKind::MessageFetched,
                Some(f.name.clone()),
                format!("分块 {}/{total_chunks}：已取 {} 封", ci + 1, chunk.len()),
            );
            match self
                .ingest_messages(
                    f,
                    folder_id,
                    remote_uv,
                    highest_modseq,
                    &msgs,
                    &bodies,
                    outcome,
                    to,
                )
                .await?
            {
                FolderSyncResult::Cancelled => return Ok(FolderSyncResult::Cancelled),
                FolderSyncResult::Synced { pulled: p } => pulled += p,
                FolderSyncResult::Empty => {}
            }
        }
        Ok(FolderSyncResult::Synced { pulled })
    }

    /// A 修复：首同步 UID 集合解析。
    ///
    /// - 有 SINCE 窗口（30/90 天）→ `uids_since` 命中全集；
    /// - 全量窗口（0/≥36500）→ `all_uids` 全量 UID 列表；
    /// - 两者都再按封数窗口（`count_from..=max_uid`）取交集并去重排序；
    /// - 提供方 Unsupported → 返回 `None`（调用方回退旧连续区间口径）；
    /// - 检索本身失败（超时/断线/协议错）→ **上抛**（不再像旧 `apply_since_window`
    ///   那样吞错回退封数窗口，避免把连接级故障静默掩盖）。
    async fn first_sync_uid_set(
        &mut self,
        folder: &str,
        count_from: u32,
        max_uid: u32,
        since: Option<&str>,
    ) -> Result<Option<Vec<u32>>, SyncError> {
        let search = match since {
            Some(date) => self.provider.uids_since(folder, date).await,
            None => self.provider.all_uids(folder).await,
        };
        let hits = match search {
            Ok(h) => h,
            Err(ProtocolError::Unsupported(_)) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut seen = std::collections::HashSet::new();
        let mut uids: Vec<u32> = hits
            .into_iter()
            .filter(|u| *u >= count_from && *u <= max_uid && seen.insert(*u))
            .collect();
        uids.sort_unstable();
        match since {
            Some(date) => {
                if uids.is_empty() {
                    self.emit(
                        SyncEventKind::FolderSynced,
                        Some(folder.to_string()),
                        format!(
                            "首同步窗口：近 {} 天（SINCE {date}）内无邮件 → 跳过该夹历史存量",
                            self.sync_window_days
                        ),
                    );
                } else {
                    self.emit(
                        SyncEventKind::FolderSynced,
                        Some(folder.to_string()),
                        format!(
                            "首同步窗口：近 {} 天（SINCE {date}）→ 命中 {} 封（UID 集合抓取）",
                            self.sync_window_days,
                            uids.len()
                        ),
                    );
                }
            }
            None => {
                self.emit(
                    SyncEventKind::FolderSynced,
                    Some(folder.to_string()),
                    format!("首同步全量窗口：UID 集合 {} 封", uids.len()),
                );
            }
        }
        Ok(Some(uids))
    }

    /// 已取回的一批消息落库（首同步/增量/回退共用）。返回本轮拉新数或取消。
    ///
    /// B 修复：`bodies` 缺该 UID 时逐封 `fetch_body`——仅「服务器正常响应但无
    /// 正文」按缺失处理（保持原 header-only 语义）；超时/断线/畸形 literal
    /// 等协议错误一律 `Err` 上抛（不再 `.ok()` 吞掉）。
    #[allow(clippy::too_many_arguments)]
    async fn ingest_messages(
        &mut self,
        f: &jmail_protocol::RemoteFolder,
        folder_id: i64,
        remote_uv: i64,
        highest_modseq: Option<u64>,
        msgs: &[jmail_protocol::FetchedMessage],
        bodies: &std::collections::HashMap<u32, Vec<u8>>,
        outcome: &mut outcome::Outcome,
        mut last_done_uid: u32,
    ) -> Result<FolderSyncResult, SyncError> {
        let mut pulled = 0u64;
        for fm in msgs {
            // 开发阶段 相关改进：消息边界取消点（已插入条目完整、未处理条目留待
            // 下次增量续拉——uid 窗口语义天然续传）
            if self.cancelled() {
                let fname = f.name.clone();
                self.emit(
                    SyncEventKind::Cancelled,
                    Some(fname.clone()),
                    format!("用户取消（{fname} 已拉取 {pulled} 封已落库）"),
                );
                // 文件夹进度标记本轮已同步到取消点（下次续拉 last_uid）
                {
                    let db = self.lock_db()?;
                    db.update_folder_progress(
                        folder_id,
                        remote_uv,
                        last_done_uid as i64,
                        highest_modseq.unwrap_or(0) as i64,
                        true,
                    )?;
                }
                return Ok(FolderSyncResult::Cancelled);
            }
            let body = match bodies.get(&fm.uid) {
                Some(b) => Some(b.clone()),
                None => match self.provider.fetch_body(&f.name, fm.uid).await {
                    Ok(b) => Some(b),
                    Err(e) if is_missing_body_err(&e) => None,
                    Err(e) => return Err(e.into()),
                },
            };
            // 开发阶段 缺口 #8：HTML part → zstd+AEAD blobs → body_html_ref
            let html_ref = body
                .as_deref()
                .and_then(|b| {
                    jmail_mail::html_from_body_section_with_headers(
                        b,
                        fm.header.as_deref().unwrap_or(&[]),
                    )
                })
                .and_then(|html| {
                    self.blob
                        .as_ref()
                        .and_then(|store| store.write(self.account_id, html.as_bytes()).ok())
                });
            let mut new = to_new_message(
                self.account_id,
                folder_id,
                remote_uv,
                fm,
                body.as_deref(),
                &self.receiver_domains,
            );
            new.body_html_ref = html_ref;
            let (ins, uid) = {
                let db = self.lock_db()?;
                let r = db.insert_message(&new)?;
                let uid = fm.uid;
                (r, uid)
            };
            match ins {
                InsertOutcome::Inserted(id) => {
                    pulled += 1;
                    // 即时累计：后续消息/单夹失败时已完成计数不丢。
                    outcome.pulled_new += 1;
                    if let Some(b) = &body {
                        let text = jmail_mail::text_from_body_section_with_headers(
                            b,
                            fm.header.as_deref().unwrap_or(&[]),
                        );
                        let atts = jmail_mail::extract_attachments(b);
                        let db = self.lock_db()?;
                        db.update_message_body(id, &text, "", FetchState::Full)?;
                        // 相关改进：附件元数据入库（attachment 表，
                        // part_path = IMAP BODY[part] 路径；正文不落 blob）
                        db.replace_attachments(id, &atts)?;
                    }
                    // 开发阶段：逐封新邮件事件（正文/附件就绪后发出；门面规则引擎
                    // 在 sync 收尾按这些 rowid 应用 incoming 过滤规则）。
                    self.emit_new_message(Some(f.name.clone()), id);
                }
                InsertOutcome::DedupFlagsUpdated(id) => {
                    outcome.flags_updated += 1;
                    let _ = id;
                }
            }
            let _ = uid;
            last_done_uid = fm.uid;
        }
        Ok(FolderSyncResult::Synced { pulled })
    }

    /// 相关改进：单夹失败后的重连 + 重认证（creds 不落日志）。
    async fn reconnect_provider(&mut self) -> Result<(), SyncError> {
        self.provider.connect().await?;
        if let Some(creds) = &self.creds {
            if creds.xoauth2 {
                self.provider.login_xoauth2(&creds.username, &creds.secret).await?;
            } else {
                self.provider.login(&creds.username, &creds.secret).await?;
            }
        }
        Ok(())
    }
    /// 开发阶段 开发阶段#1：pending sync_op 回放执行器（冲突回放 冲突表落地；开发阶段 仅决策
    /// 函数 + 入队，本轮补齐真实上推）。每个同步回合收尾调用一次（IDLE 增量
    /// 轮不回放——全量回合天然按账户节奏退避）。
    ///
    /// 语义（07 §3.4 / 冲突回放）：
    /// - `SyncOpType::Flags`：payload `{folder_id, uid, uidvalidity, flags}` →
    ///   `UID STORE <uid> (FLAGS.SILENT (<imap flags>))` **绝对替换**（payload 为
    ///   客户端权威全量位集；与 set_message_flags 本地先行语义对齐）。
    /// - 目标校验：folder 行仍在且 uidvalidity 同代，否则 **failed 不重试**
    ///   （decide_replay MarkFailed 分支）。
    /// - 传输失败：attempts+1 留 pending（≤5 次退避，`MAX_ATTEMPTS`）；达上限
    ///   转 failed。首个传输错误即终止本轮（退避到下一同步回合）。
    /// - 非 Flags 类型本轮不动（APPEND 上行随附件管道后续波接入，报告注明）。
    /// - 取消旗标在 op 边界检查（与拉取同口径）。
    pub async fn replay_pending_ops(&mut self) -> Result<outcome::OpStats, SyncError> {
        use jmail_model::{OpState, SyncOpType};
        let mut stats = outcome::OpStats::default();
        let mut selected: Option<String> = None;
        // 开发阶段-F9（相关改进⑬ 卡点 B 真凶行）：同轮「已尝试」集合——退避 op 留 pending
        // 会被下一轮取数重新捞出，不剔除则同一 op 一轮内连环重试直至烧穿
        // MAX_ATTEMPTS（原「失败即 return 整轮」恰好掩盖了该路径）。凡被下方
        // for 消费过的 op（done/failed/退避/死信/等待）一律登记，取数后剔除。
        let mut tried: std::collections::HashSet<i64> = std::collections::HashSet::new();
        // 开发阶段-F9：本轮 create 失败的远端名前缀——后代 create/move 依赖未收敛，
        // 本轮跳过等待（attempts 不涨，原注释「父夹失败子夹天然等待」的本意）；
        // **非后代**兄弟 op 照常上推——深度序只保证处理顺序、不表达依赖，原
        // 「首个传输错误 return 整轮」把同批兄弟（R1-R2 / R1-R2-R3，data-lb 实证
        // attempts=0 恒饿死）一并拖死，即「子夹永不收敛」卡点的真凶。
        let mut blocked_prefixes: Vec<String> = Vec::new();
        fn blocked_by_prefix(prefixes: &[String], name: &str) -> bool {
            prefixes
                .iter()
                .any(|p| name == p.as_str() || name.starts_with(&format!("{p}/")))
        }
        loop {
            let mut ops = {
                let db = self.lock_db()?;
                db.pending_sync_ops(self.account_id, crate::BATCH_SIZE as i64)?
            };
            ops.retain(|op| !tried.contains(&op.id));
            if ops.is_empty() {
                break;
            }
            // 相关改进⑪（开发阶段 追加修复）：回放按依赖序排——
            // ① create_folder 按远端名深度升序（父先子后：L1 → L1/L2 → L1/L2/L3；
            //    同深度按 id 稳定序），父夹失败即终止本轮 → 子夹天然「等待」
            //    （attempts 不涨、不丢），下轮父 Done 后子才上推；
            // ② move/copy_message 意图在全部 create 之后（依赖目标夹远端已存在）；
            // ③ Flags 无依赖垫底。
            ops.sort_by(|a, b| {
                fn cat_depth(op: &jmail_model::SyncOp) -> (u8, usize, i64) {
                    if op.op_type == SyncOpType::Flags {
                        return (2, 0, op.id);
                    }
                    let payload: serde_json::Value =
                        serde_json::from_str(&op.payload_json).unwrap_or(serde_json::Value::Null);
                    match payload.get("op").and_then(|v| v.as_str()) {
                        Some("create_folder") => {
                            let depth = payload
                                .get("remote_name")
                                .and_then(|v| v.as_str())
                                .map(|rn| rn.split('/').count())
                                .unwrap_or(0);
                            (0, depth, op.id)
                        }
                        Some("move_message") | Some("copy_message") => (1, 0, op.id),
                        _ => (3, 0, op.id),
                    }
                }
                cat_depth(a).cmp(&cat_depth(b))
            });
            let mut progressed = false;
            for op in ops {
                if self.cancelled() {
                    return Ok(stats);
                }
                // 开发阶段-F9：登记「本轮已尝试」——失败退避的 op 留 pending，若无此登记
                // 会在下一轮取数被重新捞出、同一轮内连环重试直至烧穿 MAX_ATTEMPTS。
                tried.insert(op.id);
                if op.op_type != SyncOpType::Flags {
                    // 相关改进⑪（开发阶段）：create_folder 意图回放（ADR v0.2b
                    // 离线容错闭环）——原回放器对非 Flags 一律 `continue`（死信），
                    // 本地先行新建的夹**永不上行** → 转移/复制到该夹远端 COPY
                    // 必被拒 `[NONEXISTENT] Folder not exist!`（项目负责人 副本实测：
                    // 111(INBOX/111)、222(其他文件夹/222) 均 isSynced=false 停滞）。
                    // 载荷 `{"op":"create_folder","remote_name","folder_id"}`；
                    // 其余 Append（邮件上行，附件管道后续波）维持跳过。
                    let payload: serde_json::Value =
                        serde_json::from_str(&op.payload_json).unwrap_or(serde_json::Value::Null);
                    let kind = payload.get("op").and_then(|v| v.as_str());
                    let is_create = kind == Some("create_folder");
                    // 开发阶段 追加：move/copy_message 意图同样不再死信——落下方公共段
                    // 回放（依赖 create 先收敛，排序已保证）；其余 Append（邮件
                    // 上行，附件管道后续波）维持跳过。
                    if !is_create && kind != Some("move_message") && kind != Some("copy_message") {
                        continue;
                    }
                    if is_create {
                        if op.attempts >= crate::MAX_ATTEMPTS {
                            let db = self.lock_db()?;
                            db.update_sync_op_state(
                                op.id,
                                OpState::Failed,
                                op.attempts,
                                Some(jmail_model::now_epoch_ms()),
                            )?;
                            stats.failed += 1;
                            progressed = true;
                            continue;
                        }
                        let rn = payload
                            .get("remote_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if rn.is_empty() {
                            let db = self.lock_db()?;
                            db.update_sync_op_state(
                                op.id,
                                OpState::Failed,
                                op.attempts,
                                Some(jmail_model::now_epoch_ms()),
                            )?;
                            stats.failed += 1;
                            progressed = true;
                            continue;
                        }
                        // 开发阶段-F9：祖先链已在本轮退避 → 本 op 等待下一轮（attempts 不涨）
                        if blocked_by_prefix(&blocked_prefixes, &rn) {
                            continue;
                        }
                    match self.provider.create_folder(&rn).await {
                        Ok(()) => {
                            let db = self.lock_db()?;
                            db.update_sync_op_state(
                                op.id,
                                OpState::Done,
                                op.attempts,
                                Some(jmail_model::now_epoch_ms()),
                            )?;
                            // 相关改进⑪ 追加：远端已确认落地 → 置 is_synced（单列，
                            // 不覆盖收取权威字段）。此前回放成功不动标志，本地先行
                            // 夹在收取轮 LIST 未刷出的窗口里恒 false（开发阶段 实证）。
                            // 开发阶段-F9：陈旧载荷防御——夹删除后 rowid 复用会让 payload
                            // folder_id 指向别夹（data-lb 实证 op106 folder_id=21 实为
                            // R1-R2-R3），远端名一致才置位，防误绿。
                            if let Some(fid) = payload.get("folder_id").and_then(|v| v.as_i64()) {
                                if db.get_folder(fid)?.map(|f| f.remote_name == rn).unwrap_or(false) {
                                    let _ = db.set_folder_synced(fid, true);
                                }
                            }
                            stats.done += 1;
                            progressed = true;
                        }
                        Err(e) => {
                            // 远端已存在（此前建过/人工建过）= 目标态已达成 → 幂等成功。
                            // 相关改进⑪ 追加修复（真凶行）：原 `contains("exist")` 裸匹配
                            // 把**失败**文案 "[NONEXISTENT] Folder not exist!" /
                            // "NONEXISTENT…" 一并误判为幂等成功 → op 假标 Done 永不
                            // 重试 → 项目负责人 双副本传播窗口内子夹建夹永久停滞（开发阶段 实测
                            // L2/L3 两轮收取后仍缺）。收窄：先排除「不存在」类文案，
                            // 才接受「已存在」类。
                            let low = e.to_string().to_ascii_lowercase();
                            let not_exists = low.contains("nonexist")
                                || low.contains("not exist")
                                || low.contains("doesn't exist")
                                || low.contains("does not exist")
                                || low.contains("no such");
                            let already_exists = low.contains("alreadyexists")
                                || low.contains("already exists")
                                || (low.contains("exist") && !not_exists);
                            if already_exists {
                                let db = self.lock_db()?;
                                db.update_sync_op_state(
                                    op.id,
                                    OpState::Done,
                                    op.attempts,
                                    Some(jmail_model::now_epoch_ms()),
                                )?;
                                // 幂等成功同样置位目标夹（远端确认存在；同上远端名守卫）
                                if let Some(fid) = payload.get("folder_id").and_then(|v| v.as_i64()) {
                                    if db.get_folder(fid)?.map(|f| f.remote_name == rn).unwrap_or(false) {
                                        let _ = db.set_folder_synced(fid, true);
                                    }
                                }
                                stats.done += 1;
                                progressed = true;
                            } else {
                                // 传输/服务端失败 → attempts+1；达上限转 failed，
                                // 否则留 pending 下轮退避重试。
                                // 开发阶段-F9（卡点 B 真凶行）：不再 `return` 终止整轮——
                                // 原口径让单个拒绝/超时的 create 把同轮后续 create、
                                // move/copy 与全部 Flags op 一并饿死（R1/T1 毒 op 三连
                                // 退避期间 R1-R2/R1-R2-R3 恒 attempts=0，data-lb 实证）。
                                // 改为：本 op 退避 + 后代链本轮前缀冻结，兄弟照常上推。
                                let attempts = op.attempts + 1;
                                let next_state = if attempts >= crate::MAX_ATTEMPTS {
                                    OpState::Failed
                                } else {
                                    OpState::Pending
                                };
                                let db = self.lock_db()?;
                                db.update_sync_op_state(
                                    op.id,
                                    next_state,
                                    attempts,
                                    if next_state == OpState::Failed {
                                        Some(jmail_model::now_epoch_ms())
                                    } else {
                                        None
                                    },
                                )?;
                                if next_state == OpState::Failed {
                                    stats.failed += 1;
                                } else {
                                    stats.retried += 1;
                                }
                                // 开发阶段-F9：登记失败前缀（后代本轮等待）+ 阻塞原文上浮
                                //（QQ 配额/策略类拒绝原文此前完全不可见——自测诊断依赖
                                // 它；持续拒绝者按既有 MAX_ATTEMPTS 预算自然转 failed）。
                                blocked_prefixes.push(rn.clone());
                                self.emit(
                                    SyncEventKind::OpsReplayed,
                                    None,
                                    format!("sync_op 回放受阻：CREATE {rn} 失败：{e}（已退避重试，不阻塞同轮其它操作）"),
                                );
                                progressed = true;
                                continue;
                            }
                        }
                    }
                    continue;
                    }
                    // 非 create（move/copy_message）落下方公共段
                }
                // ── 相关改进⑪（开发阶段 追加）：move/copy_message 意图回放 ──
                // 门面在目标夹未同步（本地先行夹，远端尚未落地）时不触网，本地
                // 立即落位 + 本类 op 入队（ADR v0.2b 推广）；此处在其依赖的
                // create_folder 全部收敛后执行：SELECT 源夹 → UID COPY 目标夹
                // → move 追加源夹 \Deleted+EXPUNGE；COPYUID 真实新 uid 尽力回写
                // （撞键忽略——下次同步按 Message-ID 去重收敛）。
                // 源件已被服务端清理（stale 文案）→ 本地已落位，直接 Done。
                let payload_mc: serde_json::Value =
                    serde_json::from_str(&op.payload_json).unwrap_or(serde_json::Value::Null);
                let op_kind = payload_mc.get("op").and_then(|v| v.as_str());
                if op_kind == Some("move_message") || op_kind == Some("copy_message") {
                    let is_move = op_kind == Some("move_message");
                    if op.attempts >= crate::MAX_ATTEMPTS {
                        let db = self.lock_db()?;
                        db.update_sync_op_state(
                            op.id,
                            OpState::Failed,
                            op.attempts,
                            Some(jmail_model::now_epoch_ms()),
                        )?;
                        stats.failed += 1;
                        progressed = true;
                        continue;
                    }
                    let mid = payload_mc.get("message_id").and_then(|v| v.as_i64());
                    let src = payload_mc
                        .get("source_remote")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let dst = payload_mc
                        .get("target_remote")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let uid = payload_mc.get("uid").and_then(|v| v.as_i64());
                    let (mid, uid) = match (mid, uid) {
                        (Some(m), Some(u)) if u > 0 && !src.is_empty() && !dst.is_empty() => (m, u as u32),
                        _ => {
                            // 载荷损坏 → 不可应用 → failed
                            let db = self.lock_db()?;
                            db.update_sync_op_state(
                                op.id,
                                OpState::Failed,
                                op.attempts,
                                Some(jmail_model::now_epoch_ms()),
                            )?;
                            stats.failed += 1;
                            progressed = true;
                            continue;
                        }
                    };
                    // 开发阶段-F9：目标夹祖先链已在本轮退避 → 本 op 等待下一轮
                    if blocked_by_prefix(&blocked_prefixes, &dst) {
                        continue;
                    }
                    let copied =
                        match Self::replay_copy_once(self.provider, &mut selected, &src, uid, &dst)
                            .await
                        {
                        Ok(cv) => Some(cv),
                        Err(copy_err) => {
                            let low = copy_err.to_string().to_ascii_lowercase();
                            // stale（QQ 反垃圾清理源件）：本地已落位 → 收敛 Done
                            let stale = low.contains("mails not exist")
                                || low.contains("maybe already deleted");
                            if stale {
                                let db = self.lock_db()?;
                                db.update_sync_op_state(
                                    op.id,
                                    OpState::Done,
                                    op.attempts,
                                    Some(jmail_model::now_epoch_ms()),
                                )?;
                                stats.done += 1;
                                progressed = true;
                                continue;
                            }
                            let not_target = low.contains("nonexist") || low.contains("not exist");
                            if !not_target {
                                // 传输/其他失败 → attempts+1 退避；本轮终止
                                let attempts = op.attempts + 1;
                                let next_state = if attempts >= crate::MAX_ATTEMPTS {
                                    OpState::Failed
                                } else {
                                    OpState::Pending
                                };
                                let db = self.lock_db()?;
                                db.update_sync_op_state(
                                    op.id,
                                    next_state,
                                    attempts,
                                    if next_state == OpState::Failed {
                                        Some(jmail_model::now_epoch_ms())
                                    } else {
                                        None
                                    },
                                )?;
                                if next_state == OpState::Failed {
                                    stats.failed += 1;
                                } else {
                                    stats.retried += 1;
                                }
                                // 开发阶段-F9：不再 return 整轮终止——登记目标前缀（同目标
                                // 后续 move 本轮等待，attempts 不涨），兄弟 op 照常上推；
                                // 失败原文上浮供诊断（此前 COPY 被拒原因不可见）。
                                blocked_prefixes.push(dst.clone());
                                self.emit(
                                    SyncEventKind::OpsReplayed,
                                    None,
                                    format!("sync_op 回放受阻：COPY {src}→{dst} 失败：{copy_err}（已退避重试，不阻塞同轮其它操作）"),
                                );
                                progressed = true;
                                continue;
                            }
                            // 目标夹远端缺（create 回放后仍未传播/被服务端清）→
                            // CREATE 后重试一次（幂等判定与 create 回放同口径）
                            match self.provider.create_folder(&dst).await {
                                Ok(()) => {
                                    if let Some(fid) =
                                        payload_mc.get("target_folder_id").and_then(|v| v.as_i64())
                                    {
                                        let db = self.lock_db()?;
                                        // 开发阶段-F9：远端名一致守卫（陈旧 rowid 载荷防御，
                                        // 同 create 回放口径）
                                        if db
                                            .get_folder(fid)?
                                            .map(|f| f.remote_name == dst)
                                            .unwrap_or(false)
                                        {
                                            let _ = db.set_folder_synced(fid, true);
                                        }
                                    }
                                }
                                Err(ce) => {
                                    let cl = ce.to_string().to_ascii_lowercase();
                                    let not_exists = cl.contains("nonexist")
                                        || cl.contains("not exist")
                                        || cl.contains("doesn't exist")
                                        || cl.contains("does not exist")
                                        || cl.contains("no such");
                                    let already = cl.contains("alreadyexists")
                                        || cl.contains("already exists")
                                        || (cl.contains("exist") && !not_exists);
                                    if !already {
                                        let attempts = op.attempts + 1;
                                        let next_state = if attempts >= crate::MAX_ATTEMPTS {
                                            OpState::Failed
                                        } else {
                                            OpState::Pending
                                        };
                                        let db = self.lock_db()?;
                                        db.update_sync_op_state(
                                            op.id,
                                            next_state,
                                            attempts,
                                            if next_state == OpState::Failed {
                                                Some(jmail_model::now_epoch_ms())
                                            } else {
                                                None
                                            },
                                        )?;
                                        if next_state == OpState::Failed {
                                            stats.failed += 1;
                                        } else {
                                            stats.retried += 1;
                                        }
                                        // 开发阶段-F9：不 return 整轮终止；登记目标前缀 + 上浮原文
                                        blocked_prefixes.push(dst.clone());
                                        self.emit(
                                            SyncEventKind::OpsReplayed,
                                            None,
                                            format!("sync_op 回放受阻：COPY 目标夹 CREATE {dst} 失败：{ce}（已退避重试，不阻塞同轮其它操作）"),
                                        );
                                        progressed = true;
                                        continue;
                                    }
                                }
                            }
                            match Self::replay_copy_once(self.provider, &mut selected, &src, uid, &dst)
                                .await
                            {
                                Ok(cv) => Some(cv),
                                Err(_) => {
                                    let attempts = op.attempts + 1;
                                    let next_state = if attempts >= crate::MAX_ATTEMPTS {
                                        OpState::Failed
                                    } else {
                                        OpState::Pending
                                    };
                                    let db = self.lock_db()?;
                                    db.update_sync_op_state(
                                        op.id,
                                        next_state,
                                        attempts,
                                        if next_state == OpState::Failed {
                                            Some(jmail_model::now_epoch_ms())
                                        } else {
                                            None
                                        },
                                    )?;
                                    if next_state == OpState::Failed {
                                        stats.failed += 1;
                                    } else {
                                        stats.retried += 1;
                                    }
                                    // 开发阶段-F9：不 return 整轮终止；登记目标前缀 + 上浮原文
                                    blocked_prefixes.push(dst.clone());
                                    self.emit(
                                        SyncEventKind::OpsReplayed,
                                        None,
                                        format!("sync_op 回放受阻：COPY {src}→{dst} 重试失败（已退避重试，不阻塞同轮其它操作）"),
                                    );
                                    progressed = true;
                                    continue;
                                }
                            }
                        }
                    };
                    // COPY 成功：move → 本地行落位（幂等——门面本地先行已迁移时
                    // 零行变化）+ uid 尽力回写 + 源夹清理（尽力而为）
                    if is_move {
                        if let Some(tfid) = payload_mc.get("target_folder_id").and_then(|v| v.as_i64()) {
                            let db = self.lock_db()?;
                            if let Err(e) = db.move_message_to_folder(mid, tfid) {
                                eprintln!("Jmail: move_op 回放本地落位失败（同步收敛）: {e}");
                            }
                        }
                    }
                    if let Some((_, cu)) = copied {
                        if cu > 0 {
                            let db = self.lock_db()?;
                            let _ = db.set_message_uid(mid, cu as i64);
                        }
                    }
                    if is_move {
                        if let Err(e) = self
                            .provider
                            .store_flags(&src, &uid.to_string(), "+FLAGS.SILENT (\\Deleted)")
                            .await
                        {
                            eprintln!("Jmail: move_op 回放源夹 \\Deleted 失败（忽略）: {e}");
                        }
                        if let Err(e) = self.provider.expunge_folder(&src).await {
                            eprintln!("Jmail: move_op 回放源夹 EXPUNGE 失败（忽略）: {e}");
                        }
                    }
                    {
                        let db = self.lock_db()?;
                        db.update_sync_op_state(
                            op.id,
                            OpState::Done,
                            op.attempts,
                            Some(jmail_model::now_epoch_ms()),
                        )?;
                    }
                    stats.done += 1;
                    progressed = true;
                    continue;
                }
                // 尝试预算耗尽 → failed（不再上推）
                if op.attempts >= crate::MAX_ATTEMPTS {
                    let db = self.lock_db()?;
                    db.update_sync_op_state(
                        op.id,
                        OpState::Failed,
                        op.attempts,
                        Some(jmail_model::now_epoch_ms()),
                    )?;
                    stats.failed += 1;
                    progressed = true;
                    continue;
                }
                let payload: serde_json::Value = serde_json::from_str(&op.payload_json)
                    .unwrap_or(serde_json::Value::Null);
                let folder_id = payload.get("folder_id").and_then(|v| v.as_i64());
                let uid = payload.get("uid").and_then(|v| v.as_i64());
                let uidvalidity = payload.get("uidvalidity").and_then(|v| v.as_i64());
                let flags = payload.get("flags").and_then(|v| v.as_i64()).unwrap_or(0);
                let (folder_id, uid, uidvalidity) = match (folder_id, uid, uidvalidity) {
                    (Some(f), Some(u), Some(uv)) => (f, u, uv),
                    _ => {
                        // 载荷损坏 → 不可应用 → failed
                        let db = self.lock_db()?;
                        db.update_sync_op_state(
                            op.id,
                            OpState::Failed,
                            op.attempts,
                            Some(jmail_model::now_epoch_ms()),
                        )?;
                        stats.failed += 1;
                        progressed = true;
                        continue;
                    }
                };
                // 冲突回放 目标存在性校验：(folder, uidvalidity) 仍匹配
                let folder = {
                    let db = self.lock_db()?;
                    db.get_folder(folder_id)?
                };
                let Some(f) = folder else {
                    if cfg!(debug_assertions) {
                        eprintln!("[JMAIL-PROBE] op-skip-folder op_id={} reason=folder-not-found folder_id={:?}", op.id, op.folder_id);
                    }
                    let db = self.lock_db()?;
                    db.update_sync_op_state(
                        op.id,
                        OpState::Failed,
                        op.attempts,
                        Some(jmail_model::now_epoch_ms()),
                    )?;
                    stats.failed += 1;
                    progressed = true;
                    continue;
                };
                if f.uidvalidity != uidvalidity {
                    if cfg!(debug_assertions) {
                        eprintln!("[JMAIL-PROBE] op-skip-uv op_id={} folder_name={} folder_uv={} payload_uv={}", op.id, f.remote_name, f.uidvalidity, uidvalidity);
                    }
                    // 代变更（UIDVALIDITY generation）→ 目标已不可寻址 → failed
                    let db = self.lock_db()?;
                    db.update_sync_op_state(
                        op.id,
                        OpState::Failed,
                        op.attempts,
                        Some(jmail_model::now_epoch_ms()),
                    )?;
                    stats.failed += 1;
                    progressed = true;
                    continue;
                }
                // 同文件夹只 SELECT 一次（store_flags 要求已选中）
                if selected.as_deref() != Some(f.remote_name.as_str()) {
                    self.provider.select(&f.remote_name).await?;
                    selected = Some(f.remote_name.clone());
                }
                let uid_set = uid.to_string();
                let query =
                    format!("FLAGS.SILENT ({})", jmail_model::msg_flags::to_imap(flags));
                match self.provider.store_flags(&f.remote_name, &uid_set, &query).await {
                    Ok(()) => {
                        let db = self.lock_db()?;
                        db.update_sync_op_state(
                            op.id,
                            OpState::Done,
                            op.attempts,
                            Some(jmail_model::now_epoch_ms()),
                        )?;
                        stats.done += 1;
                        progressed = true;
                    }
                    Err(_e) => {
                        // 传输失败 → attempts+1；达上限转 failed，否则留 pending
                        // 下轮退避重试；本轮即刻终止（避免对断线连接逐条硬试）。
                        let attempts = op.attempts + 1;
                        let next_state = if attempts >= crate::MAX_ATTEMPTS {
                            OpState::Failed
                        } else {
                            OpState::Pending
                        };
                        let db = self.lock_db()?;
                        db.update_sync_op_state(
                            op.id,
                            next_state,
                            attempts,
                            if next_state == OpState::Failed {
                                Some(jmail_model::now_epoch_ms())
                            } else {
                                None
                            },
                        )?;
                        if next_state == OpState::Failed {
                            stats.failed += 1;
                        } else {
                            stats.retried += 1;
                        }
                        return Ok(stats);
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        Ok(stats)
    }

    /// 相关改进⑪（开发阶段 追加）：move/copy 意图回放的单次 COPY 尝试——
    /// 同夹只 SELECT 一次（selected 复用与 Flags 回放同口径）；经 trait 面
    /// `copy_uid_with_copyuid`（ImapClient 委托固有方法供真实 COPYUID）。
    async fn replay_copy_once(
        provider: &mut P,
        selected: &mut Option<String>,
        src: &str,
        uid: u32,
        dst: &str,
    ) -> Result<(u32, u32), ProtocolError> {
        if selected.as_deref() != Some(src) {
            provider.select(src).await?;
            *selected = Some(src.to_string());
        }
        provider.copy_uid_with_copyuid(src, uid, dst).await
    }

    /// 单步 IDLE（07 §3.3）：事件或安静退出；Exists → 增量拉取新 UID。
    /// 29 分钟预算由调用方编排（此处 max_wait 即预算参数）。
    pub async fn idle_step(&mut self, folder_name: &str, max_wait: std::time::Duration) -> Result<IdleEvent, SyncError> {
        let ev = self.provider.idle_once(folder_name, max_wait).await?;
        if matches!(ev, IdleEvent::Exists(_)) {
            let db = self.lock_db()?;
            let folder = db
                .list_folders(self.account_id)?
                .into_iter()
                .find(|f| f.remote_name == folder_name);
            drop(db);
            if let Some(f) = folder {
                let from = (f.last_uid as u32).saturating_add(1);
                let sel = self.provider.select(folder_name).await?;
                let max_uid = if sel.uidnext > 1 { sel.uidnext - 1 } else { sel.exists };
                if from <= max_uid {
                    let msgs = self.provider.fetch_uid_range(folder_name, from, max_uid).await?;
                    // B 修复：批量正文失败不再吞错；错误上抛由 IDLE 循环退避重连。
                    let bodies: std::collections::HashMap<u32, Vec<u8>> = self
                        .provider
                        .fetch_body_range(folder_name, from, max_uid)
                        .await?
                        .into_iter()
                        .collect();
                    let mut pulled = 0u64;
                    for fm in msgs {
                        let body = match bodies.get(&fm.uid) {
                            Some(b) => Some(b.clone()),
                            None => match self.provider.fetch_body(folder_name, fm.uid).await {
                                Ok(b) => Some(b),
                                Err(e) if is_missing_body_err(&e) => None,
                                Err(e) => return Err(e.into()),
                            },
                        };
                        let html_ref = body
                            .as_deref()
                            .and_then(|b| {
                                jmail_mail::html_from_body_section_with_headers(
                                    b,
                                    fm.header.as_deref().unwrap_or(&[]),
                                )
                            })
                            .and_then(|html| {
                                self.blob
                                    .as_ref()
                                    .and_then(|store| store.write(self.account_id, html.as_bytes()).ok())
                            });
                        let mut new = to_new_message(
                            self.account_id,
                            f.id,
                            sel.uidvalidity as i64,
                            &fm,
                            body.as_deref(),
                            &self.receiver_domains,
                        );
                        new.body_html_ref = html_ref;
                        let db = self.lock_db()?;
                        if let InsertOutcome::Inserted(id) = db.insert_message(&new)? {
                            pulled += 1;
                            if let Some(b) = &body {
                                let text = jmail_mail::text_from_body_section_with_headers(
                                    b,
                                    fm.header.as_deref().unwrap_or(&[]),
                                );
                                let atts = jmail_mail::extract_attachments(b);
                                db.update_message_body(id, &text, "", FetchState::Full)?;
                                // 相关改进：IDLE 增量邮件附件元数据同步入库
                                db.replace_attachments(id, &atts)?;
                            }
                            // 开发阶段：IDLE 逐封新邮件事件（同 full_sync 口径）。
                            self.emit_new_message(Some(folder_name.to_string()), id);
                        }
                    }
                    let db = self.lock_db()?;
                    db.update_folder_progress(f.id, sel.uidvalidity as i64, max_uid as i64, sel.highest_modseq.unwrap_or(0) as i64, true)?;
                    self.emit(SyncEventKind::MessageFetched, Some(folder_name.to_string()), format!("IDLE 增量拉取 {pulled} 封"));
                }
            }
        }
        Ok(ev)
    }

    /// IDLE 实时通道循环（07 §3.3 完整骨架）：29 分钟预算 → 主动重发；IO 错误 →
    /// 退避重连（1s/5s/15s/1m 封顶 5 分钟）+ 重认证；shutdown 可从外部叫停。
    /// 返回自然退出（shutdown）前的错误计数。
    ///
    /// P1-7①：`shutdown` 与**等待本身**同时等（`tokio::select!`）——旧实现只在轮次
    /// 边界判定，`idle_once` 内部最长阻塞 29 分钟，`stop_idle` 后要等满预算才退；
    /// 现在停机信号到达即丢弃在途 IDLE 等待并秒级返回（连接随任务结束关闭，
    /// 未发 DONE 不影响后续重建连接）。
    pub async fn run_idle_loop(
        &mut self,
        folder_name: &str,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Result<u32, SyncError> {
        let mut failures: u32 = 0;
        loop {
            if *shutdown.borrow() {
                return Ok(failures);
            }
            let budget = if failures == 0 { IDLE_MAX_DURATION } else { std::time::Duration::from_secs(5) };
            // 在途 IDLE 等待 vs 停机信号：谁先到谁生效。
            let step = tokio::select! {
                biased;
                changed = shutdown.changed() => {
                    let _ = changed; // 通道关闭（门面丢弃句柄）同样视为停机
                    return Ok(failures);
                }
                r = self.idle_step(folder_name, budget) => r,
            };
            match step {
                Ok(_) => {
                    failures = 0;
                }
                Err(SyncError::Protocol(ProtocolError::Unsupported(_))) => {
                    // 无 IDLE 能力：交由调用方降级轮询（07 §3.3 限频降级）
                    return Err(SyncError::Protocol(ProtocolError::Unsupported("no IDLE".into())));
                }
                Err(e) => {
                    failures = failures.saturating_add(1);
                    self.emit(SyncEventKind::Failed, Some(folder_name.to_string()), format!("IDLE 断线：{e}；退避重连"));
                    // 退避睡眠同样可被停机打断（否则 stop 要等满退避阶梯）
                    tokio::select! {
                        biased;
                        _ = shutdown.changed() => return Ok(failures),
                        _ = tokio::time::sleep(std::time::Duration::from_millis(
                            jmail_protocol::idle_reconnect_backoff_ms(failures),
                        )) => {}
                    }
                    // 重连 + 重认证（凭证不落日志）
                    self.provider.connect().await?;
                    if let Some(creds) = &self.creds {
                        if creds.xoauth2 {
                            self.provider.login_xoauth2(&creds.username, &creds.secret).await?;
                        } else {
                            self.provider.login(&creds.username, &creds.secret).await?;
                        }
                    }
                    self.provider.select(folder_name).await?;
                }
            }
        }
    }
}

/// FetchedMessage → store 载荷（开发阶段；Bug① 修复后：received_at/sent_at 用服务器时间，
/// 优先级 Date 头 > INTERNALDATE > 本机时钟兜底；老邮件不回填）。
/// 相关改进：ENVELOPE/BODY[TEXT] 均为未解码原文 → subject/地址显示名经
/// RFC 2047 解码；正文段经 multipart 展平 + 传输解码 + charset 转换（jmail-mail）。
pub fn to_new_message(
    account_id: i64,
    folder_id: i64,
    uidvalidity: i64,
    fm: &jmail_protocol::FetchedMessage,
    body_text_section: Option<&[u8]>,
    receiver_domains: &[String],
) -> NewMessage {
    use jmail_model::msg_flags;
    let env = decode_envelope_rfc2047(fm.envelope.clone().unwrap_or_default());
    let addr_json = |addrs: &[jmail_model::Address]| -> Option<String> {
        if addrs.is_empty() {
            None
        } else {
            Some(serde_json::to_string(addrs).expect("addr json"))
        }
    };
    let from_text = env.from.first().map(|a| a.to_display()).unwrap_or_default();
    let mut recipients = env
        .to
        .iter()
        .map(|a| a.to_display())
        .collect::<Vec<_>>();
    recipients.extend(env.cc.iter().map(|a| a.to_display()));
    // BODY[TEXT] 段 → 纯文本（相关改进：multipart 展平 + base64/QP + gb18030 等 charset）。
    // base64-body-rc：单部件裸正文需外层头上下文（IMAP BODY[TEXT] 不含顶层 MIME 头）。
    let outer_headers = fm.header.as_deref().unwrap_or(&[]);
    let body_text = body_text_section
        .map(|sec| jmail_mail::text_from_body_section_with_headers(sec, outer_headers))
        .unwrap_or_default();
    // ── 反钓鱼风险位真实计算（07 §12 五信号；core-cap）──────────────────────
    // 收信链是唯一同时握有 ENVELOPE（显示名/Reply-To）、原始头段
    // （Authentication-Results）与正文部件（HTML 链接 / 附件名）的位置 → 在此
    // 一次性评估，随 NewMessage 落 `message.risk_flags`；store 入库/正文更新时
    // 再做可用信号的重算（单调累积，不清位）。
    // P1-8：Authentication-Results 只认头段**最后一个**实例 + authserv-id 必须
    // 与本机接收域后缀一致（伪造首头既不置位也不抑制）；不可信 → None。
    let auth_results = fm
        .header
        .as_deref()
        .and_then(|h| jmail_mail::trusted_auth_results(h, receiver_domains));
    let reply_to_json_v = addr_json(&env.reply_to);
    let html_v = body_text_section
        .and_then(|sec| jmail_mail::html_from_body_section_with_headers(sec, outer_headers));
    let attachment_names: Vec<String> = body_text_section
        .map(|sec| {
            jmail_mail::extract_attachments(sec)
                .into_iter()
                .map(|a| a.filename)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let risk_flags = jmail_mail::analyze_risk(&jmail_mail::RiskInput {
        from_text: &from_text,
        reply_to_json: reply_to_json_v.as_deref(),
        auth_results: auth_results.as_deref(),
        html: html_v.as_deref(),
        attachment_names: &attachment_names,
    });
    // Bug①（邮件时间显示修复，2026-12-28）：时间口径 = 服务器真实时间优先。
    // received_at 优先级：RFC5322 Date 头解析值 > INTERNALDATE（FetchedMessage
    // .internal_date，此前取回但 0 消费）> now_epoch_ms() 本机时钟兜底。
    // sent_at = Date 头解析值（与 EML 导入路径 parse_eml 同口径，mail-parser）。
    // 口径说明：仅修增量——**既有已入库邮件不做 received_at 回填迁移**（该
    // 决策已上呈，见 相关验证记录 §3.2）。
    let date_header_ms = fm
        .header
        .as_deref()
        .and_then(jmail_mail::date_from_header);
    let internal_ms = fm
        .internal_date
        .as_deref()
        .and_then(imap_internal_date_to_epoch_ms);
    let server_ms = date_header_ms.or(internal_ms);
    NewMessage {
        uuid: jmail_model::new_ulid(),
        account_id,
        folder_id,
        uid: fm.uid as i64,
        uidvalidity,
        modseq: None,
        message_id: env.message_id.clone().unwrap_or_default(),
        in_reply_to: env.in_reply_to.clone(),
        refs_json: None,
        subject: env.subject.clone(),
        from_text,
        recipients: recipients.join(", "),
        snippet_text: String::new(),
        body_text,
        from_json: addr_json(&env.from),
        to_json: addr_json(&env.to),
        cc_json: addr_json(&env.cc),
        bcc_json: addr_json(&env.bcc),
        reply_to_json: reply_to_json_v,
        sent_at: date_header_ms,
        received_at: server_ms.unwrap_or_else(jmail_model::now_epoch_ms),
        size: fm.size.unwrap_or(0) as i64,
        flags: msg_flags::from_imap(&fm.flags),
        // 相关改进：has_attachments 与 attachment 表数据同源校准——
        // 直接以 extract_attachments 非空为真值（结构检测同判定，入库即有附件行）。
        has_attachments: body_text_section
            .map(|sec| !jmail_mail::extract_attachments(sec).is_empty())
            .unwrap_or(false),
        body_html_ref: None,
        raw_ref: None,
        fetch_state: if body_text_section.is_some() { FetchState::Full } else { FetchState::HeaderOnly },
        risk_flags,
        auth_results,
    }
}

/// Bug①：IMAP INTERNALDATE（RFC 3501 date-time，如 `" 9-Dec-2026 09:00:00 +0800"`）
/// → epoch 毫秒（UTC）。解析失败/格式不符 → None。最小实现含时区偏移。
fn imap_internal_date_to_epoch_ms(s: &str) -> Option<i64> {
    let s = s.trim().trim_matches('"').trim();
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 3 {
        return None;
    }
    let mut dmy = parts[0].splitn(3, '-');
    let day: i64 = dmy.next()?.trim_start_matches('0').parse().ok()?;
    let mon = dmy.next()?;
    let year: i64 = dmy.next()?.parse().ok()?;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS
        .iter()
        .position(|m| m.eq_ignore_ascii_case(mon))? as i64
        + 1;
    let mut t = parts[1].split(':');
    let hh: i64 = t.next()?.parse().ok()?;
    let mm: i64 = t.next()?.parse().ok()?;
    let ss: i64 = t.next()?.parse().ok()?;
    // zone: ("+"|"-")HHMM
    let zone = parts[2];
    let (sign, digits) = zone.split_at(1);
    let sign_mult: i64 = match sign {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    if digits.len() != 4 {
        return None;
    }
    let zh: i64 = digits[..2].parse().ok()?;
    let zm: i64 = digits[2..].parse().ok()?;
    let offset_min = sign_mult * (zh * 60 + zm);
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hh * 3_600 + mm * 60 + ss - offset_min * 60;
    Some(secs * 1000)
}

/// 公历 y/m/d → 自 1970-01-01 起的天数（Howard Hinnant days_from_civil 算法）。
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 收信窗口天数 + 当前时间 → 窗口下界（UTC 日数，`None` = 全量不裁剪）。
///
/// 与 [`imap_since_date`] **同一坐标系/同一口径**（`<=0` 或 `>=36500` = 全量），
/// 但返回的是日数而非 IMAP 日期串——POP3 没有 `SINCE`（07 §4），窗口只能在
/// 客户端拿 `Date:` 头与这个下界逐封比较（见 [`Pop3SyncEngine`]）。
pub fn window_cutoff_days(window_days: i64, now_ms: i64) -> Option<i64> {
    if window_days <= 0 || window_days >= SYNC_WINDOW_FULL_DAYS {
        return None;
    }
    Some(now_ms.div_euclid(86_400_000) - window_days)
}

// ═══════════════════════════════════════════════════════════════════════════
// P2（相关改进）：POP3 同步接线（`jmail_model::Provider::Pop3`，07 §4）
//
// 与 IMAP 路径的**关系**（硬要求：入库管线共用，不另起一套）：
// - `to_new_message()`（本文件）→ 主题/地址 RFC2047 解码、正文展平、risk_flags
//   五信号计算、fetch_state 推导，逐字复用；
// - `Store::insert_message` → 预分词 FTS、会话归并、thread 计数、去重，逐字复用；
// - `Store::update_message_body` + `replace_attachments` → 正文/附件元数据，复用；
// - `SyncEvent::MessageFetched{message_id}` 逐封事件 → 门面规则引擎（开发阶段）消费点，
//   与 IMAP 完全同形（规则/通知/计数无需区分提供方）。
//
// 与 IMAP 路径的**差异**（07 §4，代码内显式注明，禁止静默偏离）：
// 1. 只有 INBOX（无 LIST/SELECT 多夹语义）；
// 2. 身份是 UIDL 而非 (UID, UIDVALIDITY)：本地 uid = `uid_from_uidl(UIDL)`
//    的 62 位稳定哈希，`folder.uidvalidity` 恒为 `POP3_UIDVALIDITY`(=1)；
// 3. **无位置游标**（消息序号会随服务器删除整体前移）→ 每轮都是「UIDL 全量
//    对比 + 逐封预检」，绝不把 `last_uid`/消息序号当增量游标；
// 4. 因此**不套用** IMAP 的「最近 N 封」封数窗口（会与序号漂移冲突），
//    只保留用户设置的 `sync_window_days` 时间窗口；
// 5. 时间窗口只能在客户端按 `Date:` 头判断（无 SINCE）——且对「尚未入库的
//    邮件」**恒生效**：POP3 无法区分首轮/次轮，若只在首轮生效，首轮被跳过的
//    老邮件会在次轮被补拉，反而违背窗口意图（窗口 = 永不收录早于下界的邮件）；
// 6. 标志仅本地（无 sync_op 上推）；POP3 无 APPEND/COPY/EXPUNGE → 不参与
//    `replay_pending_ops`（回放器只在 IMAP 引擎里跑）。
// ═══════════════════════════════════════════════════════════════════════════

/// 提供方 → 同步分支（`jmail_model::Provider` 的引擎侧路由表）。
///
/// 相关改进：POP3 与 IMAP 的拉取流程**语义不可互换**（UIDL vs UID 窗口），
/// 因此由这张表显式分流，而不是把 POP3 硬塞进 `full_sync()` 的 UID 游标逻辑。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncBranch {
    /// `full_sync()`：LIST/SELECT/UID 窗口/IDLE/sync_op 回放（增量同步）。
    ImapLike,
    /// [`Pop3SyncEngine::full_sync()`]：UIDL → TOP 0 → RETR（07 §4）。
    Pop3,
    /// 尚未落地的提供方（Gmail API / JMAP，协议栈 后续里程碑）。
    NotImplemented(&'static str),
}

/// 提供方 → 分支（纯函数，门面可据此挑引擎）。
pub fn sync_plan(provider: jmail_model::Provider) -> SyncBranch {
    match provider {
        jmail_model::Provider::Imap => SyncBranch::ImapLike,
        jmail_model::Provider::Pop3 => SyncBranch::Pop3,
        jmail_model::Provider::Gmail => SyncBranch::NotImplemented("Gmail API（协议栈 公测主通道）"),
        jmail_model::Provider::Jmap => SyncBranch::NotImplemented("JMAP（RFC 8620/8621 预留）"),
    }
}

/// POP3 首轮同步净结果（`Outcome` 的 POP3 版：多出两个「跳过」计数便于诊断）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pop3SyncStats {
    /// 本轮新入库封数。
    pub pulled_new: u64,
    /// 命中 `insert_message` 去重（同代 uid 已存在）而为仅更新标志的封数。
    pub flags_updated: u64,
    /// 预检跳过：本地已有同一 UIDL（uid 命中）或同一 `Message-ID` → 未 RETR。
    pub skipped_dup: u64,
    /// 窗口跳过：`Date:` 早于 `sync_window_days` 下界 → 未 RETR。
    pub skipped_window: u64,
}

/// POP3 同步引擎（`Provider::Pop3` 分支；07 §4）。
///
/// 用法（门面）：
/// ```ignore
/// let mut client = Pop3Client::new(Pop3Config::implicit_tls(pop3_host));
/// client.connect().await?;                     // 隐式 TLS 995 / 明文+STLS 110
/// client.login(&user, &secret).await?;          // 或 auth_xoauth2()
/// let mut engine = Pop3SyncEngine::new(&mut client, db, account_id, tx);
/// engine.sync_window_days = account.sync_window_days;
/// let stats = engine.full_sync().await?;
/// ```
pub struct Pop3SyncEngine<'a> {
    pub provider: &'a mut jmail_protocol::pop3::Pop3Client,
    pub db: Db,
    pub account_id: i64,
    pub events: mpsc::UnboundedSender<SyncEvent>,
    /// blob 存储句柄（HTML part 落 blobs；None = 测试态不存 HTML）。
    pub blob: Option<std::sync::Arc<jmail_store::BlobStore>>,
    /// 取消旗标（门面注册；消息边界检查）。
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// 本机接收域（`Authentication-Results` 校验基准；空 = 不约束）。
    pub receiver_domains: Vec<String>,
    /// 收信窗口天数（`0`/`>=36500` = 全量；其余按 `Date:` 裁剪）。
    pub sync_window_days: i64,
}

impl<'a> Pop3SyncEngine<'a> {
    pub fn new(
        provider: &'a mut jmail_protocol::pop3::Pop3Client,
        db: Db,
        account_id: i64,
        events: mpsc::UnboundedSender<SyncEvent>,
    ) -> Self {
        Self {
            provider,
            db,
            account_id,
            events,
            blob: None,
            cancel: None,
            receiver_domains: Vec::new(),
            sync_window_days: 0,
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false)
    }

    fn emit(&self, kind: SyncEventKind, folder: Option<String>, detail: impl Into<String>) {
        let _ = self.events.send(SyncEvent {
            account_id: self.account_id,
            kind,
            folder,
            detail: detail.into(),
            message_id: None,
        });
    }

    fn emit_new_message(&self, folder: Option<String>, message_id: i64) {
        let _ = self.events.send(SyncEvent {
            account_id: self.account_id,
            kind: SyncEventKind::MessageFetched,
            folder,
            detail: format!("新邮件落库 #{message_id}"),
            message_id: Some(message_id),
        });
    }

    fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, Store>, SyncError> {
        self.db.lock().map_err(|e| SyncError::DbPoison(e.to_string()))
    }

    /// 一轮 POP3 同步：`UIDL` → 逐封「本地预检 → `TOP n 0` 头预检 → `RETR` → 入库」。
    ///
    /// 前置：`provider` 已 `connect()` 且已 `login()`/`auth_xoauth2()`。
    pub async fn full_sync(&mut self) -> Result<Pop3SyncStats, SyncError> {
        use jmail_protocol::pop3::{message_from_raw, parse_headers, header_date_days, header_get};
        self.emit(SyncEventKind::Started, None, "POP3 full_sync 开始（仅 INBOX）");
        let mut stats = Pop3SyncStats::default();

        // INBOX 单夹 upsert（07 §4：POP3 只有 INBOX；special_use = \Inbox）
        let folder_id = {
            let db = self.lock_db()?;
            db.upsert_folder(
                self.account_id,
                jmail_protocol::pop3::POP3_INBOX,
                "收件箱",
                Some(jmail_model::SpecialUse::Inbox),
                0,
            )?
        };

        // UIDL：POP3 的唯一稳定标识来源（RFC 1939 §7）
        let uidls = self.provider.uidl().await?;
        let total = uidls.len() as u32;
        let cutoff = window_cutoff_days(self.sync_window_days, jmail_model::now_epoch_ms());
        if let Some(c) = cutoff {
            self.emit(
                SyncEventKind::FolderSynced,
                Some(jmail_protocol::pop3::POP3_INBOX.to_string()),
                format!(
                    "收信窗口：近 {} 天（POP3 无 SINCE，按 Date 头裁剪，下界 UTC 日 {c}）",
                    self.sync_window_days
                ),
            );
        }

        for (seq, uidl) in uidls.iter() {
            if self.cancelled() {
                self.finish_progress(folder_id, total)?;
                self.emit(
                    SyncEventKind::Cancelled,
                    Some(jmail_protocol::pop3::POP3_INBOX.to_string()),
                    format!(
                        "用户取消（已入库 {} 封；已落库数据完整，下次按 UIDL 续收）",
                        stats.pulled_new
                    ),
                );
                return Ok(stats);
            }
            let uid = jmail_protocol::pop3::uid_from_uidl(uidl);
            // ① 本地预检（与 insert_message 同谓词）：同封已入库 → 连 TOP 都不发
            {
                let db = self.lock_db()?;
                if db.message_uid_exists(folder_id, uid, jmail_protocol::pop3::POP3_UIDVALIDITY)? {
                    stats.skipped_dup += 1;
                    continue;
                }
            }
            // ② TOP n 0：只取头（07 §4「TOP 0 头占位」）。服务器不支持 TOP（RFC 1939
            //    可选命令）→ 退化为直接 RETR（预检能力降级，不把同步搞挂）。
            let head = match self.provider.top(*seq, 0).await {
                Ok(h) => h,
                Err(ProtocolError::Unsupported(_)) => Vec::new(),
                Err(e) => return Err(SyncError::Protocol(e)),
            };
            let headers = parse_headers(&head);
            // ③ Message-ID 预检（POP3 消息序号会漂移，Message-ID 是跨会话的「已收」信号）
            if let Some(mid) = header_get(&headers, "Message-ID") {
                if !mid.trim().is_empty() {
                    let db = self.lock_db()?;
                    if db.message_id_exists(self.account_id, mid)? {
                        stats.skipped_dup += 1;
                        continue;
                    }
                }
            }
            // ④ 时间窗口裁剪（客户端 Date 判定；解析失败 fail-open，绝不吞邮件）
            if let Some(cut) = cutoff {
                if let Some(days) = header_date_days(&headers) {
                    if days < cut {
                        stats.skipped_window += 1;
                        continue;
                    }
                }
            }
            // ⑤ RETR 全文 → 共用入库管线
            let raw = self.provider.retr(*seq).await?;
            if raw.is_empty() {
                // 空响应（服务器异常/邮件已被清）→ 跳过，不写空邮件
                self.emit(
                    SyncEventKind::Failed,
                    Some(jmail_protocol::pop3::POP3_INBOX.to_string()),
                    format!("UIDL {uidl} 的 RETR 返回空内容，跳过（下轮按 UIDL 复核）"),
                );
                continue;
            }
            let fm = message_from_raw(&raw, *seq);
            let html_ref = fm
                .body
                .as_deref()
                .and_then(|b| {
                    jmail_mail::html_from_body_section_with_headers(
                        b,
                        fm.header.as_deref().unwrap_or(&[]),
                    )
                })
                .and_then(|html| {
                    self.blob
                        .as_ref()
                        .and_then(|store| store.write(self.account_id, html.as_bytes()).ok())
                });
            let mut new = pop3_to_new_message(
                self.account_id,
                folder_id,
                uid,
                &raw,
                &self.receiver_domains,
            );
            new.body_html_ref = html_ref;
            let outcome = {
                let db = self.lock_db()?;
                let r = db.insert_message(&new)?;
                match r {
                    InsertOutcome::Inserted(id) => {
                        // 正文/附件/HTML 与 IMAP 同一段收尾逻辑
                        let section = fm.body.clone().unwrap_or_default();
                        let text = jmail_mail::text_from_body_section_with_headers(
                            &section,
                            fm.header.as_deref().unwrap_or(&[]),
                        );
                        let atts = jmail_mail::extract_attachments(&section);
                        db.update_message_body(id, &text, "", FetchState::Full)?;
                        db.replace_attachments(id, &atts)?;
                        InsertOutcome::Inserted(id)
                    }
                    other => other,
                }
            };
            match outcome {
                InsertOutcome::Inserted(id) => {
                    stats.pulled_new += 1;
                    self.emit_new_message(Some(jmail_protocol::pop3::POP3_INBOX.to_string()), id);
                }
                InsertOutcome::DedupFlagsUpdated(_) => stats.flags_updated += 1,
            }
        }

        self.finish_progress(folder_id, total)?;
        self.emit(
            SyncEventKind::FolderSynced,
            Some(jmail_protocol::pop3::POP3_INBOX.to_string()),
            format!(
                "INBOX：新收 {} 封（去重跳过 {} / 窗口跳过 {}）",
                stats.pulled_new, stats.skipped_dup, stats.skipped_window
            ),
        );
        self.emit(
            SyncEventKind::Completed,
            None,
            format!(
                "POP3 完成：新收 {} 封（共 {} 封，仅 INBOX；标志仅本地，无上推）",
                stats.pulled_new, total
            ),
        );
        Ok(stats)
    }

    /// 文件夹进度（POP3 无 uid 游标，`last_uid` 记「本轮邮件总数」，仅作展示/
    /// 诊断；`uidvalidity` 恒 `POP3_UIDVALIDITY`）。
    fn finish_progress(&self, folder_id: i64, total: u32) -> Result<(), SyncError> {
        let db = self.lock_db()?;
        db.update_folder_progress(
            folder_id,
            jmail_protocol::pop3::POP3_UIDVALIDITY,
            total as i64,
            0,
            true,
        )?;
        db.set_account_last_sync(self.account_id, jmail_model::now_epoch_ms())?;
        Ok(())
    }
}

/// POP3 原文 → `NewMessage`（**复用** `to_new_message`：risk_flags/地址解码/正文
/// 展平全走既有实现；只有两个 POP3 专属字段在此覆盖）。
///
/// - `uid`：`FetchedMessage.uid` 是 u32，而 POP3 的稳定 uid 是 62 位 UIDL 哈希
///   （`pop3::uid_from_uidl`）→ 先让 `to_new_message` 走完整管线，再覆盖 uid；
/// - `uidvalidity`：恒 `POP3_UIDVALIDITY`（POP3 无代概念，07 §4 用 UIDL 代替）。
pub fn pop3_to_new_message(
    account_id: i64,
    folder_id: i64,
    uid: i64,
    raw: &[u8],
    receiver_domains: &[String],
) -> NewMessage {
    let fm = jmail_protocol::pop3::message_from_raw(raw, 0);
    let mut new = to_new_message(
        account_id,
        folder_id,
        jmail_protocol::pop3::POP3_UIDVALIDITY,
        &fm,
        fm.body.as_deref(),
        receiver_domains,
    );
    new.uid = uid;
    new
}

// ═══════════════════════════════════════════════════════════════════════════
// P5（相关改进）：OAuth2 刷新接线（07 §6「token 生命周期统一规则」）
//
// 契约：
// - 过期前 **5 分钟**主动刷新（`oauth2::OAUTH_REFRESH_MARGIN_MS`）；
// - 刷新失败**限 1 次**（不做无限重试，避免锁号）；失败原文脱敏后进事件；
// - access token 只进内存 + `LoginCreds`（供 IDLE 重连重认证），**不落 DB/日志**；
// - refresh token 落 `meta` 键 `<account_id>:oauth_refresh_token`。
//
// ⚠ 简化与后续迁移（已在本波汇报中明示）：07 §6 要求 token「只进 KeyStore」，
// 本波按任务书用 `Store::meta` 暂存 refresh token（无新增表/无凭据库接线），
// 后续应迁移到 `jmail_crypto::CredentialStore`（cred_ref 取 `<account_id>:oauth`）。
// ═══════════════════════════════════════════════════════════════════════════

/// refresh token 的 meta 键（`<account_id>:oauth_refresh_token`）。
pub fn oauth_refresh_token_key(account_id: i64) -> String {
    format!("{account_id}:oauth_refresh_token")
}

/// 写入/轮换 refresh token（门面在授权码换取成功后调用；滚动刷新时由引擎回写）。
pub fn store_oauth_refresh_token(
    store: &Store,
    account_id: i64,
    refresh_token: &str,
) -> Result<(), jmail_store::StoreError> {
    store.meta_set(&oauth_refresh_token_key(account_id), refresh_token)
}

/// 内存态 OAuth 会话（access token + 绝对过期时刻 + 刷新尝试计数）。
#[derive(Debug, Clone, Default)]
pub struct OAuthSession {
    pub access_token: Option<String>,
    /// 绝对过期时刻（epoch ms）；0 = 未知/未刷新过。
    pub expires_at_ms: i64,
    /// 本轮同步内已发起的刷新次数（诊断；07 §6：单次刷新失败不重试）。
    pub refresh_attempts: u32,
}

/// token 刷新来源（07 §6）。测试注入假实现，生产用 [`OAuth2Refresher`]。
#[async_trait::async_trait]
pub trait TokenRefresher: Send + Sync {
    async fn refresh(&self, refresh_token: &str) -> Result<jmail_protocol::oauth2::OAuthTokens, ProtocolError>;
}

/// 生产实现：真实 HTTPS 打到 Gmail/Entra token 端点（`jmail_protocol::oauth2`）。
pub struct OAuth2Refresher {
    pub provider: jmail_protocol::oauth2::OAuthProvider,
    /// 占位符参数（AGENTS 规范 6：真实值由门面从配置/凭据注入，不进代码）。
    pub client_id: String,
    pub client_secret: Option<String>,
}

#[async_trait::async_trait]
impl TokenRefresher for OAuth2Refresher {
    async fn refresh(
        &self,
        refresh_token: &str,
    ) -> Result<jmail_protocol::oauth2::OAuthTokens, ProtocolError> {
        jmail_protocol::oauth2::refresh_token(
            self.provider,
            &self.client_id,
            self.client_secret.as_deref(),
            refresh_token,
            jmail_model::now_epoch_ms(),
        )
        .await
    }
}

impl<'a, P: MailProvider> SyncEngine<'a, P> {
    /// 本引擎的 OAuth 内存会话（`auth_type=oauth2` 账户使用）。
    pub fn oauth_session(&self) -> &OAuthSession {
        &self.oauth
    }

    /// 确保 access token 可用（07 §6）：
    /// 缓存未过期（且距过期 > 5 分钟）→ 直接返回；否则用库里的 refresh token
    /// **刷新一次**；失败即上浮（限 1 次，绝不循环重试）。
    pub async fn ensure_oauth_access_token<R: TokenRefresher + ?Sized>(
        &mut self,
        refresher: &R,
        now_ms: i64,
    ) -> Result<String, SyncError> {
        use jmail_protocol::oauth2::OAUTH_REFRESH_MARGIN_MS;
        // ① 缓存命中（未进入 5 分钟刷新窗口）
        if let Some(tok) = &self.oauth.access_token {
            if now_ms < self.oauth.expires_at_ms - OAUTH_REFRESH_MARGIN_MS {
                return Ok(tok.clone());
            }
        }
        // ② 取 refresh token（库内 meta；缺失 = 需重新授权）
        let refresh_token = {
            let db = self.lock_db()?;
            db.meta_get(&oauth_refresh_token_key(self.account_id))?
        };
        let Some(refresh_token) = refresh_token.filter(|s| !s.trim().is_empty()) else {
            self.emit(
                SyncEventKind::Failed,
                None,
                "OAuth 账户缺少 refresh_token（需重新授权）".to_string(),
            );
            return Err(SyncError::Config(format!(
                "账户 {} 无 OAuth refresh token：请重新授权（07 §6）",
                self.account_id
            )));
        };
        // ③ 刷新（单次；失败不重试 —— 07 §6 避免锁号）
        self.oauth.refresh_attempts = self.oauth.refresh_attempts.saturating_add(1);
        let refreshed = refresher.refresh(&refresh_token).await;
        match refreshed {
            Ok(tokens) => {
                // 滚动刷新：服务器下发新 refresh token 时立即回写（Entra 90 天滚动）
                if let Some(rt) = &tokens.refresh_token {
                    let db = self.lock_db()?;
                    db.meta_set(&oauth_refresh_token_key(self.account_id), rt)?;
                }
                self.oauth.access_token = Some(tokens.access_token.clone());
                self.oauth.expires_at_ms = tokens.expires_at_ms();
                // 供 IDLE 断线重连重认证使用（07 §3.3）：secret 位即 access token
                if let Some(c) = self.creds.as_mut() {
                    c.secret = tokens.access_token.clone();
                    c.xoauth2 = true;
                } else {
                    self.creds = Some(LoginCreds {
                        username: String::new(),
                        secret: tokens.access_token.clone(),
                        xoauth2: true,
                    });
                }
                self.emit(
                    SyncEventKind::Started,
                    None,
                    format!(
                        "OAuth access token 已刷新（有效期至 {}+{}s）",
                        tokens.issued_at_ms,
                        tokens.expires_in.unwrap_or(3600)
                    ),
                );
                Ok(tokens.access_token)
            }
            Err(e) => {
                // 失败原文已由 oauth2 层脱敏（token 不进日志）
                let text = format!("OAuth 刷新失败（限 1 次，本轮不再重试）：{e}");
                self.emit(SyncEventKind::Failed, None, text.clone());
                Err(SyncError::Protocol(match e {
                    ProtocolError::Auth(_) => ProtocolError::Auth(text),
                    other => other,
                }))
            }
        }
    }

    /// OAuth2 账户登录（IMAP `AUTHENTICATE XOAUTH2`）：刷新/复用 access token → 认证
    /// → 记录 `LoginCreds`（xoauth2=true）供后续 IDLE 重连复用。
    /// 调用前置：`provider.connect()` 已完成（与密码账户同口径）。
    pub async fn login_with_oauth<R: TokenRefresher + ?Sized>(
        &mut self,
        username: &str,
        refresher: &R,
        now_ms: i64,
    ) -> Result<jmail_protocol::Capabilities, SyncError> {
        let token = self.ensure_oauth_access_token(refresher, now_ms).await?;
        let caps = self.provider.login_xoauth2(username, &token).await?;
        self.creds = Some(LoginCreds {
            username: username.to_string(),
            secret: token,
            xoauth2: true,
        });
        Ok(caps)
    }
}

// ── P2/P5 单测（本地 mock，不触网）─────────────────────────────────────────

#[cfg(test)]
mod pop3_oauth_tests {
    use super::*;
    use jmail_model::{new_ulid, AuthType, Provider, Security};
    use jmail_protocol::oauth2::OAuthTokens;
    use jmail_protocol::pop3::{Pop3Client, Pop3Config};
    use jmail_protocol::testmock::{
        spawn_mini_imap, spawn_mini_pop3, MiniImapConfig, MiniPop3Config, MiniPop3Message,
    };
    use jmail_store::{NewAccountInput, Store};

    fn pop3_account(store: &Store, window_days: i64) -> i64 {
        store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Pop3,
                auth_type: AuthType::Password,
                email: "me@pop3.test".into(),
                imap_host: Some("POP3_HOST".into()),
                imap_port: Some(995),
                imap_security: Some(Security::Tls),
                cred_ref: "cred:pop3".into(),
                sync_window_days: window_days,
                ..Default::default()
            })
            .expect("insert account")
    }

    fn three_pop3_messages() -> Vec<MiniPop3Message> {
        vec![
            MiniPop3Message::new(
                "UID-A",
                "登录确认",
                "no-reply@example.test",
                "me@pop3.test",
                "Thu, 10 Dec 2026 09:00:00 +0800",
                "您的验证码是482913",
            ),
            MiniPop3Message::new(
                "UID-B",
                "Weekly report",
                "boss@example.test",
                "me@pop3.test",
                "Fri, 11 Dec 2026 10:30:00 +0800",
                "hello body",
            ),
            MiniPop3Message::new(
                "UID-C",
                "Dotted",
                "dots@example.test",
                "me@pop3.test",
                "Sat, 12 Dec 2026 11:45:00 +0800",
                "line one",
            ),
        ]
    }

    async fn pop3_engine_fixture(
        window_days: i64,
    ) -> (
        jmail_protocol::testmock::MiniPop3,
        Arc<Mutex<Store>>,
        i64,
        mpsc::UnboundedReceiver<SyncEvent>,
        Pop3Client,
    ) {
        let server = spawn_mini_pop3(MiniPop3Config::new(
            "me@pop3.test",
            "pw",
            three_pop3_messages(),
        ))
        .await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = pop3_account(&db.lock().unwrap(), window_days);
        let mut client = Pop3Client::new(Pop3Config::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@pop3.test", "pw").await.unwrap();
        let (_tx, rx) = mpsc::unbounded_channel::<SyncEvent>();
        (server, db, account_id, rx, client)
    }

    /// P2 核心端到端：3 封 → 入库 3 封 → 再同步不重复（07 §4 UIDL 去重）。
    #[tokio::test]
    async fn pop3_sync_three_then_second_run_no_duplicate() {
        let (_server, db, account_id, mut rx, mut client) = pop3_engine_fixture(0).await;
        let mut engine = Pop3SyncEngine::new(&mut client, db.clone(), account_id, {
            // 独立控制通道：先跑第一轮
            mpsc::unbounded_channel::<SyncEvent>().0
        });
        let s1 = engine.full_sync().await.expect("第一轮 POP3 同步");
        assert_eq!(s1.pulled_new, 3, "3 封全部入库");
        assert_eq!(s1.skipped_dup, 0);

        // 库内：INBOX 3 封、正文/主题/发件人/FTS 全部按共用管线落库
        {
            let store = db.lock().unwrap();
            let folders = store.list_folders(account_id).unwrap();
            let inbox = folders
                .iter()
                .find(|f| f.remote_name == "INBOX")
                .expect("INBOX 必须由 POP3 同步建立");
            assert_eq!(inbox.uidvalidity, jmail_protocol::pop3::POP3_UIDVALIDITY);
            assert!(inbox.is_synced);
            let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
            assert_eq!(msgs.len(), 3, "入库 3 封");
            assert!(msgs.iter().all(|m| m.fetch_state == jmail_model::FetchState::Full));
            let cjk = msgs
                .iter()
                .find(|m| m.subject.as_deref() == Some("登录确认"))
                .expect("中文主题邮件");
            assert!(cjk.body_text.contains("482913"), "body: {}", cjk.body_text);
            assert_eq!(cjk.from_text, "no-reply@example.test");
            // 每封 uid 都是 UIDL 稳定哈希（非消息序号）
            let uids: Vec<i64> = msgs.iter().map(|m| m.uid).collect();
            for u in &uids {
                assert!(*u > 3, "uid 必须是 UIDL 哈希而非序号: {uids:?}");
            }
            // FTS 命中（共用 insert_message 的预分词链）
            let hits = store
                .search_threads(&jmail_store::compile_match_query("验证码").unwrap(), None, 0, 10)
                .unwrap();
            assert_eq!(hits.len(), 1, "中文全文搜索命中");
            // Message-ID 落库（供下一轮 TOP 预检）
            assert!(msgs.iter().any(|m| m.message_id.contains("UID-A@mock.local")));
        }

        // 第二轮：UIDL 未变 → 全部命中本地去重，一封不重收
        let (tx2, mut rx2) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine2 = Pop3SyncEngine::new(&mut client, db.clone(), account_id, tx2);
        let s2 = engine2.full_sync().await.expect("第二轮 POP3 同步");
        assert_eq!(s2.pulled_new, 0, "再同步不得重复入库");
        assert_eq!(s2.skipped_dup, 3, "3 封全部被去重跳过（未发 RETR）");
        {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            assert_eq!(store.list_messages(inbox.id, 0, 10).unwrap().len(), 3);
        }

        // 事件面：逐封 MessageFetched 携带落库 rowid（门面规则引擎消费点，与 IMAP 同形）
        let mut fetched_ids = Vec::new();
        let mut completed = false;
        while let Ok(ev) = rx2.try_recv() {
            match ev.kind {
                SyncEventKind::MessageFetched => {
                    if let Some(id) = ev.message_id {
                        fetched_ids.push(id);
                    }
                }
                SyncEventKind::Completed => completed = true,
                _ => {}
            }
        }
        assert!(completed, "第二轮必须有 Completed 事件");
        assert!(fetched_ids.is_empty(), "第二轮无新邮件 → 不得发逐封事件");
        // 第一轮通道已被 engine 借用消费（fixture 内 tx 独立），此处校验无遗留即可
        while rx.try_recv().is_ok() {}
    }

    /// P2 时间窗口：`sync_window_days` 生效时，`Date:` 早于下界的邮件不入库（07 §4 无 SINCE）。
    #[tokio::test]
    async fn pop3_sync_window_skips_old_by_date_header() {
        // 构造「200 天前」与「今天」两封
        let now_days = jmail_model::now_epoch_ms().div_euclid(86_400_000);
        let rfc = |days: i64| {
            let d = jmail_protocol::imap::imap_date_from_days(days); // "10-Dec-2025"
            let mut it = d.split('-');
            let (day, mon, year) = (
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
            );
            format!("{day} {mon} {year} 09:00:00 +0000")
        };
        let old = MiniPop3Message::new(
            "UID-OLD",
            "Old newsletter",
            "news@example.test",
            "me@pop3.test",
            &rfc(now_days - 200),
            "very old body",
        );
        let fresh = MiniPop3Message::new(
            "UID-NEW",
            "Fresh mail",
            "friend@example.test",
            "me@pop3.test",
            &rfc(now_days - 1),
            "fresh body",
        );
        let server = spawn_mini_pop3(MiniPop3Config::new(
            "me@pop3.test",
            "pw",
            vec![old, fresh],
        ))
        .await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = pop3_account(&db.lock().unwrap(), 30);
        let mut client = Pop3Client::new(Pop3Config::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@pop3.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = Pop3SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 30;
        let stats = engine.full_sync().await.expect("窗口同步");
        assert_eq!(stats.pulled_new, 1, "只收窗口内的 1 封");
        assert_eq!(stats.skipped_window, 1, "200 天前的那封被 Date 窗口跳过");
        let store = db.lock().unwrap();
        let inbox = store
            .list_folders(account_id)
            .unwrap()
            .into_iter()
            .find(|f| f.remote_name == "INBOX")
            .unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].subject.as_deref(), Some("Fresh mail"));
    }

    /// 窗口纯函数：与 IMAP `SINCE` 同口径（0/≥36500 = 全量）。
    #[test]
    fn window_cutoff_days_matches_since_semantics() {
        let now = 1_796_990_400_000i64; // 2026-12-11 12:00:00 UTC
        assert_eq!(window_cutoff_days(0, now), None);
        assert_eq!(window_cutoff_days(-5, now), None);
        assert_eq!(window_cutoff_days(SYNC_WINDOW_FULL_DAYS, now), None);
        let cut = window_cutoff_days(30, now).expect("30 天窗口");
        assert_eq!(cut, now.div_euclid(86_400_000) - 30);
        // 与 IMAP SINCE 日期串完全对齐（同一坐标系）
        assert_eq!(
            jmail_protocol::imap::imap_date_from_days(cut),
            imap_since_date(30, now).unwrap()
        );
    }

    /// `sync_plan`：提供方分流表（POP3 与 IMAP 语义不可互换，必须显式分流）。
    #[test]
    fn sync_plan_routes_pop3_to_dedicated_engine() {
        assert_eq!(sync_plan(Provider::Imap), SyncBranch::ImapLike);
        assert_eq!(sync_plan(Provider::Pop3), SyncBranch::Pop3);
        assert!(matches!(
            sync_plan(Provider::Gmail),
            SyncBranch::NotImplemented(_)
        ));
        assert!(matches!(
            sync_plan(Provider::Jmap),
            SyncBranch::NotImplemented(_)
        ));
    }

    // ── Bug①：时间口径（Date 头 > INTERNALDATE > now 兜底；老邮件不回填）────

    fn fm_fixture(header: Option<&[u8]>, internal_date: Option<&str>) -> jmail_protocol::FetchedMessage {
        jmail_protocol::FetchedMessage {
            uid: 1,
            seq: 1,
            flags: vec![],
            internal_date: internal_date.map(str::to_owned),
            envelope: None,
            header: header.map(<[u8]>::to_vec),
            body: None,
            size: None,
        }
    }

    /// 分支 1：Date 头存在 → received_at = Date 解析值（非本机时钟），sent_at 同值。
    #[test]
    fn to_new_message_prefers_date_header() {
        let header = b"Date: Thu, 10 Dec 2026 09:00:00 +0800\r\nSubject: x\r\n\r\n";
        let now = jmail_model::now_epoch_ms();
        let msg = to_new_message(1, 1, 1, &fm_fixture(Some(header), Some("10-Dec-2026 08:00:00 +0000")), None, &[]);
        assert_eq!(msg.received_at, 1_796_864_400_000, "Date 头优先（10 Dec 2026 01:00 UTC）");
        assert_eq!(msg.sent_at, Some(1_796_864_400_000), "sent_at = Date 头值");
        assert!(msg.received_at < now, "不取本机时钟");
    }

    /// 分支 2：无 Date 头 → 用 INTERNALDATE（此前 0 消费的服务器侧时间）。
    #[test]
    fn to_new_message_falls_back_to_internaldate() {
        let header = b"Subject: no-date\r\n\r\n";
        let msg = to_new_message(1, 1, 1, &fm_fixture(Some(header), Some(" 9-Dec-2026 23:30:00 -0500")), None, &[]);
        assert_eq!(msg.received_at, 1_796_877_000_000, "INTERNALDATE 解析（10 Dec 2026 04:30 UTC）");
        assert_eq!(msg.sent_at, None, "无 Date 头 → sent_at 仍 None");
    }

    /// 分支 3：都无 → now_epoch_ms() 本机时钟兜底（原 开发阶段 行为保留为兜底）。
    #[test]
    fn to_new_message_falls_back_to_now() {
        let now = jmail_model::now_epoch_ms();
        let msg = to_new_message(1, 1, 1, &fm_fixture(None, None), None, &[]);
        assert_eq!(msg.sent_at, None);
        assert!(msg.received_at >= now && msg.received_at < now + 10_000, "兜底 now");
    }

    /// INTERNALDATE 解析器：含时区正/负偏移、非法输入 None。
    #[test]
    fn imap_internal_date_parser() {
        assert_eq!(
            imap_internal_date_to_epoch_ms("10-Dec-2026 09:00:00 +0800"),
            Some(1_796_864_400_000)
        );
        assert_eq!(
            imap_internal_date_to_epoch_ms("\" 9-Dec-2026 23:30:00 -0500\""),
            Some(1_796_877_000_000)
        );
        assert_eq!(imap_internal_date_to_epoch_ms("not a date"), None);
        assert_eq!(imap_internal_date_to_epoch_ms(""), None);
    }

    /// jmail_mail::date_from_header：RFC5322 Date（含时区）+ 大小写/折行。
    #[test]
    fn date_from_header_parses_rfc5322() {
        assert_eq!(
            jmail_mail::date_from_header(b"DATE: Thu, 10 Dec 2026 09:00:00 +0800\r\n\r\n"),
            Some(1_796_864_400_000)
        );
        assert_eq!(
            jmail_mail::date_from_header(b"Subject: x\r\ndate: Thu,\r\n 10 Dec 2026 09:00:00 +0800\r\nX: y\r\n"),
            Some(1_796_864_400_000),
            "小写头名 + 折行续接"
        );
        assert_eq!(jmail_mail::date_from_header(b"Subject: x\r\n\r\n"), None);
        assert_eq!(jmail_mail::date_from_header(b"date: not a date\r\n\r\n"), None);
    }

    // ── P5：OAuth 刷新接线 ────────────────────────────────────────────────

    /// 假刷新器：记录调用次数与收到的 refresh token，按脚本返回/失败。
    struct FakeRefresher {
        calls: Arc<Mutex<Vec<String>>>,
        /// `Some((access, refresh_opt, expires_in_sec))` = 成功；`None` = 失败。
        script: Mutex<Option<(String, Option<String>, i64)>>,
        /// 第 N 次调用之后开始失败（None = 一直成功）。
        fail_after: Option<usize>,
    }

    impl FakeRefresher {
        fn ok(access: &str, rotation: Option<&str>, expires_in: i64) -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                script: Mutex::new(Some((
                    access.to_string(),
                    rotation.map(|s| s.to_string()),
                    expires_in,
                ))),
                fail_after: None,
            }
        }
        fn failing() -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                script: Mutex::new(None),
                fail_after: Some(0),
            }
        }
        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    #[async_trait::async_trait]
    impl TokenRefresher for FakeRefresher {
        async fn refresh(&self, refresh_token: &str) -> Result<OAuthTokens, ProtocolError> {
            self.calls.lock().unwrap().push(refresh_token.to_string());
            let fail = match self.fail_after {
                Some(n) => self.calls.lock().unwrap().len() > n,
                None => false,
            };
            if fail {
                return Err(ProtocolError::Auth(
                    "token 端点错误 invalid_grant: refresh token expired".into(),
                ));
            }
            let script = self.script.lock().unwrap().clone();
            match script {
                Some((access, refresh, expires_in)) => Ok(OAuthTokens {
                    access_token: access,
                    refresh_token: refresh,
                    token_type: Some("Bearer".into()),
                    scope: None,
                    expires_in: Some(expires_in),
                    issued_at_ms: 1_000_000,
                }),
                None => Err(ProtocolError::Auth("脚本化失败".into())),
            }
        }
    }

    fn oauth_account(store: &Store) -> i64 {
        let id = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::OAuth2,
                email: "g@gmail.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::Tls),
                cred_ref: "cred:gmail".into(),
                ..Default::default()
            })
            .expect("insert oauth account");
        store_oauth_refresh_token(store, id, "RT-1").expect("seed refresh token");
        id
    }

    /// `auth_type=oauth2`：refresh_token（库内 meta）→ 刷新 → IMAP XOAUTH2 登录成功；
    /// 5 分钟提前刷新；滚动刷新回写；失败限 1 次 + 事件脱敏。
    #[tokio::test]
    async fn oauth_refresh_wiring_login_and_margins() {
        // mock IMAP 只接受 tok-good（见 testmock XOAUTH2 校验）
        let server = spawn_mini_imap(MiniImapConfig::new("g@gmail.test", "unused", vec![])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = {
            let store = db.lock().unwrap();
            oauth_account(&store)
        };
        let mut client = jmail_protocol::imap::ImapClient::new(jmail_protocol::imap::ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);

        let refresher = FakeRefresher::ok("tok-good", Some("RT-ROTATED"), 3600);
        let caps = engine
            .login_with_oauth("g@gmail.test", &refresher, 1_000_000)
            .await
            .expect("OAuth 登录成功");
        assert!(caps.uidplus);
        assert_eq!(refresher.call_count(), 1, "首次必须刷新一次");
        assert_eq!(
            refresher.calls.lock().unwrap().as_slice(),
            &["RT-1".to_string()],
            "必须用库内 refresh_token"
        );
        // creds 已置 xoauth2（IDLE 重连重认证可复用）
        let creds = engine.creds.as_ref().expect("creds");
        assert!(creds.xoauth2);
        assert_eq!(creds.secret, "tok-good");
        assert_eq!(creds.username, "g@gmail.test");
        // 滚动刷新：新 refresh token 立即回写 meta
        {
            let store = db.lock().unwrap();
            assert_eq!(
                store.meta_get(&oauth_refresh_token_key(account_id)).unwrap().as_deref(),
                Some("RT-ROTATED")
            );
        }
        assert_eq!(engine.oauth_session().expires_at_ms, 1_000_000 + 3_600_000);
        // 刷新事件（不含 token 值）
        let mut saw_refresh_event = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.detail.contains("access token 已刷新") {
                saw_refresh_event = true;
                assert!(!ev.detail.contains("tok-good"), "事件不得带回 token: {}", ev.detail);
            }
        }
        assert!(saw_refresh_event, "刷新应有事件上浮");

        // 距过期 > 5 分钟 → 不再触网（缓存命中）
        let tok = engine
            .ensure_oauth_access_token(&refresher, 4_000_000)
            .await
            .expect("缓存命中");
        assert_eq!(tok, "tok-good");
        assert_eq!(refresher.call_count(), 1, "5 分钟窗口外不得刷新");

        // 进入 5 分钟窗口（expires_at - margin）→ 必须刷新
        let _ = engine
            .ensure_oauth_access_token(&refresher, 4_300_000)
            .await
            .expect("窗口内刷新");
        assert_eq!(refresher.call_count(), 2, "过期前 5 分钟必须刷新");
    }

    /// 刷新失败：限 1 次不重试；错误上浮且脱敏；无缓存 token 可泄漏。
    #[tokio::test]
    async fn oauth_refresh_failure_is_single_attempt_and_redacted() {
        let server = spawn_mini_imap(MiniImapConfig::new("g@gmail.test", "unused", vec![])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = {
            let store = db.lock().unwrap();
            oauth_account(&store)
        };
        let mut client = jmail_protocol::imap::ImapClient::new(jmail_protocol::imap::ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);

        let refresher = FakeRefresher::failing();
        let err = engine
            .login_with_oauth("g@gmail.test", &refresher, 1_000_000)
            .await
            .expect_err("刷新失败必须上浮");
        assert_eq!(refresher.call_count(), 1, "07 §6：刷新失败限 1 次，不得重试");
        let msg = err.to_string();
        assert!(msg.contains("invalid_grant") || msg.contains("刷新失败"), "{msg}");
        let mut saw_failed = false;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev.kind, SyncEventKind::Failed) {
                saw_failed = true;
            }
        }
        assert!(saw_failed, "失败必须有 Failed 事件（门面据此提示「需重新授权」）");
        assert!(engine.creds.is_none(), "失败不得写入 creds");
        assert!(engine.oauth_session().access_token.is_none());
    }

    /// 缺 refresh token → 结构化 Config 错误（引导重新授权），不发网络请求。
    #[tokio::test]
    async fn oauth_missing_refresh_token_is_config_error() {
        let server = spawn_mini_imap(MiniImapConfig::new("g@gmail.test", "unused", vec![])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = {
            let store = db.lock().unwrap();
            store
                .insert_account(&NewAccountInput {
                    uuid: new_ulid(),
                    provider: Provider::Imap,
                    auth_type: AuthType::OAuth2,
                    email: "g@gmail.test".into(),
                    imap_host: Some("IMAP_HOST".into()),
                    imap_port: Some(993),
                    imap_security: Some(Security::Tls),
                    cred_ref: "cred:gmail".into(),
                    ..Default::default()
                })
                .unwrap()
        };
        let mut client = jmail_protocol::imap::ImapClient::new(jmail_protocol::imap::ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        let refresher = FakeRefresher::ok("tok-good", None, 3600);
        let err = engine
            .ensure_oauth_access_token(&refresher, 1_000_000)
            .await
            .expect_err("缺 refresh token 必须报 Config");
        assert!(matches!(err, SyncError::Config(_)), "{err:?}");
        assert_eq!(refresher.call_count(), 0, "无 refresh token 不得触网");
    }
}

/// 推荐安全口径（账户侧校验：OAuth 硬禁明文，07 §8.3）。
pub fn assert_transport_allowed(security: Security, is_oauth: bool) -> Result<(), SyncError> {
    if jmail_protocol::plaintext_allowed(security, is_oauth) {
        Ok(())
    } else {
        Err(SyncError::Config("OAuth 账户禁止明文 IMAP/SMTP（传输安全）".into()))
    }
}

// ── T2（相关改进）：收信窗口 → IMAP SINCE ─────────────────────────────

/// 全量口径阈值：`sync_window_days >= 36500`（100 年）视为「全量」——UI 的
/// 「不限/全部」档位落库值；`0` 同义（未配置）。
pub const SYNC_WINDOW_FULL_DAYS: i64 = 36500;

/// 封数窗口起点（既有行为抽成纯函数）：最近 `limit` 封的起始 uid，最小 1。
pub fn count_window_from(max_uid: u32, limit: u32) -> u32 {
    max_uid.saturating_sub(limit.saturating_sub(1)).max(1)
}

/// 时间窗口与封数窗口**取交集**（更严者生效）：
/// - `Some(min_uid)`：SINCE 命中的最小 uid → `max(封数起点, min_uid)`；
/// - `None`（窗口内零邮件）：返回 `max_uid+1` → 调用方 `from > max_uid` 即跳过拉取。
pub fn apply_since_uid(count_from: u32, max_uid: u32, since_min_uid: Option<u32>) -> u32 {
    match since_min_uid {
        Some(u) => count_from.max(u),
        None => max_uid.saturating_add(1),
    }
}

/// 收信窗口天数 + 当前时间 → RFC 3501 `SINCE` 日期串；`None` = 不裁剪（全量）。
///
/// 契约（相关改进）：`<=0` 或 `>=36500` = 全量；其余按「近 N 天」算到
/// UTC 日（IMAP SINCE 为日粒度，天然按日对齐）。
pub fn imap_since_date(window_days: i64, now_ms: i64) -> Option<String> {
    if window_days <= 0 || window_days >= SYNC_WINDOW_FULL_DAYS {
        return None;
    }
    let days = now_ms.div_euclid(86_400_000) - window_days;
    Some(jmail_protocol::imap::imap_date_from_days(days))
}


/// ENVELOPE 原文 → RFC 2047 解码副本（subject + 各地址显示名；email 地址域保持原样）。
/// 相关改进：IMAP 服务器在 ENVELOPE 里回传的是未解码 encoded-word 原文，
/// 不解码则列表/阅读页显示 `=?utf-8?B?…?= <info8@example.test>` 源码。
fn decode_envelope_rfc2047(mut e: jmail_protocol::Envelope) -> jmail_protocol::Envelope {
    use jmail_mail::decode_rfc2047;
    if let Some(s) = &mut e.subject {
        *s = decode_rfc2047(s);
    }
    let fix = |addrs: &mut Vec<jmail_model::Address>| {
        for a in addrs.iter_mut() {
            if let Some(n) = &mut a.name {
                if jmail_mail::has_encoded_words(n) {
                    *n = decode_rfc2047(n);
                }
            }
        }
    };
    fix(&mut e.from);
    fix(&mut e.sender);
    fix(&mut e.reply_to);
    fix(&mut e.to);
    fix(&mut e.cc);
    fix(&mut e.bcc);
    e
}

/// 结果命名空间（独立于 lib 旧骨架 SyncOutcome）。
pub mod outcome {
    /// 一轮同步的净结果。
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Outcome {
        pub pulled_new: u64,
        pub flags_updated: u64,
        pub orphaned: u64,
        /// 开发阶段 开发阶段#1：本轮 sync_op 回放统计。
        pub ops_done: u64,
        pub ops_failed: u64,
        pub ops_retried: u64,
        /// P0（0.8.21）：本轮失败（自动重试一次后仍失败）的文件夹数；
        /// >0 时 full_sync 仍返回 Ok（部分成功），失败夹 is_synced=false 可下一轮重试。
        pub folders_failed: u32,
    }

    /// 开发阶段：单次回放扫描的统计（replay_pending_ops 返回值）。
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct OpStats {
        pub done: u64,
        pub failed: u64,
        pub retried: u64,
    }
}

// ── T2（相关改进）：收信窗口纯函数单测（不触网）──────────────────────

#[cfg(test)]
mod window_tests {
    use super::*;

    /// 2026-12-11 12:00:00 UTC epoch ms（测试基准时刻）。
    const NOW: i64 = 1_796_990_400_000;

    #[test]
    fn window_zero_and_full_threshold_mean_no_trim() {
        // 契约：0 / >=36500 = 全量（不裁剪 → None）
        assert_eq!(imap_since_date(0, NOW), None);
        assert_eq!(imap_since_date(-1, NOW), None);
        assert_eq!(imap_since_date(SYNC_WINDOW_FULL_DAYS, NOW), None);
        assert_eq!(imap_since_date(36501, NOW), None);
    }

    #[test]
    fn window_days_map_to_rfc3501_since_dates() {
        // 30/90 天 → 正确日期的 IMAP 日期串（英文月缩写、日不补零）
        assert_eq!(imap_since_date(30, NOW).as_deref(), Some("11-Nov-2026"));
        assert_eq!(imap_since_date(90, NOW).as_deref(), Some("12-Sep-2026"));
        assert_eq!(imap_since_date(1, NOW).as_deref(), Some("10-Dec-2026"));
        // 往返一致（protocol 侧日期算法互逆）
        let d = imap_since_date(30, NOW).expect("since");
        assert_eq!(jmail_protocol::imap::imap_date_to_days(&d), Some(NOW.div_euclid(86_400_000) - 30));
    }

    #[test]
    fn count_window_semantics_unchanged() {
        // 既有封数窗口：最近 N 封，最小 1（500 封口径）
        assert_eq!(count_window_from(1000, 500), 501);
        assert_eq!(count_window_from(2, 500), 1);
        assert_eq!(count_window_from(1, 500), 1);
        assert_eq!(count_window_from(0, 500), 1);
    }

    #[test]
    fn since_and_count_windows_intersect() {
        // 封数窗口更严 → 用封数起点
        assert_eq!(apply_since_uid(501, 1000, Some(100)), 501);
        // 时间窗口更严 → 用 SINCE 命中最小 uid
        assert_eq!(apply_since_uid(501, 1000, Some(900)), 900);
        // 相等 → 同值
        assert_eq!(apply_since_uid(501, 1000, Some(501)), 501);
        // 窗口内零命中 → 越过 max_uid（调用方即跳过拉取）
        assert_eq!(apply_since_uid(501, 1000, None), 1001);
    }
}
