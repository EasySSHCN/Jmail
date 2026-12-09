//! NAPI 导出方法实现（brief 绑定子集 19 方法，camelCase）。
//! 每方法：JS 线程解析参数 → pending Promise + 自管 runtime spawn → tsfn 回投结果。
//! ID 全部 i64（同源 SQLite rowid，D-24）；错误统一 Error(String) reject。

use std::future::Future;
use std::sync::Arc;

use jmail_api::JmailCore;

use crate::dto;
use crate::napi::*;

// ── 核心单例（init 构造；进程内唯一）──

static CORE: std::sync::OnceLock<Arc<JmailCore>> = std::sync::OnceLock::new();

pub(crate) fn core() -> Result<Arc<JmailCore>, String> {
    CORE.get()
        .cloned()
        .ok_or_else(|| "Jmail 核心未初始化：请先调用 init(dataDir)".to_string())
}

// ── init(dataDir: string, masterPassword?: string): Promise<string keystoreKind> ──
//
// 门面 JmailCore::new(db_path, data_dir, master_password)：
//   masterPassword = Some → 便携主密码模式（Argon2id + XChaCha20，任意平台持久化）；
//   None + ohos（非 Windows）→ 门面内存档（EphemeralStore，重启即弃——v0.1 门面口径）。
pub(crate) unsafe extern "C" fn init_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let data_dir = match arg_string(env, *args.argv.first().unwrap_or(&std::ptr::null_mut())) {
        Some(s) if !s.is_empty() => s,
        _ => return promise_fail(env, "init 需要 dataDir 参数"),
    };
    let master_password = arg_optional_string(env, &args, 1);

    let fut = async move {
        let db_path = std::path::Path::new(&data_dir).join("jmail.db");
        let db_path_s = db_path.to_string_lossy().into_owned();
        let core = JmailCore::new(db_path_s, data_dir, master_password).map_err(|e| e.to_string())?;
        let kind = core.keystore_kind().await;
        let _ = CORE.set(Arc::new(core));
        okj(kind)
    };
    promise_from(env, fut)
}

pub(crate) unsafe extern "C" fn keystore_kind_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        let kind = core()?.keystore_kind().await;
        okj(kind)
    })
}

pub(crate) unsafe extern "C" fn api_version_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { okj(jmail_api::api_version()) })
}

pub(crate) unsafe extern "C" fn free_account_limit_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { numj(core()?.free_account_limit().await) })
}

// ── testConnection(cfgJson: string, secret: string): Promise<string>（IMAP/SMTP 分探 20s）──
pub(crate) unsafe extern "C" fn test_connection_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let cfg_json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "testConnection 需要 cfgJson 参数"),
    };
    let secret = arg_optional_string(env, &args, 1).unwrap_or_default();

    let fut = async move {
        let cfg = dto::parse_account_config(&cfg_json)?;
        let rec = core()?.test_connection(cfg, secret).await.map_err(|e| e.to_string())?;
        okj(dto::connection_test_json(&rec))
    };
    promise_from(env, fut)
}

// ── addAccount(cfgJson: string, secret: string): Promise<number accountId> ──
pub(crate) unsafe extern "C" fn add_account_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let cfg_json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "addAccount 需要 cfgJson 参数"),
    };
    let secret = arg_optional_string(env, &args, 1).unwrap_or_default();

    let fut = async move {
        let cfg = dto::parse_account_config(&cfg_json)?;
        let id = core()?.add_account(cfg, secret).await.map_err(|e| e.to_string())?;
        numj(id)
    };
    promise_from(env, fut)
}

// ── listAccounts(): Promise<string JSON 数组> ──
pub(crate) unsafe extern "C" fn list_accounts_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        let accs = core()?.list_accounts().await.map_err(|e| e.to_string())?;
        okj(dto::accounts_json(&accs))
    })
}

// ── listFolders(accountId: number): Promise<string> ──
pub(crate) unsafe extern "C" fn list_folders_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listFolders 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let folders = core()?.list_folders(account_id).await.map_err(|e| e.to_string())?;
        okj(dto::folders_json(&folders))
    })
}

