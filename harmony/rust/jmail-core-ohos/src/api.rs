//! NAPI 导出方法实现（brief 绑定子集 19 方法，camelCase）。
//! 每方法：JS 线程解析参数 → pending Promise + 自管 runtime spawn → tsfn 回投结果。
//! ID 全部 i64（同源 SQLite rowid，D-24）；错误统一 Error(String) reject。

use std::future::Future;
use std::sync::Arc;

use jmail_api::JmailCore;
use jmail_api::vip::LicenseVerifyResult;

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

// ── VIP 许可（P4 鸿蒙项，方案 §9.4）────────────────────────────────────────
//
// core 契约（core/crates/jmail-api/src/lib.rs「VIP 激活码 FFI 面」，只读引用）：
//   verify_license_ffi(code)      → LicenseVerifyResult        （同步；只验签不落盘）
//   activate_pro_ffi(code)        → Result<LicenseVerifyResult>（async；验签通过才写 keystore）
//   pro_status_ffi()              → LicenseVerifyResult        （async；读 keystore + 验签）
//   deactivate_pro_ffi()          → Result<()>                 （async；清 vip:license + 旧 pro:license）
//   effective_account_limit_ffi() → i64                        （async；-1 = 不限）
//
// 返回形状：把 `LicenseVerifyResult` **展开成扁平对象**交给 ArkTS
//   { valid, message, expired, email, expiresAt }
// 而不是把 DTO 序列化成 JSON 让 ArkTS 反序列化（payload 是嵌套 Option，见 napi::JsField 注释）。
// email/expiresAt 取自 payload，无 payload（格式错/验签失败）→ null；
// expiresAt 为 **unix 秒**，null 有两义：无 payload，或永久（valid=true && expiresAt===null）。
// message 一律用 core 原文（含人话到期日），UI 不自造文案。

/// LicenseVerifyResult → 扁平对象字段（字段名与 libjmail_core_ohos.d.ts 一字不差）。
fn license_result_obj(r: &LicenseVerifyResult) -> Result<JsResult, String> {
    let (email, expires_at) = match &r.payload {
        Some(p) => (
            JsField::Str(p.email.clone()),
            match p.expires_at {
                Some(sec) => JsField::Num(sec),
                None => JsField::Null, // 永久
            },
        ),
        None => (JsField::Null, JsField::Null),
    };
    objj(vec![
        ("valid", JsField::Bool(r.valid)),
        ("message", JsField::Str(r.message.clone())),
        ("expired", JsField::Bool(r.expired)),
        ("email", email),
        ("expiresAt", expires_at),
    ])
}

/// verifyLicense(code): Promise<{valid,message,expired,email,expiresAt}> —— 先验后存用的纯验签。
pub(crate) unsafe extern "C" fn verify_license_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    // 空码不在这里 reject：交给 core 的 parse 给出统一文案（「激活码为空…」），UI 直接展示
    let code = arg_optional_string(env, &args, 0).unwrap_or_default();
    promise_from(env, async move {
        let c = core()?;
        // 纯 CPU 验签（Ed25519），在 tokio worker 线程直接同步调用，不阻塞 UI 线程
        license_result_obj(&c.verify_license_ffi(code))
    })
}

/// activatePro(code): Promise<{...}> —— 验签通过才落 keystore（keystore 写失败 → reject 原文）。
pub(crate) unsafe extern "C" fn activate_pro_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let code = arg_optional_string(env, &args, 0).unwrap_or_default();
    promise_from(env, async move {
        let r = core()?.activate_pro_ffi(code).await.map_err(|e| e.to_string())?;
        license_result_obj(&r)
    })
}

/// proStatus(): Promise<{...}> —— keystore 里没有码时 core 返回「未激活 VIP」（valid=false）。
pub(crate) unsafe extern "C" fn pro_status_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        let r = core()?.pro_status_ffi().await;
        license_result_obj(&r)
    })
}

/// deactivatePro(): Promise<string> —— 解除激活（"ok"；失败 reject 原文）。
pub(crate) unsafe extern "C" fn deactivate_pro_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        core()?.deactivate_pro_ffi().await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

/// effectiveAccountLimit(): Promise<number> —— 有效账户上限（-1 = 不限；否则 = 免费档上限）。
pub(crate) unsafe extern "C" fn effective_account_limit_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { numj(core()?.effective_account_limit_ffi().await) })
}

