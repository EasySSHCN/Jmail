//! 同步引擎（07 §3 / D-13 / D-14）：全量首同步（folders + 最近 N=500 封 + FTS 索引）、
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
/// W26 接线（R-052 规则执行链）：`message_id` = 新邮件落库 rowid（仅
/// `MessageFetched` 逐封事件携带；门面据此在新邮件上应用过滤规则，
/// 汇总型 MessageFetched（IDLE 批量口径）恒 None）。内部类型，非 FFI 面。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEvent {
    pub account_id: i64,
    pub kind: SyncEventKind,
    pub folder: Option<String>,
    pub detail: String,
    /// 新邮件落库 rowid（W26；非逐封事件 = None）。
    pub message_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEventKind {
    Started,
    FolderSynced,
    MessageFetched,
    Completed,
    Failed,
    /// W12 R-020：用户取消（已拉取数据一致落库；编排据此推进下一账号）。
    Cancelled,
    /// W15 R-W4#1：pending sync_op 回放执行完成（detail 含 done/failed/retried 统计）。
    OpsReplayed,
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
    /// 首同步窗口（02 §5.2：默认近 90 天 / 批次 500 封口径，W1 以封数截断）。
    pub first_sync_limit: u32,
    pub events: mpsc::UnboundedSender<SyncEvent>,
    pub creds: Option<LoginCreds>,
    /// blob 存储句柄（M1-W3 HTML part 落 blobs；None = 测试态不存 HTML）。
    pub blob: Option<std::sync::Arc<jmail_store::BlobStore>>,
    /// W12 R-020：取消旗标（门面注册；Some = 支持取消。AtomicBool 置位后
    /// full_sync 在文件夹/消息边界安全终止——已拉取数据逐条落库，无半写）。
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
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
        }
    }

    /// W12 R-020：取消是否已请求（每次检查 = 一次原子 load，开销可忽略）。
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

    /// W26：逐封新邮件事件（携带落库 rowid——门面规则引擎消费点）。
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

    /// 全量首同步 + 增量（UIDVALIDITY 相等时按 last_uid+1 续拉，07 §3.2）。
    /// W12 R-020：每个文件夹边界与消息批次检查取消旗标——取消时已拉取数据
    /// 已逐条一致落库（单条 insert 原子），返回已完成 Outcome（pulledNew 等）。
    pub async fn full_sync(&mut self) -> Result<outcome::Outcome, SyncError> {
        self.emit(SyncEventKind::Started, None, "full_sync 开始");
        let mut outcome = outcome::Outcome::default();
        // W21 R-20261204-061：同步开头清一次同 special_use 存量重复行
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
        for (i, f) in folders.into_iter().enumerate() {
            if self.cancelled() {
                self.emit(
                    SyncEventKind::Cancelled,
                    None,
                    format!("用户取消（已完成 {i}/{folder_count} 文件夹；已拉取数据已落库）"),
                );
                return Ok(outcome);
            }
            // R-20261203-014：LIST 返回的 mailbox 名是 RFC 3501 modified UTF-7
            // 原编码（remote_name 原样入库，SELECT/EXAMINE 协议操作仍用它）；
            // display_name 存解码 UTF-8。special_use 有权威中文名映射；其余
            // 文件夹（&UXZO1mWHTvZZOQ- 等）经 modified UTF-7 解码显示。
            // W21 R-068：该 display 只作 INSERT 新夹兜底——upsert UPDATE 列清单
            // 已排除 display_name，用户映射中文永不被覆盖。
            // W21 R-20261204-069：LIST 无标志（None）≠ 撤销绑定——upsert COALESCE
            // 保留既有 special_use（前端默认组绑定不清除）；display 仍走 W6 契约
            //（无标志夹解码恒等，INBOX 解码恒等 'INBOX'）。
            let display = match f.special_use {
                Some(u) => match u {
                    jmail_model::SpecialUse::Inbox => "收件箱",
                    jmail_model::SpecialUse::Sent => "已发送",
                    jmail_model::SpecialUse::Drafts => "草稿箱",
                    jmail_model::SpecialUse::Trash => "已删除",
                    jmail_model::SpecialUse::Junk => "垃圾邮件",
                    jmail_model::SpecialUse::Archive => "归档",
                }
                .to_string(),
                None => jmail_mail::decode_modified_utf7(&f.name),
            };
            let folder_id = {
                let db = self.lock_db()?;
                db.upsert_folder(self.account_id, &f.name, &display, f.special_use, i as i64)?
            };
            // W21 R-20261204-061 → R-069 白名单收窄：仅归档夹参与合并去重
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
            let sel = self.provider.select(&f.name).await?;
            let remote_uv = sel.uidvalidity as i64;
            let local = {
                let db = self.lock_db()?;
                db.get_folder(folder_id)?
            };
            let local_uv = local.as_ref().map(|x| x.uidvalidity).unwrap_or(0);
            let local_last_uid = local.as_ref().map(|x| x.last_uid).unwrap_or(0);

            // generation：UIDVALIDITY 不等且本地已有该代邮件 → 旧代置 orphaned + 全量重拉（D-13）
            if local_uv != 0 && local_uv != remote_uv {
                let db = self.lock_db()?;
                let (n, _) = db.mark_orphaned_generation(folder_id, local_uv)?;
                outcome.orphaned += n as u64;
            }

            if sel.exists == 0 {
                let db = self.lock_db()?;
                db.update_folder_progress(folder_id, remote_uv, 0, sel.highest_modseq.unwrap_or(0) as i64, true)?;
                self.emit(SyncEventKind::FolderSynced, Some(f.name.clone()), "空文件夹");
                continue;
            }
            let max_uid = if sel.uidnext > 1 { sel.uidnext - 1 } else { sel.exists };
            // 增量：last_uid+1 续拉；首同步（或新 generation）：最近 N 封窗口
            let incremental = local_uv == remote_uv && local_last_uid > 0;
            let from: u32 = if incremental {
                (local_last_uid as u32).saturating_add(1)
            } else {
                max_uid.saturating_sub(self.first_sync_limit.saturating_sub(1)).max(1)
            };
            let mut pulled = 0u64;
            if from <= max_uid {
                let msgs = self.provider.fetch_uid_range(&f.name, from, max_uid).await?;
                // M1-W3 缺口 #9：正文批量取（UID FETCH n:m (BODY.PEEK[TEXT])，单 RTT/批，
                // 500 封 500 RTT → 1 RTT）；批量失败回退逐封 fetch_body（W1 口径兜底）。
                let bodies: std::collections::HashMap<u32, Vec<u8>> =
                    match self.provider.fetch_body_range(&f.name, from, max_uid).await {
                        Ok(v) => v.into_iter().collect(),
                        Err(_) => std::collections::HashMap::new(),
                    };
                for fm in msgs {
                    // W12 R-020：消息边界取消点（已插入条目完整、未处理条目留待
                    // 下次增量续拉——uid 窗口语义天然续传）
                    if self.cancelled() {
                        outcome.pulled_new += pulled;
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
                                (from + pulled as u32).saturating_sub(1) as i64,
                                sel.highest_modseq.unwrap_or(0) as i64,
                                true,
                            )?;
                        }
                        return Ok(outcome);
                    }
                    let body = match bodies.get(&fm.uid) {
                        Some(b) => Some(b.clone()),
                        None => self.provider.fetch_body(&f.name, fm.uid).await.ok(),
                    };
                    // M1-W3 缺口 #8：HTML part → zstd+AEAD blobs → body_html_ref
                    let html_ref = body
                        .as_deref()
                        .and_then(jmail_mail::html_from_body_section)
                        .and_then(|html| {
                            self.blob
                                .as_ref()
                                .and_then(|store| store.write(self.account_id, html.as_bytes()).ok())
                        });
                    let mut new =
                        to_new_message(self.account_id, folder_id, remote_uv, &fm, body.as_deref());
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
                            if let Some(b) = &body {
                                let text = jmail_mail::text_from_body_section(b);
                                let atts = jmail_mail::extract_attachments(b);
                                let db = self.lock_db()?;
                                db.update_message_body(id, &text, "", FetchState::Full)?;
                                // R-20261203-018：附件元数据入库（attachment 表，
                                // part_path = IMAP BODY[part] 路径；正文不落 blob）
                                db.replace_attachments(id, &atts)?;
                            }
                            // W26：逐封新邮件事件（正文/附件就绪后发出；门面规则引擎
                            // 在 sync 收尾按这些 rowid 应用 incoming 过滤规则）。
                            self.emit_new_message(Some(f.name.clone()), id);
                        }
                        InsertOutcome::DedupFlagsUpdated(id) => {
                            outcome.flags_updated += 1;
                            let _ = id;
                        }
                    }
                    let _ = uid;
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
            outcome.pulled_new += pulled;
            self.emit(
                SyncEventKind::FolderSynced,
                Some(f.name.clone()),
                format!("文件夹 {}/{}：拉新 {pulled}", i + 1, folder_count),
            );
        }
        // W15 R-W4#1：同步收尾回放 pending sync_op（UID STORE FLAGS 上行；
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
        self.emit(
            SyncEventKind::Completed,
            None,
            format!(
                "全量完成：拉新 {} 封{}",
                outcome.pulled_new,
                if ops.done + ops.failed + ops.retried > 0 {
                    format!("；上推 {} 条", ops.done)
                } else {
                    String::new()
                }
            ),
        );
        Ok(outcome)
    }

    /// W15 R-W4#1：pending sync_op 回放执行器（D-14 冲突表落地；W1~W13 仅决策
    /// 函数 + 入队，本轮补齐真实上推）。每个同步回合收尾调用一次（IDLE 增量
    /// 轮不回放——全量回合天然按账户节奏退避）。
    ///
    /// 语义（07 §3.4 / D-14）：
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
        // W35-F9（R-103⑬ 卡点 B 真凶行）：同轮「已尝试」集合——退避 op 留 pending
        // 会被下一轮取数重新捞出，不剔除则同一 op 一轮内连环重试直至烧穿
        // MAX_ATTEMPTS（原「失败即 return 整轮」恰好掩盖了该路径）。凡被下方
        // for 消费过的 op（done/failed/退避/死信/等待）一律登记，取数后剔除。
        let mut tried: std::collections::HashSet<i64> = std::collections::HashSet::new();
        // W35-F9：本轮 create 失败的远端名前缀——后代 create/move 依赖未收敛，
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
            // R-20261204-103⑪（W35 追加修复）：回放按依赖序排——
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
                // W35-F9：登记「本轮已尝试」——失败退避的 op 留 pending，若无此登记
                // 会在下一轮取数被重新捞出、同一轮内连环重试直至烧穿 MAX_ATTEMPTS。
                tried.insert(op.id);
                if op.op_type != SyncOpType::Flags {
                    // R-20261204-103⑪（W35）：create_folder 意图回放（ADR v0.2b
                    // 离线容错闭环）——原回放器对非 Flags 一律 `continue`（死信），
                    // 本地先行新建的夹**永不上行** → 转移/复制到该夹远端 COPY
                    // 必被拒 `[NONEXISTENT] Folder not exist!`（LB 副本实测：
                    // 111(INBOX/111)、222(其他文件夹/222) 均 isSynced=false 停滞）。
                    // 载荷 `{"op":"create_folder","remote_name","folder_id"}`；
                    // 其余 Append（邮件上行，附件管道后续波）维持跳过。
                    let payload: serde_json::Value =
                        serde_json::from_str(&op.payload_json).unwrap_or(serde_json::Value::Null);
                    let kind = payload.get("op").and_then(|v| v.as_str());
                    let is_create = kind == Some("create_folder");
                    // W35 追加：move/copy_message 意图同样不再死信——落下方公共段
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
                        // W35-F9：祖先链已在本轮退避 → 本 op 等待下一轮（attempts 不涨）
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
                            // R-103⑪ 追加：远端已确认落地 → 置 is_synced（单列，
                            // 不覆盖收取权威字段）。此前回放成功不动标志，本地先行
                            // 夹在收取轮 LIST 未刷出的窗口里恒 false（W35 实证）。
                            // W35-F9：陈旧载荷防御——夹删除后 rowid 复用会让 payload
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
                            // R-103⑪ 追加修复（真凶行）：原 `contains("exist")` 裸匹配
                            // 把**失败**文案 "[NONEXISTENT] Folder not exist!" /
                            // "NONEXISTENT…" 一并误判为幂等成功 → op 假标 Done 永不
                            // 重试 → LB 双副本传播窗口内子夹建夹永久停滞（W35 实测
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
                                // W35-F9（卡点 B 真凶行）：不再 `return` 终止整轮——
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
                                // W35-F9：登记失败前缀（后代本轮等待）+ 阻塞原文上浮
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
                // ── R-20261204-103⑪（W35 追加）：move/copy_message 意图回放 ──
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
                    // W35-F9：目标夹祖先链已在本轮退避 → 本 op 等待下一轮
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
                                // W35-F9：不再 return 整轮终止——登记目标前缀（同目标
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
                                        // W35-F9：远端名一致守卫（陈旧 rowid 载荷防御，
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
                                        // W35-F9：不 return 整轮终止；登记目标前缀 + 上浮原文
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
                                    // W35-F9：不 return 整轮终止；登记目标前缀 + 上浮原文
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
                // D-14 目标存在性校验：(folder, uidvalidity) 仍匹配
                let folder = {
                    let db = self.lock_db()?;
                    db.get_folder(folder_id)?
                };
                let Some(f) = folder else {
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

    /// R-20261204-103⑪（W35 追加）：move/copy 意图回放的单次 COPY 尝试——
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
                    let bodies: std::collections::HashMap<u32, Vec<u8>> =
                        match self.provider.fetch_body_range(folder_name, from, max_uid).await {
                            Ok(v) => v.into_iter().collect(),
                            Err(_) => std::collections::HashMap::new(),
                        };
                    let mut pulled = 0u64;
                    for fm in msgs {
                        let body = match bodies.get(&fm.uid) {
                            Some(b) => Some(b.clone()),
                            None => self.provider.fetch_body(folder_name, fm.uid).await.ok(),
                        };
                        let html_ref = body
                            .as_deref()
                            .and_then(jmail_mail::html_from_body_section)
                            .and_then(|html| {
                                self.blob
                                    .as_ref()
                                    .and_then(|store| store.write(self.account_id, html.as_bytes()).ok())
                            });
                        let mut new =
                            to_new_message(self.account_id, f.id, sel.uidvalidity as i64, &fm, body.as_deref());
                        new.body_html_ref = html_ref;
                        let db = self.lock_db()?;
                        if let InsertOutcome::Inserted(id) = db.insert_message(&new)? {
                            pulled += 1;
                            if let Some(b) = &body {
                                let text = jmail_mail::text_from_body_section(b);
                                let atts = jmail_mail::extract_attachments(b);
                                db.update_message_body(id, &text, "", FetchState::Full)?;
                                // R-20261203-018：IDLE 增量邮件附件元数据同步入库
                                db.replace_attachments(id, &atts)?;
                            }
                            // W26：IDLE 逐封新邮件事件（同 full_sync 口径）。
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
            match self.idle_step(folder_name, budget).await {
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
                    tokio::time::sleep(std::time::Duration::from_millis(
                        jmail_protocol::idle_reconnect_backoff_ms(failures),
                    ))
                    .await;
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

/// FetchedMessage → store 载荷（W1：received_at 用本机时钟；INTERNALDATE 解析 → W2）。
/// R-20261203-006：ENVELOPE/BODY[TEXT] 均为未解码原文 → subject/地址显示名经
/// RFC 2047 解码；正文段经 multipart 展平 + 传输解码 + charset 转换（jmail-mail）。
pub fn to_new_message(
    account_id: i64,
    folder_id: i64,
    uidvalidity: i64,
    fm: &jmail_protocol::FetchedMessage,
    body_text_section: Option<&[u8]>,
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
    // BODY[TEXT] 段 → 纯文本（R-006：multipart 展平 + base64/QP + gb18030 等 charset）
    let body_text = body_text_section.map(jmail_mail::text_from_body_section).unwrap_or_default();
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
        reply_to_json: addr_json(&env.reply_to),
        sent_at: None,
        received_at: jmail_model::now_epoch_ms(),
        size: fm.size.unwrap_or(0) as i64,
        flags: msg_flags::from_imap(&fm.flags),
        // R-20261203-016/018：has_attachments 与 attachment 表数据同源校准——
        // 直接以 extract_attachments 非空为真值（结构检测同判定，入库即有附件行）。
        has_attachments: body_text_section
            .map(|sec| !jmail_mail::extract_attachments(sec).is_empty())
            .unwrap_or(false),
        body_html_ref: None,
        raw_ref: None,
        fetch_state: if body_text_section.is_some() { FetchState::Full } else { FetchState::HeaderOnly },
        risk_flags: 0,
        auth_results: None,
    }
}

/// 推荐安全口径（账户侧校验：OAuth 硬禁明文，07 §8.3）。
pub fn assert_transport_allowed(security: Security, is_oauth: bool) -> Result<(), SyncError> {
    if jmail_protocol::plaintext_allowed(security, is_oauth) {
        Ok(())
    } else {
        Err(SyncError::Config("OAuth 账户禁止明文 IMAP/SMTP（D-16）".into()))
    }
}

/// ENVELOPE 原文 → RFC 2047 解码副本（subject + 各地址显示名；email 地址域保持原样）。
/// R-20261203-006：IMAP 服务器在 ENVELOPE 里回传的是未解码 encoded-word 原文，
/// 不解码则列表/阅读页显示 `=?utf-8?B?…?= <info8@qq.com>` 源码。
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
        /// W15 R-W4#1：本轮 sync_op 回放统计。
        pub ops_done: u64,
        pub ops_failed: u64,
        pub ops_retried: u64,
    }

    /// W15：单次回放扫描的统计（replay_pending_ops 返回值）。
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct OpStats {
        pub done: u64,
        pub failed: u64,
        pub retried: u64,
    }
}
