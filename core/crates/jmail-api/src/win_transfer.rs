//! Windows 专用传输后端（相关改进；**非 UniFFI 导出**）。
//!
//! 本模块只提供 Windows 壳可调用的新方法（`impl JmailCore` 不在 `#[uniffi::export]`
//! 块内 → UniFFI 绑定零变化，Android/Harmony/既有平台 API 语义零改动）：
//!
//! 1. **相关改进 同账号移动：本地先行 + 后台 IMAP + 失败事务回滚**
//!    `win_move_messages_local_first`：同步完成本地迁移（单事务）并立即返回，
//!    后台任务执行 IMAP COPY + 源夹清理；远端失败时事件回调（Windows 壳转 Tauri
//!    事件）携带服务器原文错误，并把本批本地已移动的 N 封**事务性移回原文件夹**。
//!    批量全成/全回滚：远端阶段先完成所有 COPY 再清理源夹；任一封 COPY 硬失败时
//!    反向删除已 COPY 的目标副本（尽力而为）且不清理源夹，然后本地整批回滚。
//!    成功静默（不回调）。
//!
//! 2. **相关改进 跨账号拖拽复制**
//!    `win_copy_messages_cross_account`：目标账号必须是 IMAP（POP3/Gmail/JMAP 拒绝
//!    并返回原因）；用目标账号 IMAP 凭据对源邮件原文（raw_ref 优先，缺失时按字段
//!    重建 RFC822）执行 APPEND 上传到目标文件夹；本地在目标账号插入副本行，源账号
//!    原邮件（本地 + 远端）保持不动。支持批量、逐项失败、按「源 message uuid +
//!    目标文件夹」幂等（meta 表持久记录）。
//!
//! 幂等：
//! - 移动：`request_id` 作为幂等键（meta `win_move_req:<target>:<id>` 缓存受理结果，
//!   重放同一请求不重复触网/重复迁移）；已位于目标文件夹的邮件计入 `already_in_target`
//!   不重复处理；回滚 SQL 带 `folder_id = 目标夹` 守卫（重复回滚幂等）。
//! - 复制：每项成功后在 meta 记 `win_xcopy_item:<target_folder>:<source_uuid>`；
//!   重放同一项不重复 APPEND（计入 `skipped`）。

use super::*;
use jmail_model::Provider;
use rusqlite::{params, OptionalExtension};

/// Windows 门面回调类型：后台任务结果事件（仅失败时触发；成功静默）。
pub type WinMoveEventCallback = Arc<dyn Fn(WinMoveAsyncEvent) + Send + Sync>;

/// 相关改进 同步受理结果（命令返回值；本地迁移此刻已完成）。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinMoveAccepted {
    /// 本次批量移动的稳定标识（事件 / 状态查询用）。
    pub batch_id: String,
    /// 本次调用在本地事务中移动的 message id（去重后保序；目标夹已移入的 id 在前，
    /// 其余按输入顺序）。回滚对象就是这个集合。
    pub moved: Vec<i64>,
    /// 调用时已位于目标文件夹的 message id（幂等 no-op，不进入后台任务/不回滚）。
    pub already_in_target: Vec<i64>,
}

/// 相关改进 后台失败事件（仅失败时回调/发事件；成功不回调）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinMoveAsyncEvent {
    pub batch_id: String,
    pub account_id: i64,
    pub target_folder_id: i64,
    /// `failed_rolled_back`（本批全部本地移回成功）| `rollback_partial`（部分未能移回）。
    pub state: String,
    /// 逐封具体失败（IMAP 服务器错误原文；同批被连带回滚的项会注明「同批其他邮件
    /// 移动失败，已整体回滚：<原文>」）。
    pub failed: Vec<MoveBatchFailure>,
    /// 已成功移回原文件夹的 message id。
    pub rolled_back: Vec<i64>,
    /// 未能移回原文件夹的 message id 与原因（如后台期间被再次移动/删除）。
    pub rollback_failed: Vec<MoveBatchFailure>,
    /// 本批本地迁移总数（= 回滚尝试总数）。
    pub moved_count: usize,
    /// 清理远端已 COPY 的目标副本时的提示（尽力而为；空 = 全部清理或无需清理）。
    #[serde(default)]
    pub cleanup_errors: Vec<String>,
    /// 面向用户的摘要文案（含错误原文与「已移回」数量）。
    pub message: String,
}

/// 相关改进 跨账号复制：单项失败详情。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossAccountCopyFailure {
    pub message_id: i64,
    pub error: String,
}

/// 相关改进 跨账号复制结果（逐项清楚）。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossAccountCopyResult {
    pub target_account_id: i64,
    pub target_folder_id: i64,
    /// 本次调用在目标账号新建副本的源 message id（保序）。
    pub copied: Vec<i64>,
    /// 之前已复制过（幂等跳过）的源 message id。
    pub skipped: Vec<i64>,
    /// 失败项（message_id + 可读原因；服务器拒绝时保留原文）。
    pub failed: Vec<CrossAccountCopyFailure>,
}

/// 单封移动计划项（本地先行 + 后台远端任务的最小上下文）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WinMovePlanItem {
    message_id: i64,
    account_id: i64,
    source_folder_id: i64,
    target_folder_id: i64,
    uid: i64,
    source_remote: String,
    target_remote: String,
    message_id_header: String,
}