/// applyRevokeManifest(bodyB64: string): Promise<{accepted,generation,entries,reasonCode}>
/// —— S11 §11.5④ 撤销清单消费：壳侧拉到的 revoke.json **原文**按标准 base64 编码传入
/// （ArkTS http 只给 string，二进制安全走 base64 桥）；解析/验签/合并全在 core。
/// 任一闸门不过 → accepted=false 整份丢弃保留旧表；网络失败时 ArkTS 侧**不调用**本方法。
pub(crate) unsafe extern "C" fn apply_revoke_manifest_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let body_b64 = arg_optional_string(env, &args, 0).unwrap_or_default();
    promise_from(env, async move {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(body_b64.trim().as_bytes())
            .map_err(|e| format!("revoke.json bodyB64 解码失败: {e}"))?;
        let r = jmail_api::vip::apply_revoke_manifest(&bytes, jmail_api::vip::now_unix(), "");
        objj(vec![
            ("accepted", JsField::Bool(r.accepted)),
            ("generation", JsField::Num(r.generation)),
            ("entries", JsField::Num(r.entries)),
            ("reasonCode", JsField::Str(r.reason_code)),
        ])
    })
}

/// verifyOtaSignature(dataB64: string, sigB64: string, pubkeyB64?: string): Promise<boolean>
/// —— 移动端 OTA 清单 raw Ed25519 验签（docs/ota-mobile-manifest.md）。
/// manifest 原始字节 / 64B raw 签名 / 32B raw 公钥统一走标准 base64（ArkTS http 只给
/// string，二进制安全走 base64 桥，同 applyRevokeManifest）；pubkeyB64 缺省/空串 =
/// core 内置生产公钥。长度不符或验签失败 → resolve(false)（不 reject）；base64 非法 → reject。
pub(crate) unsafe extern "C" fn verify_ota_signature_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 3);
    let data_b64 = arg_optional_string(env, &args, 0).unwrap_or_default();
    let sig_b64 = arg_optional_string(env, &args, 1).unwrap_or_default();
    let pubkey_b64 = arg_optional_string(env, &args, 2).unwrap_or_default();
    promise_from(env, async move {
        use base64::Engine as _;
        let engine = base64::engine::general_purpose::STANDARD;
        let decode = |s: &str, name: &str| -> Result<Vec<u8>, String> {
            engine
                .decode(s.trim().as_bytes())
                .map_err(|e| format!("verifyOtaSignature: {name} base64 解码失败: {e}"))
        };
        let data = decode(&data_b64, "data")?;
        let sig = decode(&sig_b64, "sig")?;
        let pk = if pubkey_b64.trim().is_empty() {
            jmail_api::ota_mobile_public_key()
        } else {
            decode(&pubkey_b64, "pubkey")?
        };
        boolj(jmail_api::verify_ota_signature(data, sig, pk))
    })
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

// ── deleteAccount(accountId: number, purge?: boolean): Promise<string AccountDeleteReport JSON> ──
// R-20261214-002：门面 jmail_api::JmailCore::delete_account 已有真实实现（lib.rs:3049），
// 此处补 NAPI 导出面。purge=true 硬删（级联清 12 表 + blob + 凭据）；默认 false 软删（对齐
// Windows SettingsView.tsx:971 的 purge=false 口径）。回执 JSON 与门面 AccountDeleteReport
// 同形（mode / blobFilesRemoved），供 ArkTS 如实上浮。
pub(crate) unsafe extern "C" fn delete_account_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "deleteAccount 需要 accountId 参数"),
    };
    let purge = arg_optional_bool(env, &args, 1).unwrap_or(false);
    promise_from(env, async move {
        let r = core()?.delete_account(account_id, purge).await.map_err(|e| e.to_string())?;
        okj(format!(
            "{{\"mode\":\"{}\",\"blobFilesRemoved\":{}}}",
            r.mode, r.blob_files_removed
        ))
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

// ── 逐封平铺（R-20261221-003「会话聚合开关」off 态；每封邮件独立一行）──

// listThreadsFlat(accountId, folderId?: number, offset: number, limit: number): Promise<string>
pub(crate) unsafe extern "C" fn list_threads_flat_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 4);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listThreadsFlat 需要 accountId 参数"),
    };
    let folder_id = arg_optional_i64(env, &args, 1);
    let offset = arg_optional_i64(env, &args, 2).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 3).unwrap_or(50);
    promise_from(env, async move {
        let rows = core()?.list_threads_flat(account_id, folder_id, offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::threads_json(&rows))
    })
}

