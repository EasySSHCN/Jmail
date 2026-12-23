//! libjmail_core_ohos —— Jmail（捷妹儿）鸿蒙 NAPI 绑定（M3 W1~W2）。
//!
//! 选型：docs/06 §4.4 路径 B 手写 Node-API（ohos-rs 评估结论见交付报告）：
//! 零第三方 NAPI 依赖、M0 ohos 链接配方直用、Promise/ThreadsafeFunction 语义
//! 与 ohos-rs 版完全一致，后续可无缝替换。
//!
//! ArkTS 消费：`import jmail from 'libjmail_core_ohos.so'`（见 commons/core/JmailRepository.ets）。

mod api;
mod dto;
mod napi;

/// 强制拉入 napi_module_register.c 的静态库成员（纯 constructor 无被引用
/// 符号会被链接器丢弃；引用标记符号保证 .init_array 进入产物）。
extern "C" {
    fn jmail_module_ctor_marker();
}
#[used]
static CTOR_REF: unsafe extern "C" fn() = jmail_module_ctor_marker;

/// Node-API 模块注册入口（OpenHarmony so 加载器回调）。
///
/// # Safety
/// 由 OpenHarmony JS 运行时调用（env/exports 为宿主句柄）。
#[no_mangle]
pub unsafe extern "C" fn napi_register_module_v1(env: napi::napi_env, exports: napi::napi_value) -> napi::napi_value {
    use napi::export_fn;

    // 面向内测四页的绑定子集（brief §A.3）+ 冒烟辅助
    export_fn(env, exports, "init", Some(api::init_impl));
    export_fn(env, exports, "keystoreKind", Some(api::keystore_kind_impl));
    export_fn(env, exports, "apiVersion", Some(api::api_version_impl));
    export_fn(env, exports, "freeAccountLimit", Some(api::free_account_limit_impl));
    // ── VIP 许可（方案 §9.4 鸿蒙 P4①）：5 个导出，与 libjmail_core_ohos.d.ts 逐条对应 ──
    // 契约来源 core/crates/jmail-api/src/vip.rs（verify_license_ffi 等 5 项）。
    // 返回：4 个许可类方法给扁平对象 {valid,message,expired,email,expiresAt}（非 Rust DTO 原样），
    //       effectiveAccountLimit 给 number（-1 = 不限）。UI 一律直接用 core 的 message。
    export_fn(env, exports, "verifyLicense", Some(api::verify_license_impl));
    export_fn(env, exports, "activatePro", Some(api::activate_pro_impl));
    export_fn(env, exports, "proStatus", Some(api::pro_status_impl));
    export_fn(env, exports, "deactivatePro", Some(api::deactivate_pro_impl));
    export_fn(env, exports, "effectiveAccountLimit", Some(api::effective_account_limit_impl));
    // S11 §11.5④：撤销清单消费（壳侧拉取后 base64 交 core 验签合并）
    export_fn(env, exports, "applyRevokeManifest", Some(api::apply_revoke_manifest_impl));
    // 移动端 OTA 清单 raw Ed25519 验签（docs/ota-mobile-manifest.md；内置生产公钥）。
    export_fn(env, exports, "verifyOtaSignature", Some(api::verify_ota_signature_impl));
    export_fn(env, exports, "testConnection", Some(api::test_connection_impl));
    export_fn(env, exports, "addAccount", Some(api::add_account_impl));
    export_fn(env, exports, "listAccounts", Some(api::list_accounts_impl));
    export_fn(env, exports, "deleteAccount", Some(api::delete_account_impl));
    export_fn(env, exports, "listFolders", Some(api::list_folders_impl));
    export_fn(env, exports, "listThreads", Some(api::list_threads_impl));
    export_fn(env, exports, "listThreadsCount", Some(api::list_threads_count_impl));
    export_fn(env, exports, "listThreadMessages", Some(api::list_thread_messages_impl));
    export_fn(env, exports, "getMessage", Some(api::get_message_impl));
    export_fn(env, exports, "searchThreads", Some(api::search_threads_impl));
    export_fn(env, exports, "searchThreadsCount", Some(api::search_threads_count_impl));
    // R-20261221-003「会话聚合开关」off 态：逐封平铺（行身份 = message.id）
    export_fn(env, exports, "listThreadsFlat", Some(api::list_threads_flat_impl));
    export_fn(env, exports, "listThreadsFlatCount", Some(api::list_threads_count_flat_impl));
    export_fn(env, exports, "searchThreadsFlat", Some(api::search_threads_flat_impl));
    export_fn(env, exports, "searchThreadsFlatCount", Some(api::search_threads_count_flat_impl));
    export_fn(env, exports, "saveDraft", Some(api::save_draft_impl));
    export_fn(env, exports, "updateDraft", Some(api::update_draft_impl));
    // R-20261211-008：草稿箱列表/删除（鸿蒙侧补齐 UniFFI 同名能力）
    export_fn(env, exports, "listDrafts", Some(api::list_drafts_impl));
    export_fn(env, exports, "deleteDraft", Some(api::delete_draft_impl));
    export_fn(env, exports, "sendMail", Some(api::send_mail_impl));
    export_fn(env, exports, "processOutbox", Some(api::process_outbox_impl));
    export_fn(env, exports, "syncAccount", Some(api::sync_account_impl));
    export_fn(env, exports, "setMessageFlags", Some(api::set_message_flags_impl));
    export_fn(env, exports, "moveMessage", Some(api::move_message_impl));
    export_fn(env, exports, "markFolderRead", Some(api::mark_folder_read_impl));
    export_fn(env, exports, "cancelSync", Some(api::cancel_sync_impl));
    export_fn(env, exports, "isSyncing", Some(api::is_syncing_impl));
    // ── core-cap 新增（12 项门面能力；ArkTS 侧同名 camelCase）────────────────
    // ① IDLE 实时通道
    export_fn(env, exports, "startIdle", Some(api::start_idle_impl));
    export_fn(env, exports, "stopIdle", Some(api::stop_idle_impl));
    export_fn(env, exports, "isIdleRunning", Some(api::is_idle_running_impl));
    // ② 按需取正文
    export_fn(env, exports, "getMessageBody", Some(api::get_message_body_impl));
    // ③ 图片代理（≤10MB/15s；base64 返回）
    export_fn(env, exports, "fetchRemoteImage", Some(api::fetch_remote_image_impl));
    // ④ 备份 / 恢复
    export_fn(env, exports, "backup", Some(api::backup_impl));
    export_fn(env, exports, "restore", Some(api::restore_impl));
    // ⑤ 导出 EML / MBOX
    export_fn(env, exports, "exportEml", Some(api::export_eml_impl));
    export_fn(env, exports, "exportMbox", Some(api::export_mbox_impl));
    // ⑥ 标签
    export_fn(env, exports, "listLabels", Some(api::list_labels_impl));
    export_fn(env, exports, "createLabel", Some(api::create_label_impl));
    export_fn(env, exports, "deleteLabel", Some(api::delete_label_impl));
    export_fn(env, exports, "setMessageLabels", Some(api::set_message_labels_impl));
    export_fn(env, exports, "messageLabels", Some(api::message_labels_impl));
    export_fn(env, exports, "listMessagesByLabel", Some(api::list_messages_by_label_impl));
    // ⑦ 稍后处理 snooze
    export_fn(env, exports, "snoozeThread", Some(api::snooze_thread_impl));
    export_fn(env, exports, "unsnoozeThread", Some(api::unsnooze_thread_impl));
    export_fn(env, exports, "listSnoozed", Some(api::list_snoozed_impl));
    // ⑩ 冲突出口
    export_fn(env, exports, "listConflicts", Some(api::list_conflicts_impl));
    export_fn(env, exports, "resolveConflict", Some(api::resolve_conflict_impl));
    // ⑪ 身份（签名 / Reply-To）
    export_fn(env, exports, "listIdentities", Some(api::list_identities_impl));
    export_fn(env, exports, "upsertIdentity", Some(api::upsert_identity_impl));
    export_fn(env, exports, "deleteIdentity", Some(api::delete_identity_impl));
    // ⑫ 定时发送
    export_fn(env, exports, "scheduleSend", Some(api::schedule_send_impl));
    export_fn(env, exports, "cancelScheduled", Some(api::cancel_scheduled_impl));
    export_fn(env, exports, "listScheduled", Some(api::list_scheduled_impl));
    // 附件字节直出（阅读页附件条）
    export_fn(env, exports, "getAttachment", Some(api::get_attachment_impl));
    // 过滤规则 CRUD（JSON 进 JSON 出）
    export_fn(env, exports, "listRules", Some(api::list_rules_impl));
    export_fn(env, exports, "createRule", Some(api::create_rule_impl));
    export_fn(env, exports, "updateRule", Some(api::update_rule_impl));
    export_fn(env, exports, "deleteRule", Some(api::delete_rule_impl));
    export_fn(env, exports, "setRuleEnabled", Some(api::set_rule_enabled_impl));
    // 匿名设备统计上报（R-20261214-004）：core stats 原语的 NAPI 面（fail-silent）
    export_fn(env, exports, "statsSetEnabled", Some(api::stats_set_enabled_impl));
    export_fn(env, exports, "statsEnabled", Some(api::stats_enabled_impl));
    export_fn(env, exports, "statsAnonId", Some(api::stats_anon_id_impl));
    export_fn(env, exports, "statsReportEvent", Some(api::stats_report_event_impl));
    export_fn(env, exports, "statsFlush", Some(api::stats_flush_impl));
    // 项目探针线：NAPI 符号作用域取证（probe.c T0~T4；ROUND2 显式触发入口）
    export_fn(env, exports, "jprobeRun", Some(api::jprobe_run_impl));

    exports
}

/// 项目探针线：显式 so 导出（dlsym 可见）——触发 ROUND2 探针链（probe.c
/// napi_jprobe_run_impl，与 ROUND1 constructor 同 T0~T4 逻辑）。
/// 返回 verdict 代码：0 NOT_MAPPED / 1 LOADED_NOT_GLOBAL / 2 NS_BLOCKED /
/// 3 GLOBAL_RESTORED(B0 时序)。
#[no_mangle]
pub extern "C" fn napi_jprobe_run() -> i32 {
    unsafe extern "C" {
        fn napi_jprobe_run_impl() -> i32;
    }
    unsafe { napi_jprobe_run_impl() }
}