// ── listThreads(accountId, folderId?: number, offset: number, limit: number): Promise<string> ──
pub(crate) unsafe extern "C" fn list_threads_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 4);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listThreads 需要 accountId 参数"),
    };
    let folder_id = arg_optional_i64(env, &args, 1);
    let offset = arg_optional_i64(env, &args, 2).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 3).unwrap_or(50);

    promise_from(env, async move {
        let rows = core()?.list_threads(account_id, folder_id, offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::threads_json(&rows))
    })
}

// ── listThreadsCount(accountId, folderId?): Promise<number> ──
pub(crate) unsafe extern "C" fn list_threads_count_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listThreadsCount 需要 accountId 参数"),
    };
    let folder_id = arg_optional_i64(env, &args, 1);
    promise_from(env, async move {
        let n = core()?.list_threads_count(account_id, folder_id).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

// ── listThreadMessages(threadId, offset, limit): Promise<string> ──
pub(crate) unsafe extern "C" fn list_thread_messages_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 3);
    let thread_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listThreadMessages 需要 threadId 参数"),
    };
    let offset = arg_optional_i64(env, &args, 1).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 2).unwrap_or(50);
    promise_from(env, async move {
        let msgs = core()?.list_thread_messages(thread_id, offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::messages_json(&msgs))
    })
}

// ── getMessage(messageId): Promise<string>（详情：正文 + 附件 + 净化 HTML + PGP 状态）──
pub(crate) unsafe extern "C" fn get_message_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "getMessage 需要 messageId 参数"),
    };
    promise_from(env, async move {
        let m = core()?.get_message(message_id).await.map_err(|e| e.to_string())?;
        okj(dto::message_json(&m))
    })
}

// ── searchThreads(query, offset, limit, accountId?): Promise<string>（FTS5 预分词匹配语法）──
pub(crate) unsafe extern "C" fn search_threads_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 4);
    let query = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "searchThreads 需要 query 参数"),
    };
    let offset = arg_optional_i64(env, &args, 1).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 2).unwrap_or(50);
    let account_id = arg_optional_i64(env, &args, 3);
    promise_from(env, async move {
        let rows = core()?.search_threads(query, account_id, offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::threads_json(&rows))
    })
}

// ── searchThreadsCount(query, accountId?): Promise<number> ──
pub(crate) unsafe extern "C" fn search_threads_count_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let query = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "searchThreadsCount 需要 query 参数"),
    };
    let account_id = arg_optional_i64(env, &args, 1);
    promise_from(env, async move {
        let n = core()?.search_threads_count(query, account_id).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

// ── saveDraft(composeJson): Promise<number>（草稿态不入 outbox 发送路径）──
pub(crate) unsafe extern "C" fn save_draft_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "saveDraft 需要 composeJson 参数"),
    };
    promise_from(env, async move {
        let compose = dto::parse_compose(&json)?;
        let id = core()?.save_draft(compose).await.map_err(|e| e.to_string())?;
        numj(id)
    })
}

// ── sendMail(composeJson, attachmentsJson?): Promise<string SendReceipt> ──
pub(crate) unsafe extern "C" fn send_mail_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "sendMail 需要 composeJson 参数"),
    };
    let attachments_json = arg_optional_string(env, &args, 1);

    let fut = async move {
        let compose = dto::parse_compose(&json)?;
        let core = core()?;
        let receipt = match attachments_json {
            // 附件非空 → multipart/mixed（R-20261204-085）
            Some(a) if !a.trim().is_empty() && a.trim() != "[]" => {
                let atts = dto::parse_attachments(&a)?;
                core.send_mail_with_attachments(compose, atts).await.map_err(|e| e.to_string())?
            }
            _ => core.send_mail(compose).await.map_err(|e| e.to_string())?,
        };
        okj(dto::send_receipt_json(&receipt))
    };
    promise_from(env, fut)
}