// listThreadsFlatCount(accountId, folderId?): Promise<number>
pub(crate) unsafe extern "C" fn list_threads_count_flat_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listThreadsFlatCount 需要 accountId 参数"),
    };
    let folder_id = arg_optional_i64(env, &args, 1);
    promise_from(env, async move {
        let n = core()?.list_threads_count_flat(account_id, folder_id).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

// searchThreadsFlat(query, offset, limit, accountId?): Promise<string>
pub(crate) unsafe extern "C" fn search_threads_flat_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 4);
    let query = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "searchThreadsFlat 需要 query 参数"),
    };
    let offset = arg_optional_i64(env, &args, 1).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 2).unwrap_or(50);
    let account_id = arg_optional_i64(env, &args, 3);
    promise_from(env, async move {
        let rows = core()?.search_threads_flat(query, account_id, offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::threads_json(&rows))
    })
}

// searchThreadsFlatCount(query, accountId?): Promise<number>
pub(crate) unsafe extern "C" fn search_threads_count_flat_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let query = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "searchThreadsFlatCount 需要 query 参数"),
    };
    let account_id = arg_optional_i64(env, &args, 1);
    promise_from(env, async move {
        let n = core()?.search_threads_count_flat(query, account_id).await.map_err(|e| e.to_string())?;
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

// ── updateDraft(draftId, composeJson): Promise<number>（同 id 覆盖，草稿去重）──
pub(crate) unsafe extern "C" fn update_draft_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let draft_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "updateDraft 需要 draftId 参数"),
    };
    let json = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "updateDraft 需要 composeJson 参数"),
    };
    promise_from(env, async move {
        let compose = dto::parse_compose(&json)?;
        let id = core()?
            .update_draft(draft_id, compose)
            .await
            .map_err(|e| e.to_string())?;
        numj(id)
    })
}

// ── listDrafts(accountId): Promise<string DraftRecord[] JSON>（R-20261211-008）──
// 正文由核心自 blob 读回、to/cc/bcc 由 recipients_json/cc_json/bcc_json 还原，
// ArkTS 侧零 blob/JSON 处理（与 listLabels 同款 json_list 口径）。
pub(crate) unsafe extern "C" fn list_drafts_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listDrafts 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let rows = core()?.list_drafts(account_id).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

// ── deleteDraft(draftId): Promise<()>（幂等：已不存在也成功）──
pub(crate) unsafe extern "C" fn delete_draft_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let draft_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "deleteDraft 需要 draftId 参数"),
    };
    promise_from(env, async move {
        core()?.delete_draft(draft_id).await.map_err(|e| e.to_string())?;
        okj("ok".into())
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

// ═══════════════════════════════════════════════════════════════════════════
// core-cap 新增导出面（12 项门面能力的 ArkTS 侧入口）
// 命名 camelCase；DTO 一律 JSON 字符串（ArkTS JSON.parse），ID 为 number（rowid）。
// ═══════════════════════════════════════════════════════════════════════════

// ── IDLE：startIdle / stopIdle / isIdleRunning ──
pub(crate) unsafe extern "C" fn start_idle_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "startIdle 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let started = core()?.start_idle(account_id).await.map_err(|e| e.to_string())?;
        boolj(started)
    })
}

pub(crate) unsafe extern "C" fn stop_idle_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "stopIdle 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let stopped = core()?.stop_idle(account_id).await.map_err(|e| e.to_string())?;
        boolj(stopped)
    })
}

pub(crate) unsafe extern "C" fn is_idle_running_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "isIdleRunning 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let running = core()?.is_idle_running(account_id).await.map_err(|e| e.to_string())?;
        boolj(running)
    })
}

// ── 按需取正文：getMessageBody(messageId): Promise<string JSON|null> ──
pub(crate) unsafe extern "C" fn get_message_body_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "getMessageBody 需要 messageId 参数"),
    };
    promise_from(env, async move {
        let body = core()?.get_message_body(message_id).await.map_err(|e| e.to_string())?;
        okj(dto::optional_json(&body))
    })
}