/// 后台远端阶段结果：失败非空 = 整批失败（调用方负责本地回滚 + 事件）。
struct WinRemoteMoveOutcome {
    uid_updates: Vec<(i64, i64)>,
    failures: Vec<MoveBatchFailure>,
    cleanup_errors: Vec<String>,
}

/// 目标夹新 uid 解析（COPYUID 缺失时）：目标夹按 Message-ID 搜索 → 回退 UIDNEXT-1，
/// 最后尽量重选源夹（同 batch_copy_group 口径）。
async fn win_resolve_target_uid(
    c: &mut ImapClient,
    source_remote: &str,
    target_remote: &str,
    message_id_header: &str,
) -> i64 {
    use jmail_protocol::MailProvider as _;
    let mut new_uid: i64 = 0;
    if !message_id_header.is_empty() {
        if c.select(target_remote).await.is_ok() {
            if let Ok(hits) = c.search_uid_message_id(target_remote, message_id_header).await {
                if let Some(u) = hits.last() {
                    new_uid = *u as i64;
                }
            }
        }
    }
    if new_uid == 0 {
        if let Ok(sel) = c.select(target_remote).await {
            if sel.uidnext > 1 {
                new_uid = sel.uidnext as i64 - 1;
            }
        }
    }
    let _ = c.select(source_remote).await;
    new_uid
}

/// 远端阶段（在 tokio 任务内执行）：
/// - Phase A：按源夹分组逐封 COPY；**先不清理源夹**；
/// - 任一硬失败 → 反向删除本批已 COPY 的目标副本（尽力而为），不删源，返回 failures；
/// - 全部 COPY 成功 → Phase B 才批量 `\Deleted` + CLOSE 清理各源夹（尽力而为，
///   失败只记 stderr，与既有 move「COPY 成功=完成点」语义一致）。
async fn win_remote_move_batch(
    icfg: ImapConfig,
    user: String,
    secret: String,
    items: Vec<WinMovePlanItem>,
) -> WinRemoteMoveOutcome {
    use jmail_protocol::MailProvider as _;
    let fail_all = |msg: String| -> WinRemoteMoveOutcome {
        WinRemoteMoveOutcome {
            uid_updates: Vec::new(),
            failures: items
                .iter()
                .map(|it| MoveBatchFailure { message_id: it.message_id, error: msg.clone() })
                .collect(),
            cleanup_errors: Vec::new(),
        }
    };
    let mut c = ImapClient::new(icfg);
    if let Err(e) = c.connect().await {
        return fail_all(format!("连接 IMAP 服务器失败: {e}"));
    }
    if let Err(e) = c.login(&user, &secret).await {
        let _ = c.logout().await;
        return fail_all(format!("IMAP 登录失败: {e}"));
    }

    // 按源夹分组（保序）
    let mut groups: Vec<(String, Vec<WinMovePlanItem>)> = Vec::new();
    for it in &items {
        if let Some(g) = groups.iter_mut().find(|(s, _)| *s == it.source_remote) {
            g.1.push(it.clone());
        } else {
            groups.push((it.source_remote.clone(), vec![it.clone()]));
        }
    }

    let mut uid_updates: Vec<(i64, i64)> = Vec::new();
    let mut failures: Vec<MoveBatchFailure> = Vec::new();
    let mut cleanup_errors: Vec<String> = Vec::new();
    // (target_remote, target_new_uid) 已 COPY 的目标副本（失败时反向清理）
    let mut copied_targets: Vec<(String, i64)> = Vec::new();
    // (source_remote, source_uids) 全部成功后待清理的源夹 uid
    let mut copied_sources: Vec<(String, Vec<u32>)> = Vec::new();
    let mut unknown_copied_targets: usize = 0;
    let mut first_error: Option<String> = None;

    // ── Phase A：逐组 COPY（不清理源夹）────────────────────────────────────
    for (source_remote, group) in &groups {
        if let Some(err0) = first_error.clone() {
            for it in group {
                failures.push(MoveBatchFailure {
                    message_id: it.message_id,
                    error: format!("同批其他邮件移动失败，已整体回滚：{err0}"),
                });
            }
            continue;
        }
        if let Err(e) = c.select(source_remote).await {
            let msg = format!("选择源文件夹 {source_remote} 失败: {e}");
            for it in group {
                failures.push(MoveBatchFailure { message_id: it.message_id, error: msg.clone() });
            }
            first_error = Some(msg);
            continue;
        }
        let mut group_ok: Vec<(i64, i64, bool)> = Vec::new(); // (mid, new_uid, was_copied)
        let mut group_fail: Vec<(i64, String)> = Vec::new();
        let mut group_source_uids: Vec<u32> = Vec::new();
        for it in group {
            let uid = it.uid as u32;
            match batch_copy_one(
                &mut c,
                source_remote,
                &it.target_remote,
                uid,
                &it.message_id_header,
            )
            .await
            {
                BatchCopyAttempt::Failed(err) => group_fail.push((it.message_id, err)),
                BatchCopyAttempt::Stale => group_ok.push((it.message_id, 0, false)),
                BatchCopyAttempt::Copied(cv) => {
                    let mut new_uid = cv
                        .and_then(|(_, u)| if u > 0 { Some(u as i64) } else { None })
                        .unwrap_or(0);
                    if new_uid == 0 {
                        new_uid = win_resolve_target_uid(
                            &mut c,
                            source_remote,
                            &it.target_remote,
                            &it.message_id_header,
                        )
                        .await;
                    }
                    group_ok.push((it.message_id, new_uid, true));
                    group_source_uids.push(uid);
                }
            }
        }
        if group_fail.is_empty() {
            for (mid, nu, was_copied) in group_ok {
                if was_copied {
                    if nu > 0 {
                        uid_updates.push((mid, nu));
                        copied_targets.push((group[0].target_remote.clone(), nu));
                    } else {
                        unknown_copied_targets += 1;
                    }
                }
            }
            copied_sources.push((source_remote.clone(), group_source_uids));
        } else {
            let err0 = group_fail[0].1.clone();
            for (mid, e) in group_fail {
                failures.push(MoveBatchFailure { message_id: mid, error: e });
            }
            for (mid, nu, was_copied) in group_ok {
                if was_copied {
                    if nu > 0 {
                        copied_targets.push((group[0].target_remote.clone(), nu));
                    } else {
                        unknown_copied_targets += 1;
                    }
                }
                failures.push(MoveBatchFailure {
                    message_id: mid,
                    error: format!("同批其他邮件移动失败，已整体回滚：{err0}"),
                });
            }
            if first_error.is_none() {
                first_error = Some(err0);
            }
        }
    }

    if first_error.is_some() {
        // 失败：反向清理已 COPY 的目标副本（尽力而为）。
        if unknown_copied_targets > 0 {
            cleanup_errors.push(format!(
                "{unknown_copied_targets} 封已上传的目标副本无法确定新 UID，未自动清理（同步后可能重复）"
            ));
        }
        let mut by_target: Vec<(String, Vec<i64>)> = Vec::new();
        for (t, u) in copied_targets {
            if let Some(g) = by_target.iter_mut().find(|(name, _)| *name == t) {
                g.1.push(u);
            } else {
                by_target.push((t, vec![u]));
            }
        }
        for (target, uids) in by_target {
            if let Err(e) = c.select(&target).await {
                cleanup_errors.push(format!("清理目标文件夹 {target} 失败: {e}"));
                continue;
            }
            let uid_set = uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
            if let Err(e) = c.store_flags(&target, &uid_set, "+FLAGS.SILENT (\\Deleted)").await {
                cleanup_errors.push(format!("标记目标副本删除失败（{target} / {uid_set}）: {e}"));
                continue;
            }
            if let Err(e) = c.expunge_folder(&target).await {
                cleanup_errors.push(format!("清理目标副本 EXPUNGE 失败（{target}）: {e}"));
            }
        }
        let _ = c.logout().await;
        return WinRemoteMoveOutcome { uid_updates: Vec::new(), failures, cleanup_errors };
    }

    // ── Phase B：全部 COPY 成功 → 批量清理源夹（尽力而为，同既有 move 语义）──
    for (source_remote, uids) in copied_sources {
        if uids.is_empty() {
            continue;
        }
        let uid_set = uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        if let Err(e) = c.select(&source_remote).await {
            eprintln!("Jmail: WIN MOVE 失败清理前重选源夹 {source_remote} 失败（忽略）: {e}");
            continue;
        }
        if let Err(e) = c.store_flags(&source_remote, &uid_set, "+FLAGS.SILENT (\\Deleted)").await {
            eprintln!("Jmail: WIN MOVE 源夹 {source_remote} \\Deleted 标记失败（转移已生效，忽略）: {e}");
        }
        if let Err(e) = c.expunge_folder(&source_remote).await {
            eprintln!("Jmail: WIN MOVE 源夹 {source_remote} EXPUNGE 失败（转移已生效，忽略）: {e}");
        }
    }
    let _ = c.logout().await;
    WinRemoteMoveOutcome { uid_updates, failures, cleanup_errors }
}