// ── processOutbox(accountId, maxItems): Promise<number 处理条数>（07 §5 outbox 状态机）──
pub(crate) unsafe extern "C" fn process_outbox_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "processOutbox 需要 accountId 参数"),
    };
    let max_items = arg_optional_i64(env, &args, 1).unwrap_or(10);
    promise_from(env, async move {
        let n = core()?.process_outbox(account_id, max_items).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

// ── syncAccount(accountId, callback: (progressJson: string) => void): Promise<string SyncReport> ──
// 进度经 threadsafe function 实时投递（门面 mpsc → 回调即时转发，M1-W3 缺口 #7 口径）。
pub(crate) unsafe extern "C" fn sync_account_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "syncAccount 需要 accountId 参数"),
    };
    let cb_value = match arg_function(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "syncAccount 需要 callback 函数参数"),
    };
    let bridge = match make_progress_bridge(env, cb_value) {
        Some(b) => b,
        None => return promise_fail(env, "syncAccount callback 包装失败（threadsafe function）"),
    };

    let fut = async move {
        let core = core()?;
        let report = core.sync_account(account_id, std::boxed::Box::new(bridge)).await.map_err(|e| e.to_string())?;
        // bridge drop（Box 内）→ tsfn release；随后 promise resolve
        okj(dto::sync_report_json(&report))
    };
    promise_from(env, fut)
}

// ── setMessageFlags(messageId, flags): Promise<string "ok">
// 位定义 jmail_model::msg_flags（SEEN/FLAGGED/DELETED…；本地生效 + sync_op 回放）──
pub(crate) unsafe extern "C" fn set_message_flags_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "setMessageFlags 需要 messageId 参数"),
    };
    let flags = match arg_optional_i64(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "setMessageFlags 需要 flags 参数"),
    };
    promise_from(env, async move {
        core()?.set_message_flags(message_id, flags).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

// ── moveMessage(messageId, targetFolderId): Promise<string "ok">（远端 COPY+DELETE + 本地迁移）──
pub(crate) unsafe extern "C" fn move_message_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "moveMessage 需要 messageId 参数"),
    };
    let target_folder_id = match arg_optional_i64(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "moveMessage 需要 targetFolderId 参数"),
    };
    promise_from(env, async move {
        core()?.move_message(message_id, target_folder_id).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

// ── markFolderRead(folderId): Promise<string MarkFolderReadRecord>（W12 R-010 口径）──
pub(crate) unsafe extern "C" fn mark_folder_read_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let folder_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "markFolderRead 需要 folderId 参数"),
    };
    promise_from(env, async move {
        let rec = core()?.mark_folder_read(folder_id).await.map_err(|e| e.to_string())?;
        okj(dto::mark_folder_read_json(&rec))
    })
}

// ── cancelSync(accountId): Promise<boolean>（取消旗标；is_syncing 联动）──
pub(crate) unsafe extern "C" fn cancel_sync_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "cancelSync 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let cancelled = core()?.cancel_sync(account_id);
        boolj(cancelled)
    })
}

// ── isSyncing(accountId): Promise<boolean> ──
pub(crate) unsafe extern "C" fn is_syncing_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "isSyncing 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let syncing = core()?.is_syncing(account_id);
        boolj(syncing)
    })
}

// ── LB 探针线：NAPI 符号作用域取证（probe.c T0~T4，模拟器 API 19 工单证据）──

/// NAPI 导出 jprobeRun(): number —— ROUND2 探针（引擎完全初始化后由
/// EntryAbility onWindowStageCreate 调用；返回 verdict 代码 0~3，全文走 hilog）。
pub(crate) unsafe extern "C" fn jprobe_run_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    i64_to_value(env, crate::napi_jprobe_run() as i64)
}

// ── Promise 组装工具 ──

/// async block 收敛 helper：String 载荷 → Result<JsResult, String>（`?` 友好契约）。
fn okj(s: String) -> Result<JsResult, String> {
    Ok(JsResult::Ok(s))
}
fn numj(n: i64) -> Result<JsResult, String> {
    Ok(JsResult::Num(n))
}
fn boolj(b: bool) -> Result<JsResult, String> {
    Ok(JsResult::Bool(b))
}

fn promise_from<F>(env: napi_env, fut: F) -> napi_value
where
    F: Future<Output = Result<JsResult, String>> + Send + 'static,
{
    match spawn_promise(env, fut) {
        Some(v) if !v.is_null() => v,
        _ => promise_fail(env, "Promise 创建失败"),
    }
}

/// 参数缺失等同步期错误：直接 reject 的 Promise（返回合法 napi_value 保证 ArkTS 可 .catch）。
fn promise_fail(env: napi_env, msg: &str) -> napi_value {
    let msg = msg.to_string();
    promise_from(env, async move { Ok(JsResult::Err(msg)) })
}