// ── 图片代理：fetchRemoteImage(url): Promise<string base64>（≤10MB / 15s）──
pub(crate) unsafe extern "C" fn fetch_remote_image_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let url = match arg_optional_string(env, &args, 0) {
        Some(s) if !s.trim().is_empty() => s,
        _ => return promise_fail(env, "fetchRemoteImage 需要 url 参数"),
    };
    promise_from(env, async move {
        use base64::Engine as _;
        let bytes = core()?.fetch_remote_image(url).await.map_err(|e| e.to_string())?;
        // ArkTS 侧 base64 → ArrayBuffer 落缓存（jmail-img:// 协议口径）
        okj(base64::engine::general_purpose::STANDARD.encode(bytes))
    })
}

// ── 备份 / 恢复 ──
pub(crate) unsafe extern "C" fn backup_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let dir = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "backup 需要 dir 参数"),
    };
    promise_from(env, async move {
        let path = core()?.backup(dir, None).await.map_err(|e| e.to_string())?;
        okj(path)
    })
}

pub(crate) unsafe extern "C" fn restore_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let zip_path = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "restore 需要 zipPath 参数"),
    };
    promise_from(env, async move {
        let report = core()?.restore(zip_path, None).await.map_err(|e| e.to_string())?;
        okj(dto::json_of(&report))
    })
}

// ── 导出 EML / MBOX ──
pub(crate) unsafe extern "C" fn export_eml_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let ids_json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "exportEml 需要 messageIdsJson 参数"),
    };
    let dir = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "exportEml 需要 dir 参数"),
    };
    promise_from(env, async move {
        let ids = dto::parse_i64_list(&ids_json)?;
        let files = core()?.export_eml(ids, dir).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&files))
    })
}

pub(crate) unsafe extern "C" fn export_mbox_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let folder_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "exportMbox 需要 folderId 参数"),
    };
    let path = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "exportMbox 需要 path 参数"),
    };
    promise_from(env, async move {
        let n = core()?.export_mbox(folder_id, path).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

// ── 标签 ──
pub(crate) unsafe extern "C" fn list_labels_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listLabels 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let rows = core()?.list_labels(account_id).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

pub(crate) unsafe extern "C" fn create_label_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 3);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "createLabel 需要 accountId 参数"),
    };
    let name = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "createLabel 需要 name 参数"),
    };
    let color = arg_optional_string(env, &args, 2);
    promise_from(env, async move {
        let rec = core()?.create_label(account_id, name, color).await.map_err(|e| e.to_string())?;
        okj(dto::json_of(&rec))
    })
}

pub(crate) unsafe extern "C" fn delete_label_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let label_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "deleteLabel 需要 labelId 参数"),
    };
    promise_from(env, async move {
        let n = core()?.delete_label(label_id).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

pub(crate) unsafe extern "C" fn set_message_labels_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "setMessageLabels 需要 messageId 参数"),
    };
    let ids_json = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "setMessageLabels 需要 labelIdsJson 参数"),
    };
    promise_from(env, async move {
        let ids = dto::parse_i64_list(&ids_json)?;
        let n = core()?.set_message_labels(message_id, ids).await.map_err(|e| e.to_string())?;
        numj(n)
    })
}

pub(crate) unsafe extern "C" fn message_labels_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "messageLabels 需要 messageId 参数"),
    };
    promise_from(env, async move {
        let ids = core()?.message_labels(message_id).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&ids))
    })
}

pub(crate) unsafe extern "C" fn list_messages_by_label_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 3);
    let label_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listMessagesByLabel 需要 labelId 参数"),
    };
    let offset = arg_optional_i64(env, &args, 1).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 2).unwrap_or(50);
    promise_from(env, async move {
        let rows = core()?
            .list_messages_by_label(label_id, offset, limit)
            .await
            .map_err(|e| e.to_string())?;
        okj(dto::messages_json(&rows))
    })
}