impl JmailCore {
    /// 后台执行远端阶段（网络在 tokio 任务内，同既有 move 路径）。
    async fn win_run_remote_move(&self, items: &[WinMovePlanItem]) -> WinRemoteMoveOutcome {
        let account_id = items[0].account_id;
        let (icfg, user, secret, is_oauth) = match self.imap_params(account_id).await {
            Ok(v) => v,
            Err(e) => {
                let msg = e.to_string();
                return WinRemoteMoveOutcome {
                    uid_updates: Vec::new(),
                    failures: items
                        .iter()
                        .map(|it| MoveBatchFailure { message_id: it.message_id, error: msg.clone() })
                        .collect(),
                    cleanup_errors: Vec::new(),
                };
            }
        };
        if is_oauth {
            let msg = "OAuth 账户远端操作暂未支持（本轮）".to_string();
            return WinRemoteMoveOutcome {
                uid_updates: Vec::new(),
                failures: items
                    .iter()
                    .map(|it| MoveBatchFailure { message_id: it.message_id, error: msg.clone() })
                    .collect(),
                cleanup_errors: Vec::new(),
            };
        }
        let rt = self.rt.clone();
        let items_owned = items.to_vec();
        let fut = rt.spawn(async move {
            win_remote_move_batch(icfg, user, secret, items_owned).await
        });
        match fut.await {
            Ok(outcome) => outcome,
            Err(e) => {
                let msg = format!("批量移动任务失败: {e}");
                WinRemoteMoveOutcome {
                    uid_updates: Vec::new(),
                    failures: items
                        .iter()
                        .map(|it| MoveBatchFailure { message_id: it.message_id, error: msg.clone() })
                        .collect(),
                    cleanup_errors: Vec::new(),
                }
            }
        }
    }

