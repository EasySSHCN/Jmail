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
    export_fn(env, exports, "testConnection", Some(api::test_connection_impl));
    export_fn(env, exports, "addAccount", Some(api::add_account_impl));
    export_fn(env, exports, "listAccounts", Some(api::list_accounts_impl));
    export_fn(env, exports, "listFolders", Some(api::list_folders_impl));
    export_fn(env, exports, "listThreads", Some(api::list_threads_impl));
    export_fn(env, exports, "listThreadsCount", Some(api::list_threads_count_impl));
    export_fn(env, exports, "listThreadMessages", Some(api::list_thread_messages_impl));
    export_fn(env, exports, "getMessage", Some(api::get_message_impl));
    export_fn(env, exports, "searchThreads", Some(api::search_threads_impl));
    export_fn(env, exports, "searchThreadsCount", Some(api::search_threads_count_impl));
    export_fn(env, exports, "saveDraft", Some(api::save_draft_impl));
    export_fn(env, exports, "sendMail", Some(api::send_mail_impl));
    export_fn(env, exports, "processOutbox", Some(api::process_outbox_impl));
    export_fn(env, exports, "syncAccount", Some(api::sync_account_impl));
    export_fn(env, exports, "setMessageFlags", Some(api::set_message_flags_impl));
    export_fn(env, exports, "moveMessage", Some(api::move_message_impl));
    export_fn(env, exports, "markFolderRead", Some(api::mark_folder_read_impl));
    export_fn(env, exports, "cancelSync", Some(api::cancel_sync_impl));
    export_fn(env, exports, "isSyncing", Some(api::is_syncing_impl));
    // LB 探针线：NAPI 符号作用域取证（probe.c T0~T4；ROUND2 显式触发入口）
    export_fn(env, exports, "jprobeRun", Some(api::jprobe_run_impl));

    exports
}

/// LB 探针线：显式 so 导出（dlsym 可见）——触发 ROUND2 探针链（probe.c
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