// ── 稍后处理 snooze ──
pub(crate) unsafe extern "C" fn snooze_thread_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let thread_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "snoozeThread 需要 threadId 参数"),
    };
    let until = match arg_optional_i64(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "snoozeThread 需要 until 参数（UTC epoch ms）"),
    };
    promise_from(env, async move {
        core()?.snooze_thread(thread_id, until).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

pub(crate) unsafe extern "C" fn unsnooze_thread_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let thread_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "unsnoozeThread 需要 threadId 参数"),
    };
    promise_from(env, async move {
        core()?.unsnooze_thread(thread_id).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

pub(crate) unsafe extern "C" fn list_snoozed_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        let rows = core()?.list_snoozed().await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

// ── 冲突出口 ──
pub(crate) unsafe extern "C" fn list_conflicts_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let offset = arg_optional_i64(env, &args, 0).unwrap_or(0);
    let limit = arg_optional_i64(env, &args, 1).unwrap_or(50);
    promise_from(env, async move {
        let rows = core()?.list_conflicts(offset, limit).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

pub(crate) unsafe extern "C" fn resolve_conflict_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let op_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "resolveConflict 需要 opId 参数"),
    };
    let keep_local = arg_optional_bool(env, &args, 1).unwrap_or(false);
    promise_from(env, async move {
        let keep = if keep_local { jmail_api::KeepSide::Local } else { jmail_api::KeepSide::Remote };
        let ok = core()?.resolve_conflict(op_id, keep).await.map_err(|e| e.to_string())?;
        boolj(ok)
    })
}

// ── 身份（签名 / Reply-To）──
pub(crate) unsafe extern "C" fn list_identities_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let account_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "listIdentities 需要 accountId 参数"),
    };
    promise_from(env, async move {
        let rows = core()?.list_identities(account_id).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

pub(crate) unsafe extern "C" fn upsert_identity_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "upsertIdentity 需要 identityJson 参数"),
    };
    promise_from(env, async move {
        let input = dto::parse_identity_input(&json)?;
        let rec = core()?.upsert_identity(input).await.map_err(|e| e.to_string())?;
        okj(dto::json_of(&rec))
    })
}

pub(crate) unsafe extern "C" fn delete_identity_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let identity_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "deleteIdentity 需要 identityId 参数"),
    };
    promise_from(env, async move {
        core()?.delete_identity(identity_id).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

// ── 定时发送 ──
pub(crate) unsafe extern "C" fn schedule_send_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "scheduleSend 需要 composeJson 参数"),
    };
    let scheduled_at = match arg_optional_i64(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "scheduleSend 需要 scheduledAt 参数（UTC epoch ms）"),
    };
    promise_from(env, async move {
        let compose = dto::parse_compose(&json)?;
        let receipt = core()?
            .schedule_send(compose, scheduled_at)
            .await
            .map_err(|e| e.to_string())?;
        okj(dto::send_receipt_json(&receipt))
    })
}

pub(crate) unsafe extern "C" fn cancel_scheduled_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let draft_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "cancelScheduled 需要 draftId 参数"),
    };
    promise_from(env, async move {
        let ok = core()?.cancel_scheduled(draft_id).await.map_err(|e| e.to_string())?;
        boolj(ok)
    })
}

pub(crate) unsafe extern "C" fn list_scheduled_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move {
        let rows = core()?.list_scheduled().await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

// ── 附件字节直出（阅读页附件条：{name,mime,size,base64} JSON）──
pub(crate) unsafe extern "C" fn get_attachment_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let message_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "getAttachment 需要 messageId 参数"),
    };
    let attachment_id = match arg_optional_i64(env, &args, 1) {
        Some(v) => v,
        None => return promise_fail(env, "getAttachment 需要 attachmentId 参数"),
    };
    promise_from(env, async move {
        let json = core()?
            .get_attachment_base64(message_id, attachment_id)
            .await
            .map_err(|e| e.to_string())?;
        okj(json)
    })
}

// ── 规则 CRUD（JSON 进 JSON 出；与 Kotlin 侧 listRules/createRule/… 对等）──
pub(crate) unsafe extern "C" fn list_rules_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    // 缺省/0 → 全局规则 + 各账号规则（门面 account_id = None 语义）
    let account_id = arg_optional_i64(env, &args, 0).filter(|v| *v > 0);
    promise_from(env, async move {
        let rows = core()?.list_rules(account_id).await.map_err(|e| e.to_string())?;
        okj(dto::json_list(&rows))
    })
}