    /// 相关改进：Windows 同账号移动——本地先行、后台 IMAP、失败事务回滚。
    ///
    /// 调用前校验（全部通过才落本地；任一不通过返回 Err 且零改动）：
    /// - 目标夹存在；空集返回空受理；
    /// - 所有 message 存在且与目标夹同账号（跨账号请走 `win_copy_messages_cross_account`）；
    /// - 已位于目标夹的邮件计入 `already_in_target`（幂等 no-op）。
    ///
    /// 本地迁移与 sync_op 审计日志在**单事务**内完成；返回后后台任务执行
    /// COPY → 源夹清理。后台失败：本地整批移回原文件夹（单事务、`folder_id`
    /// 守卫幂等），并经 `on_event` 回调一次失败事件；成功不回调（静默）。
    ///
    /// 非 UniFFI：本方法所在 impl 块不在 `#[uniffi::export]` 内。
    pub fn win_move_messages_local_first(
        self: &Arc<Self>,
        message_ids: Vec<i64>,
        target_folder_id: i64,
        request_id: Option<String>,
        on_event: WinMoveEventCallback,
    ) -> Result<WinMoveAccepted, JmailError> {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<i64> = message_ids.into_iter().filter(|id| seen.insert(*id)).collect();
        let req_key = request_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("win_move_req:{target_folder_id}:{s}"));

        let g = self
            .db
            .lock()
            .map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;

        // 幂等：同一 request_id 重放 → 直接返回上次受理结果（不重复迁移/触网）
        if let Some(k) = &req_key {
            if let Some(cached) = g.meta_get(k).map_err(JmailError::from)? {
                if let Ok(acc) = serde_json::from_str::<WinMoveAccepted>(&cached) {
                    return Ok(acc);
                }
            }
        }

        if ids.is_empty() {
            return Ok(WinMoveAccepted {
                batch_id: jmail_model::new_ulid(),
                moved: Vec::new(),
                already_in_target: Vec::new(),
            });
        }

        let target = g
            .get_folder(target_folder_id)?
            .ok_or_else(|| JmailError::NotFound(format!("folder {target_folder_id}")))?;
        let target_account_id = target.account_id;
        let target_remote = target.remote_name.clone();