pub(crate) unsafe extern "C" fn create_rule_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let json = match arg_optional_string(env, &args, 0) {
        Some(s) => s,
        None => return promise_fail(env, "createRule 需要 ruleJson 参数"),
    };
    promise_from(env, async move {
        let input = dto::parse_rule_input(&json)?;
        let rec = core()?.create_rule(input).await.map_err(|e| e.to_string())?;
        okj(dto::json_of(&rec))
    })
}

pub(crate) unsafe extern "C" fn update_rule_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let rule_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "updateRule 需要 ruleId 参数"),
    };
    let json = match arg_optional_string(env, &args, 1) {
        Some(s) => s,
        None => return promise_fail(env, "updateRule 需要 ruleJson 参数"),
    };
    promise_from(env, async move {
        let input = dto::parse_rule_input(&json)?;
        let rec = core()?.update_rule(rule_id, input).await.map_err(|e| e.to_string())?;
        okj(dto::json_of(&rec))
    })
}

pub(crate) unsafe extern "C" fn delete_rule_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let rule_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "deleteRule 需要 ruleId 参数"),
    };
    promise_from(env, async move {
        core()?.delete_rule(rule_id).await.map_err(|e| e.to_string())?;
        okj("ok".into())
    })
}

/// 规则启停开关（门面 `set_rule_enabled`；enabled 缺省 = true）。
pub(crate) unsafe extern "C" fn set_rule_enabled_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 2);
    let rule_id = match arg_optional_i64(env, &args, 0) {
        Some(v) => v,
        None => return promise_fail(env, "setRuleEnabled 需要 ruleId 参数"),
    };
    let enabled = arg_optional_bool(env, &args, 1).unwrap_or(true);
    promise_from(env, async move {
        core()?
            .set_rule_enabled(rule_id, enabled)
            .await
            .map_err(|e| e.to_string())?;
        boolj(true)
    })
}

// ── 项目探针线：NAPI 符号作用域取证（probe.c T0~T4，模拟器 API 19 工单证据）──
/// NAPI 导出 jprobeRun(): number —— ROUND2 探针（引擎完全初始化后由
/// EntryAbility onWindowStageCreate 调用；返回 verdict 代码 0~3，全文走 hilog）。
pub(crate) unsafe extern "C" fn jprobe_run_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    i64_to_value(env, crate::napi_jprobe_run() as i64)
}

// ── 匿名设备统计上报（R-20261214-004 · 0.8.22 批次）——core stats.rs 原语的 NAPI 面 ──
// fail-silent：实现层零错误外抛，逻辑/退避/排队全在 core stats.rs。

/// statsSetEnabled(enabled: boolean): Promise<void> —— 开关；关 ⇒ core 清空队列零外发。
pub(crate) unsafe extern "C" fn stats_set_enabled_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let enabled = arg_optional_bool(env, &args, 0).unwrap_or(false);
    promise_from(env, async move {
        core()?.stats_set_enabled(enabled);
        okj("ok".into())
    })
}

/// statsEnabled(): Promise<boolean> —— 开关当前状态。
pub(crate) unsafe extern "C" fn stats_enabled_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { boolj(core()?.stats_enabled()) })
}

/// statsAnonId(): Promise<string> —— 本机匿名设备 ID（32 hex，本地随机）。
pub(crate) unsafe extern "C" fn stats_anon_id_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { okj(core()?.stats_anon_id()) })
}

/// statsReportEvent(fieldPairs: string[]): Promise<boolean> —— 交替 k,v 对；白名单在 core 内。
pub(crate) unsafe extern "C" fn stats_report_event_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let args = read_args(env, cbinfo, 1);
    let pairs = arg_optional_string_array(env, &args, 0).unwrap_or_default();
    promise_from(env, async move { boolj(core()?.stats_report_event(pairs)) })
}

/// statsFlush(): Promise<number> —— 刷新离线队列（本轮成功条数；-1 = 开关关闭）。
pub(crate) unsafe extern "C" fn stats_flush_impl(env: napi_env, cbinfo: napi_callback_info) -> napi_value {
    let _ = read_args(env, cbinfo, 0);
    promise_from(env, async move { numj(core()?.stats_flush().await) })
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
/// 扁平对象载荷（VIP 验签结果；字段名即 JS 属性名）。
fn objj(fields: Vec<(&'static str, JsField)>) -> Result<JsResult, String> {
    Ok(JsResult::Obj(fields))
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