        let mut items: Vec<WinMovePlanItem> = Vec::new();
        let mut already_in_target: Vec<i64> = Vec::new();
        for mid in &ids {
            let m = g
                .get_message(*mid)?
                .ok_or_else(|| JmailError::NotFound(format!("message {mid}")))?;
            if m.account_id != target_account_id {
                return Err(JmailError::Config(format!(
                    "目标文件夹跨账号：邮件 {mid} 不属于目标文件夹所在账号（跨账号拖拽请使用复制）"
                )));
            }
            if m.folder_id == target_folder_id {
                already_in_target.push(*mid);
                continue;
            }
            let f = g
                .get_folder(m.folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {}", m.folder_id)))?;
            items.push(WinMovePlanItem {
                message_id: *mid,
                account_id: m.account_id,
                source_folder_id: m.folder_id,
                target_folder_id,
                uid: m.uid,
                source_remote: f.remote_name,
                target_remote: target_remote.clone(),
                message_id_header: m.message_id,
            });
        }

        let batch_id = jmail_model::new_ulid();
        let accepted = WinMoveAccepted {
            batch_id: batch_id.clone(),
            moved: items.iter().map(|it| it.message_id).collect(),
            already_in_target: already_in_target.clone(),
        };
        if items.is_empty() {
            // 全部已在目标夹：幂等 no-op，无需后台任务/事件。
            if let Some(k) = &req_key {
                let s = serde_json::to_string(&accepted)
                    .map_err(|e| JmailError::Store(format!("序列化受理结果失败: {e}")))?;
                g.meta_set(k, &s).map_err(JmailError::from)?;
            }
            return Ok(accepted);
        }

        // 本地迁移 + sync_op 审计日志：单事务（全成/全不落）。
        let journal_id: i64 = {
            let tx = g
                .conn
                .unchecked_transaction()
                .map_err(|e| JmailError::Store(format!("开启本地移动事务失败: {e}")))?;
            for it in &items {
                let n = tx
                    .execute(
                        "UPDATE message SET folder_id = ?2 WHERE id = ?1 AND folder_id = ?3",
                        params![it.message_id, target_folder_id, it.source_folder_id],
                    )
                    .map_err(|e| JmailError::Store(format!("本地移动邮件 {} 失败: {e}", it.message_id)))?;
                if n != 1 {
                    return Err(JmailError::Store(format!(
                        "本地移动失败：邮件 {} 已不在原文件夹（状态已变化）",
                        it.message_id
                    )));
                }
            }
            let payload = serde_json::json!({
                "op": "win_async_move",
                "batch_id": batch_id.clone(),
                "items": &items,
            });
            tx.execute(
                "INSERT INTO sync_op(account_id, folder_id, message_id, op_type, payload_json, state, attempts, created_at) \
                 VALUES (?1, ?2, NULL, 'append', ?3, 'pending', 0, ?4)",
                params![
                    target_account_id,
                    target_folder_id,
                    payload.to_string(),
                    jmail_model::now_epoch_ms()
                ],
            )
            .map_err(|e| JmailError::Store(format!("写入移动日志失败: {e}")))?;
            let jid = tx.last_insert_rowid();
            // 批次状态初始为 pending（背景任务收尾/回滚后改写 succeeded / failed_rolled_back）。
            let pending = serde_json::json!({
                "batchId": batch_id.clone(),
                "state": "pending",
                "moved": accepted.moved.clone(),
                "failed": [],
                "rolledBack": [],
            });
            tx.execute(
                "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                params![format!("win_move_batch:{batch_id}"), pending.to_string()],
            )
            .map_err(|e| JmailError::Store(format!("写入批次状态失败: {e}")))?;
            if let Some(k) = &req_key {
                let s = serde_json::to_string(&accepted)
                    .map_err(|e| JmailError::Store(format!("序列化受理结果失败: {e}")))?;
                tx.execute(
                    "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                    params![k, s],
                )
                .map_err(|e| JmailError::Store(format!("写入幂等记录失败: {e}")))?;
            }
            tx.commit()
                .map_err(|e| JmailError::Store(format!("提交本地移动事务失败: {e}")))?;
            jid
        };
        drop(g);

        let core = Arc::clone(self);
        let cb = on_event;
        let items_for_task = items.clone();
        let batch_for_task = batch_id.clone();
        let req_key_for_task = req_key.clone();
        self.rt.spawn(async move {
            let outcome = core.win_run_remote_move(&items_for_task).await;
            if outcome.failures.is_empty() {
                // 成功：静默（不回调）；uid 回写尽力而为（撞键忽略——下次同步收敛）。
                let g = match core.db.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                for (mid, new_uid) in &outcome.uid_updates {
                    let _ = g.set_message_uid(*mid, *new_uid);
                }
                if let Err(e) =
                    g.update_sync_op_state(journal_id, jmail_model::OpState::Done, 0, Some(jmail_model::now_epoch_ms()))
                {
                    eprintln!("Jmail: WIN MOVE 日志收尾(Done)失败: {e}");
                }
                let status = serde_json::json!({
                    "batchId": batch_for_task,
                    "state": "succeeded",
                    "moved": items_for_task.iter().map(|it| it.message_id).collect::<Vec<_>>(),
                    "failed": [],
                    "rolledBack": [],
                });
                let _ = g.meta_set(&format!("win_move_batch:{batch_for_task}"), &status.to_string());
                return;
            }

            // 失败：本地事务性移回原文件夹（守卫 folder_id == 目标夹；重复回滚幂等）。
            let (rolled_back, rollback_failed, db_err) = {
                let g = match core.db.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                let attempt = (|| -> Result<(Vec<i64>, Vec<MoveBatchFailure>), JmailError> {
                    let tx = g
                        .conn
                        .unchecked_transaction()
                        .map_err(|e| JmailError::Store(format!("开启回滚事务失败: {e}")))?;
                    let mut rolled: Vec<i64> = Vec::new();
                    let mut rf: Vec<MoveBatchFailure> = Vec::new();
                    for it in &items_for_task {
                        let n = tx
                            .execute(
                                "UPDATE message SET folder_id = ?1 WHERE id = ?2 AND folder_id = ?3",
                                params![it.source_folder_id, it.message_id, it.target_folder_id],
                            )
                            .map_err(|e| JmailError::Store(format!("回滚邮件 {} 失败: {e}", it.message_id)))?;
                        if n == 1 {
                            rolled.push(it.message_id);
                            continue;
                        }
                        let cur: Option<i64> = tx
                            .query_row(
                                "SELECT folder_id FROM message WHERE id = ?1",
                                [it.message_id],
                                |r| r.get(0),
                            )
                            .optional()
                            .map_err(|e| JmailError::Store(format!("回滚检查邮件 {} 失败: {e}", it.message_id)))?;
                        if cur == Some(it.source_folder_id) {
                            // 已在原文件夹（重复回滚幂等）
                            rolled.push(it.message_id);
                        } else {
                            let reason = match cur {
                                Some(fid) => format!("邮件已不在目标文件夹（当前文件夹 id={fid}），未自动移回"),
                                None => "邮件已不存在，未自动移回".to_string(),
                            };
                            rf.push(MoveBatchFailure { message_id: it.message_id, error: reason });
                        }
                    }
                    tx.commit()
                        .map_err(|e| JmailError::Store(format!("提交回滚事务失败: {e}")))?;
                    Ok((rolled, rf))
                })();
                match attempt {
                    Ok((rolled, rf)) => {
                        let _ = g.update_sync_op_state(
                            journal_id,
                            jmail_model::OpState::Failed,
                            0,
                            Some(jmail_model::now_epoch_ms()),
                        );
                        (rolled, rf, None)
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        let rf = items_for_task
                            .iter()
                            .map(|it| MoveBatchFailure { message_id: it.message_id, error: msg.clone() })
                            .collect();
                        let _ = g.update_sync_op_state(
                            journal_id,
                            jmail_model::OpState::Failed,
                            0,
                            Some(jmail_model::now_epoch_ms()),
                        );
                        (Vec::new(), rf, Some(msg))
                    }
                }
            };
            let state = if rollback_failed.is_empty() { "failed_rolled_back" } else { "rollback_partial" };
            let mut message = String::new();
            let errs = outcome
                .failures
                .iter()
                .map(|f| format!("#{}: {}", f.message_id, f.error))
                .collect::<Vec<_>>()
                .join("；");
            if rollback_failed.is_empty() {
                message.push_str(&format!(
                    "移动失败：{errs}。已自动将 {} 封邮件移回原文件夹，请稍后重试。",
                    rolled_back.len()
                ));
            } else {
                let rf_text = rollback_failed
                    .iter()
                    .map(|f| format!("#{}: {}", f.message_id, f.error))
                    .collect::<Vec<_>>()
                    .join("；");
                message.push_str(&format!(
                    "移动失败：{errs}。已自动移回 {} 封；另有 {} 封未能移回（{rf_text}），请手动核对。",
                    rolled_back.len(),
                    rollback_failed.len()
                ));
            }
            if !outcome.cleanup_errors.is_empty() {
                message.push_str(&format!(
                    "（远端副本清理提示：{}）",
                    outcome.cleanup_errors.join("；")
                ));
            }
            if let Some(db_msg) = db_err {
                message.push_str(&format!("（本地回滚事务异常：{db_msg}）"));
            }
            let event = WinMoveAsyncEvent {
                batch_id: batch_for_task.clone(),
                account_id: target_account_id,
                target_folder_id,
                state: state.to_string(),
                failed: outcome.failures,
                rolled_back: rolled_back.clone(),
                rollback_failed: rollback_failed.clone(),
                moved_count: items_for_task.len(),
                cleanup_errors: outcome.cleanup_errors,
                message,
            };
            if let Ok(g) = core.db.lock() {
                let status = serde_json::json!({
                    "batchId": batch_for_task,
                    "state": state,
                    "moved": items_for_task.iter().map(|it| it.message_id).collect::<Vec<_>>(),
                    "failed": event.failed.clone(),
                    "rolledBack": rolled_back.clone(),
                    "rollbackFailed": rollback_failed.clone(),
                    "message": event.message.clone(),
                });
                let _ = g.meta_set(&format!("win_move_batch:{batch_for_task}"), &status.to_string());
                // 失败回滚后撤销 requestId 幂等缓存：允许用户用同一/新 requestId 重试。
                if let Some(k) = &req_key_for_task {
                    let _ = g.conn.execute("DELETE FROM meta WHERE key = ?1", params![k]);
                }
            }
            cb(event);
        });

        Ok(accepted)
    }

    /// 相关改进 状态查询：按 batchId 读取异步移动的最终状态（JSON；成功/失败/受理中）。
    pub fn win_async_move_status(&self, batch_id: &str) -> Result<Option<serde_json::Value>, JmailError> {
        let s = self.db.clone();
        let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
        let raw = g.meta_get(&format!("win_move_batch:{batch_id}"))?;
        Ok(raw.and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok()))
    }

    /// 相关改进：跨账号拖拽复制到目标 IMAP 账号文件夹。
    ///
    /// - 目标账号非 IMAP（POP3/Gmail/JMAP）→ 调用级 `Err(Config)`（含原因；POP3
    ///   明确提示无 APPEND/文件夹能力）；目标账号 OAuth2 → 调用级 `Err(Config)`；
    /// - 空集 → 空结果（校验目标夹后直接返回）；
    /// - 源消息与目标同账号 → 该项入 `failed`（同账号走既有移动逻辑）；
    /// - 逐项：源原文（raw_ref 优先，否则按字段重建 RFC822）经目标账号 IMAP
    ///   `APPEND` 到目标夹远端名；目标夹远端缺失时先 CREATE 再重试一次；
    /// - 成功后目标账号本地插入副本行（同 Message-ID / 正文 / 原 flags；原文写入
    ///   目标账号 blob），源账号本地行与远端原件完全不动；
    /// - 幂等：每项成功后 meta 记录 `win_xcopy_item:<target_folder>:<source_uuid>`；
    ///   重复调用该源消息计入 `skipped`，不重复 APPEND。
    ///
    /// 非 UniFFI：本方法所在 impl 块不在 `#[uniffi::export]` 内。
    pub async fn win_copy_messages_cross_account(
        &self,
        message_ids: Vec<i64>,
        target_folder_id: i64,
    ) -> Result<CrossAccountCopyResult, JmailError> {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<i64> = message_ids.into_iter().filter(|id| seen.insert(*id)).collect();

        let (target_folder, target_account) = {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            let tf = g
                .get_folder(target_folder_id)?
                .ok_or_else(|| JmailError::NotFound(format!("folder {target_folder_id}")))?;
            let ta = g
                .get_account(tf.account_id)?
                .ok_or_else(|| JmailError::NotFound(format!("账户 {}", tf.account_id)))?;
            (tf, ta)
        };
        if target_account.provider != Provider::Imap {
            let label = match target_account.provider {
                Provider::Pop3 => "POP3",
                Provider::Gmail => "Gmail API",
                Provider::Jmap => "JMAP",
                Provider::Imap => "IMAP",
            };
            return Err(JmailError::Config(format!(
                "目标账号「{}」为 {label} 邮箱，不是 IMAP 账号：仅 IMAP 账号支持拖拽复制到文件夹（POP3 无 APPEND/文件夹能力）",
                target_account.email
            )));
        }
        if target_account.auth_type == AuthType::OAuth2 {
            return Err(JmailError::Config(format!(
                "目标账号「{}」使用 OAuth2，当前暂不支持 IMAP 上传复制",
                target_account.email
            )));
        }
        let target_account_id = target_account.id;
        let target_remote = target_folder.remote_name.clone();
        let target_uidvalidity = target_folder.uidvalidity;

        let mut result = CrossAccountCopyResult {
            target_account_id,
            target_folder_id,
            copied: Vec::new(),
            skipped: Vec::new(),
            failed: Vec::new(),
        };
        if ids.is_empty() {
            return Ok(result);
        }

        struct CrossItem {
            message_id: i64,
            message: jmail_model::Message,
            raw: Vec<u8>,
            raw_ref: Option<String>,
            flags: String,
        }
        let mut items: Vec<CrossItem> = Vec::new();
        {
            let s = self.db.clone();
            let g = s.lock().map_err(|e| JmailError::Store(format!("db poisoned: {e}")))?;
            for mid in ids {
                let located: Result<(), JmailError> = (|| {
                    let m = g
                        .get_message(mid)?
                        .ok_or_else(|| JmailError::NotFound(format!("message {mid}")))?;
                    if m.account_id == target_account_id {
                        result.failed.push(CrossAccountCopyFailure {
                            message_id: mid,
                            error: "目标账号与源账号相同（同账号拖拽请使用移动逻辑）".into(),
                        });
                        return Ok(());
                    }
                    let item_key = format!("win_xcopy_item:{target_folder_id}:{}", m.uuid);
                    if let Some(rec) = g.meta_get(&item_key)? {
                        let already_done = serde_json::from_str::<serde_json::Value>(&rec)
                            .ok()
                            .map(|v| {
                                let row_id = v.get("rowId").and_then(|x| x.as_i64()).unwrap_or(0);
                                if row_id <= 0 {
                                    // 已上传但本地落库失败（rowId=0）→ 等待同步，不重复 APPEND
                                    true
                                } else {
                                    g.get_message(row_id)
                                        .ok()
                                        .flatten()
                                        .map(|row| {
                                            row.folder_id == target_folder_id
                                                && row.account_id == target_account_id
                                        })
                                        .unwrap_or(false)
                                }
                            })
                            .unwrap_or(false);
                        if already_done {
                            result.skipped.push(mid);
                            return Ok(());
                        }
                    }
                    let raw = match m.raw_ref.as_deref().map(|r| self.blob.read(r)) {
                        Some(Ok(bytes)) if !bytes.is_empty() => bytes,
                        _ => rebuild_rfc822(&m),
                    };
                    let flags = cross_copy_flags(m.flags);
                    items.push(CrossItem { message_id: mid, message: m, raw, raw_ref: None, flags });
                    Ok(())
                })();
                if let Err(e) = located {
                    result.failed.push(CrossAccountCopyFailure {
                        message_id: mid,
                        error: e.to_string(),
                    });
                }
            }
        }
        if items.is_empty() {
            return Ok(result);
        }

        // 目标账号 blob 落盘（原文副本；APPEND 前写入无害，失败时内容寻址孤立文件可忽略）。
        for it in &mut items {
            it.raw_ref = self.blob.write(target_account_id, &it.raw).ok();
        }

        let (icfg, user, secret, is_oauth) = self.imap_params(target_account_id).await?;
        if is_oauth {
            return Err(JmailError::Config(format!(
                "目标账号「{}」使用 OAuth2，当前暂不支持 IMAP 上传复制",
                target_account.email
            )));
        }
        let jobs: Vec<(i64, Vec<u8>, String)> = items
            .iter()
            .map(|it| (it.message_id, it.raw.clone(), it.flags.clone()))
            .collect();
        let target_remote_for_task = target_remote.clone();
        let rt = self.rt.clone();
        let fut = rt.spawn(async move {
            use jmail_protocol::MailProvider as _;
            let mut out: Vec<(i64, Result<u32, String>)> = Vec::with_capacity(jobs.len());
            let mut c = ImapClient::new(icfg);
            if let Err(e) = c.connect().await {
                for (mid, _, _) in jobs {
                    out.push((mid, Err(format!("连接目标 IMAP 服务器失败: {e}"))));
                }
                return out;
            }
            if let Err(e) = c.login(&user, &secret).await {
                let _ = c.logout().await;
                for (mid, _, _) in jobs {
                    out.push((mid, Err(format!("目标账号 IMAP 登录失败: {e}"))));
                }
                return out;
            }
            for (mid, raw, flags) in jobs {
                let mut attempt = c.append(&target_remote_for_task, &raw, &flags).await;
                if let Err(e) = &attempt {
                    let low = e.to_string().to_ascii_lowercase();
                    if low.contains("nonexist") || low.contains("not exist") {
                        // 目标夹远端缺失（本地先行夹）→ CREATE 后重试 APPEND 一次
                        let created = match c.create_folder(&target_remote_for_task).await {
                            Ok(()) => Ok(()),
                            Err(ce) => {
                                let cl = ce.to_string().to_ascii_lowercase();
                                let not_exists = cl.contains("nonexist")
                                    || cl.contains("not exist")
                                    || cl.contains("doesn't exist")
                                    || cl.contains("does not exist")
                                    || cl.contains("no such");
                                if cl.contains("alreadyexists")
                                    || cl.contains("already exists")
                                    || (cl.contains("exist") && !not_exists)
                                {
                                    Ok(())
                                } else {
                                    Err(format!("{}（创建目标文件夹失败: {ce}）", e))
                                }
                            }
                        };
                        match created {
                            Ok(()) => {
                                attempt = c.append(&target_remote_for_task, &raw, &flags).await;
                            }
                            Err(msg) => {
                                out.push((mid, Err(msg)));
                                continue;
                            }
                        }
                    }
                }
                out.push((mid, attempt.map_err(|e| e.to_string())));
            }
            let _ = c.logout().await;
            out
        });
        let attempts = fut
            .await
            .map_err(|e| JmailError::Store(format!("join: {e}")))?;

        // 本地落库（目标账号副本行 + 幂等记录）。
        let mut local_err: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
        for (mid, res) in attempts {
            let Some(it) = items.iter().find(|it| it.message_id == mid) else { continue };
            match res {
                Err(e) => {
                    result.failed.push(CrossAccountCopyFailure { message_id: mid, error: e });
                }
                Ok(_append_uid) => {
                    let insert_res = {
                        let s = self.db.clone();
                        let g = match s.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        let item_key = format!("win_xcopy_item:{target_folder_id}:{}", it.message.uuid);
                        let next_uid_res: Result<i64, JmailError> = g
                            .conn
                            .query_row(
                                "SELECT COALESCE(MAX(uid), 0) + 1 FROM message WHERE folder_id = ?1",
                                [target_folder_id],
                                |r| r.get(0),
                            )
                            .map_err(|e| JmailError::Store(format!("计算目标夹新 UID 失败: {e}")));
                        match next_uid_res {
                            Err(e) => Err(e.to_string()),
                            Ok(next_uid) => {
                                let src = &it.message;
                                let new_msg = NewMessage {
                                    uuid: jmail_model::new_ulid(),
                                    account_id: target_account_id,
                                    folder_id: target_folder_id,
                                    uid: next_uid,
                                    uidvalidity: target_uidvalidity,
                                    message_id: src.message_id.clone(),
                                    in_reply_to: src.in_reply_to.clone(),
                                    refs_json: src.refs_json.clone(),
                                    subject: src.subject.clone(),
                                    from_text: src.from_text.clone(),
                                    recipients: src.recipients.clone(),
                                    body_text: src.body_text.clone(),
                                    from_json: src.from_json.clone(),
                                    to_json: src.to_json.clone(),
                                    cc_json: src.cc_json.clone(),
                                    bcc_json: src.bcc_json.clone(),
                                    reply_to_json: src.reply_to_json.clone(),
                                    sent_at: src.sent_at,
                                    received_at: src.received_at,
                                    size: src.size,
                                    flags: src.flags,
                                    has_attachments: src.has_attachments,
                                    raw_ref: it.raw_ref.clone(),
                                    fetch_state: src.fetch_state,
                                    risk_flags: src.risk_flags,
                                    auth_results: src.auth_results.clone(),
                                    ..Default::default()
                                };
                                match g.insert_message(&new_msg) {
                                    Ok(ins) => {
                                        let row_id = match ins {
                                            InsertOutcome::Inserted(id) => id,
                                            InsertOutcome::DedupFlagsUpdated(id) => id,
                                        };
                                        let rec = serde_json::json!({
                                            "rowId": row_id,
                                            "uid": next_uid,
                                            "sourceUuid": it.message.uuid,
                                        });
                                        let _ = g.meta_set(&item_key, &rec.to_string());
                                        Ok(())
                                    }
                                    Err(e) => {
                                        // APPEND 已成功但本地落库失败：记 rowId=0，重试不再重复上传（待同步收敛）。
                                        let rec = serde_json::json!({
                                            "rowId": 0,
                                            "uid": 0,
                                            "sourceUuid": it.message.uuid,
                                        });
                                        let _ = g.meta_set(&item_key, &rec.to_string());
                                        Err(format!("已上传到目标服务器，但本地落库失败（待同步后可见）: {e}"))
                                    }
                                }
                            }
                        }
                    };
                    match insert_res {
                        Ok(()) => result.copied.push(mid),
                        Err(e) => {
                            local_err.insert(mid, e.clone());
                            result.failed.push(CrossAccountCopyFailure { message_id: mid, error: e });
                        }
                    }
                }
            }
        }
        let _ = local_err;
        Ok(result)
    }
}

/// 跨账号复制 APPEND flags 映射（只带常规标志位；\Deleted 不传播）。
fn cross_copy_flags(flags: i64) -> String {
    use jmail_model::msg_flags as f;
    let mut out: Vec<&str> = Vec::new();
    if flags & f::SEEN != 0 {
        out.push("\\Seen");
    }
    if flags & f::ANSWERED != 0 {
        out.push("\\Answered");
    }
    if flags & f::FLAGGED != 0 {
        out.push("\\Flagged");
    }
    out.join(" ")
}
