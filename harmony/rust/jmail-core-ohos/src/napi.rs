//! 手写 Node-API（libace_napi.z.so）底座 —— docs/06 §4.4 兜底路径 B。
//!
//! 线程规则（06 §4.4）：
//! - 全部导出 async/Promise：JS 线程只做参数解析与 Promise 创建，工作经绑定层
//!   自管 tokio runtime 执行，完成后经 threadsafe function 回 JS 线程 resolve —— UI 线程零阻塞。
//! - 进度回调（syncAccount）经 threadsafe function 投递，事件合并由核心层负责。
//!
//! NAPI 符号不静态链接 libace_napi.z.so：cdylib 保留未解析符号，由 OpenHarmony
//! 运行时加载器在 so 加载时从系统 libace_napi.z.so 解析（Linux .so 默认允许
//! undefined symbols；DevEco sysroot 也提供 -lace_napi.z 兜底，链接期无需显式链接）。

#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::{ptr, slice};

// ── 最小 NAPI 类型面（对照 OpenHarmony native/include/node_api.h / js_native_api.h）──

pub type napi_env = *mut c_void;
pub type napi_value = *mut c_void;
pub type napi_status = i32;
pub type napi_deferred = *mut c_void;
pub type napi_threadsafe_function = *mut c_void;
pub type napi_ref = *mut c_void;
pub type napi_valuetype = i32;
pub type napi_threadsafe_function_release_mode = i32;
pub type napi_threadsafe_function_call_mode = i32;
pub type napi_callback = Option<unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value>;
pub type napi_finalize = Option<unsafe extern "C" fn(napi_env, *mut c_void, *mut c_void)>;
pub type napi_threadsafe_function_call_js =
    Option<unsafe extern "C" fn(napi_env, napi_value, *mut c_void, *mut c_void)>;
pub type napi_callback_info = *mut c_void;

pub const NAPI_OK: napi_status = 0;
pub const NAPI_TSFN_RELEASE: napi_threadsafe_function_release_mode = 0;
pub const NAPI_TSFN_BLOCKING: napi_threadsafe_function_call_mode = 1;
pub const NAPI_UNDEFINED: napi_valuetype = 0;
pub const NAPI_NULL: napi_valuetype = 1;
pub const NAPI_BOOLEAN: napi_valuetype = 2;
pub const NAPI_NUMBER: napi_valuetype = 3;
pub const NAPI_STRING: napi_valuetype = 4;
pub const NAPI_OBJECT: napi_valuetype = 6;
pub const NAPI_FUNCTION: napi_valuetype = 7;

extern "C" {
    fn napi_get_undefined(env: napi_env, result: *mut napi_value) -> napi_status;
    fn napi_get_boolean(env: napi_env, value: bool, result: *mut napi_value) -> napi_status;
    // VIP 许可结果的 email / expiresAt 需要 JS null（= 无 payload），故补 null 构造
    fn napi_get_null(env: napi_env, result: *mut napi_value) -> napi_status;
    fn napi_create_object(env: napi_env, result: *mut napi_value) -> napi_status;
    fn napi_create_number(env: napi_env, value: f64, result: *mut napi_value) -> napi_status;
    fn napi_create_int64(env: napi_env, value: i64, result: *mut napi_value) -> napi_status;
    fn napi_get_value_int64(env: napi_env, value: napi_value, result: *mut i64) -> napi_status;
    fn napi_get_value_double(env: napi_env, value: napi_value, result: *mut f64) -> napi_status;
    fn napi_create_string_utf8(
        env: napi_env,
        str_: *const c_char,
        length: usize,
        result: *mut napi_value,
    ) -> napi_status;
    fn napi_get_value_string_utf8(
        env: napi_env,
        value: napi_value,
        buf: *mut c_char,
        bufsize: usize,
        result: *mut usize,
    ) -> napi_status;
    fn napi_typeof(env: napi_env, value: napi_value, result: *mut napi_valuetype) -> napi_status;
    fn napi_get_cb_info(
        env: napi_env,
        cbinfo: napi_callback_info,
        argc: *mut usize,
        argv: *mut napi_value,
        this_arg: *mut napi_value,
        data: *mut *mut c_void,
    ) -> napi_status;
    fn napi_create_function(
        env: napi_env,
        utf8name: *const c_char,
        length: usize,
        cb: napi_callback,
        data: *mut c_void,
        result: *mut napi_value,
    ) -> napi_status;
    fn napi_set_named_property(
        env: napi_env,
        obj: napi_value,
        utf8name: *const c_char,
        value: napi_value,
    ) -> napi_status;
    fn napi_create_promise(env: napi_env, deferred: *mut napi_deferred, promise: *mut napi_value) -> napi_status;
    fn napi_resolve_deferred(env: napi_env, deferred: napi_deferred, resolution: napi_value) -> napi_status;
    fn napi_reject_deferred(env: napi_env, deferred: napi_deferred, rejection: napi_value) -> napi_status;
    // core-cap：boolean 入参读取（resolveConflict 的 keepLocal）
    fn napi_get_value_bool(env: napi_env, value: napi_value, result: *mut bool) -> napi_status;
    fn napi_get_array_length(env: napi_env, value: napi_value, result: *mut u32) -> napi_status;
    fn napi_get_element(env: napi_env, object: napi_value, index: u32, result: *mut napi_value) -> napi_status;
    fn napi_create_error(
        env: napi_env,
        code: napi_value,
        msg: napi_value,
        result: *mut napi_value,
    ) -> napi_status;
    fn napi_create_reference(
        env: napi_env,
        value: napi_value,
        initial_refcount: u32,
        result: *mut napi_ref,
    ) -> napi_status;
    fn napi_delete_reference(env: napi_env, ref_: napi_ref) -> napi_status;
    // 模拟器 API 19 兼容（napi_compat_shim.c）：libace_napi tsfn 导出组在 app
    // namespace 不可解析（RTLD_NOW 重定位失败 9568347 链路）。弱未定义引用 + 判空
    // 包装：真机 API 26 运行时有强符号 → 真调用；模拟器缺符号 → no-op，create
    // 失败时 spawn_promise 立即 reject，全部非 tsfn 接口照常工作。
    fn jmail_create_threadsafe_function_compat(
        env: napi_env,
        func: napi_value,
        async_resource: napi_value,
        async_resource_name: napi_value,
        max_queue_size: usize,
        initial_thread_count: usize,
        thread_finalize_data: *mut c_void,
        thread_finalize_cb: napi_finalize,
        context: *mut c_void,
        call_js_cb: napi_threadsafe_function_call_js,
        result: *mut napi_threadsafe_function,
    ) -> napi_status;
    fn jmail_call_threadsafe_function_compat(
        func: napi_threadsafe_function,
        data: *mut c_void,
        is_blocking: napi_threadsafe_function_call_mode,
    ) -> napi_status;
    fn jmail_release_threadsafe_function_compat(
        func: napi_threadsafe_function,
        mode: napi_threadsafe_function_release_mode,
    ) -> napi_status;
    fn napi_call_function(
        env: napi_env,
        recv: napi_value,
        func: napi_value,
        argc: usize,
        argv: *const napi_value,
        result: *mut napi_value,
    ) -> napi_status;
}

// ── 绑定层自管 tokio runtime（门面 JmailCore 内部 runtime 是私有字段，此处独立自建）──

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("jmail-core-ohos: tokio runtime init failed")
    })
}

// ── Promise 底座：tokio 线程执行 → threadsafe function 回 JS 线程 resolve ──

/// 扁平对象的字段值（VIP 验签结果展开用）。
///
/// 为什么不把 Rust DTO 原样序列化过去：`LicenseVerifyResult { payload: Option<LicensePayload> }`
/// 是**嵌套可选记录**，ArkTS 侧得按 `payload?.email` 反序列化，字段名/缺省一漂移就变运行期
/// undefined。展开成标量字段后 ArkTS 直接 `r.email` / `r.valid` 消费，`.d.ts` 也能逐字段对齐。
pub enum JsField {
    Str(String),
    Num(i64),
    Bool(bool),
    /// JS null（区分「无 payload」与「有 payload 但该字段为空」）
    Null,
}

pub enum JsResult {
    /// 成功载荷（JSON 字符串 / 纯文本）
    Ok(String),
    /// 标量 number（SQLite rowid / 计数，D-24）
    Num(i64),
    /// 标量 boolean
    Bool(bool),
    /// 扁平对象（字段名 → 标量；见 [`JsField`]）
    Obj(Vec<(&'static str, JsField)>),
    Err(String),
}

struct PromiseCtx {
    deferred: napi_deferred,
    tsfn: napi_threadsafe_function,
}

unsafe extern "C" fn promise_ctx_finalize(_env: napi_env, data: *mut c_void, _hint: *mut c_void) {
    drop(Box::from_raw(data as *mut PromiseCtx));
}

unsafe extern "C" fn promise_resolve_cb(env: napi_env, _cb: napi_value, ctx: *mut c_void, data: *mut c_void) {
    let p = &*(ctx as *const PromiseCtx);
    let res = Box::from_raw(data as *mut JsResult);
    match *res {
        JsResult::Ok(s) => {
            let v = str_to_value(env, &s);
            napi_resolve_deferred(env, p.deferred, v);
        }
        JsResult::Num(n) => {
            let v = i64_to_value(env, n);
            napi_resolve_deferred(env, p.deferred, v);
        }
        JsResult::Bool(b) => {
            let v = bool_to_value(env, b);
            napi_resolve_deferred(env, p.deferred, v);
        }
        JsResult::Obj(ref fields) => {
            let v = obj_to_value(env, fields);
            napi_resolve_deferred(env, p.deferred, v);
        }
        JsResult::Err(s) => {
            let msg = str_to_value(env, &s);
            let mut err: napi_value = ptr::null_mut();
            napi_create_error(env, ptr::null_mut(), msg, &mut err);
            napi_reject_deferred(env, p.deferred, if err.is_null() { msg } else { err });
        }
    }
    // 引用归零 → 触发 promise_ctx_finalize 释放 ctx
    jmail_release_threadsafe_function_compat(p.tsfn, NAPI_TSFN_RELEASE);
}

/// 模块级投递（usize 地址 → 裸指针；tokio block 内零裸指针捕获）。
fn deliver_promise_result(tsfn_addr: usize, payload_addr: usize) {
    unsafe {
        jmail_call_threadsafe_function_compat(
            tsfn_addr as napi_threadsafe_function,
            payload_addr as *mut c_void,
            NAPI_TSFN_BLOCKING,
        );
    }
}

/// Send 包装（NAPI 句柄裸指针跨线程投递安全：tsfn 本身线程安全；payload 由
/// 接收端 Box::from_raw 回收）。
#[derive(Clone, Copy)]
struct SendTsfn(napi_threadsafe_function);
unsafe impl Send for SendTsfn {}
unsafe impl Sync for SendTsfn {}
#[derive(Clone, Copy)]
struct SendPayload(*mut c_void);
unsafe impl Send for SendPayload {}

/// 在 JS 线程创建 pending Promise + tsfn，把 `fut` 丢进自管 runtime；
/// fut 以 `Result<JsResult, String>` 收敛（`?` 友好），此处归一 JsResult。
/// 返回 Promise napi_value。
pub fn spawn_promise<F>(env: napi_env, fut: F) -> Option<napi_value>
where
    F: Future<Output = Result<JsResult, String>> + Send + 'static,
{
    unsafe {
        let mut deferred: napi_deferred = ptr::null_mut();
        let mut promise: napi_value = ptr::null_mut();
        if napi_create_promise(env, &mut deferred, &mut promise) != NAPI_OK {
            return None;
        }
        let mut name: napi_value = ptr::null_mut();
        let cname = c"jmail_promise";
        napi_create_string_utf8(env, cname.as_ptr(), cname.to_bytes().len(), &mut name);
        let ctx = Box::into_raw(Box::new(PromiseCtx { deferred, tsfn: ptr::null_mut() })) as *mut c_void;
        let mut t: napi_threadsafe_function = ptr::null_mut();
        if jmail_create_threadsafe_function_compat(
            env,
            ptr::null_mut(), // func：call_js_cb 模式允许空
            ptr::null_mut(),
            name,
            0, // max_queue_size：无限制
            1, // initial_thread_count
            ctx,
            Some(promise_ctx_finalize),
            ctx,
            Some(promise_resolve_cb),
            &mut t,
        ) != NAPI_OK
        {
            // tsfn 缺失（模拟器 API 19 app namespace）：立即 reject，不吞 Promise。
            // ctx 手动回收（finalize 挂在 tsfn 上，未创建成功不会触发）。
            let msg = c"Jmail core: threadsafe function unavailable on this runtime (emulator NAPI tsfn exports missing)";
            let mut err_val: napi_value = ptr::null_mut();
            napi_create_error(env, ptr::null_mut(), str_to_value(env, &String::from_utf8_lossy(msg.to_bytes())), &mut err_val);
            napi_reject_deferred(env, deferred, if err_val.is_null() { str_to_value(env, &String::from_utf8_lossy(msg.to_bytes())) } else { err_val });
            drop(Box::from_raw(ctx as *mut PromiseCtx));
            return Some(promise);
        }
        // ctx 里回填 tsfn（供 resolve 后 release）
        (*(ctx as *mut PromiseCtx)).tsfn = t;
        let tsfn = SendTsfn(t);
        fn require_send<T: Send>(v: T) -> T {
            v
        }
        let tsfn_addr = t as usize;
        let fut = require_send(fut);

        runtime().spawn(async move {
            let res = match fut.await {
                Ok(r) => r,
                Err(e) => JsResult::Err(e),
            };
            let payload_addr = Box::into_raw(Box::new(res)) as usize;
            deliver_promise_result(tsfn_addr, payload_addr);
        });
        Some(promise)
    }
}

// ── 进度回调桥（syncAccount）：SyncProgressCallback → tsfn → ArkTS callback ──

struct ProgressCtx {
    /// 用户 callback 的强引用（防 GC；finalize 时 delete）
    cb_ref: napi_ref,
}

struct ProgressPayload(CString);

unsafe extern "C" fn progress_ctx_finalize(env: napi_env, data: *mut c_void, _hint: *mut c_void) {
    let ctx = Box::from_raw(data as *mut ProgressCtx);
    napi_delete_reference(env, ctx.cb_ref);
}

unsafe extern "C" fn progress_call_cb(env: napi_env, js_callback: napi_value, _ctx: *mut c_void, data: *mut c_void) {
    let payload = Box::from_raw(data as *mut ProgressPayload);
    let mut arg: napi_value = ptr::null_mut();
    let bytes = payload.0.as_bytes();
    napi_create_string_utf8(env, payload.0.as_ptr(), bytes.len(), &mut arg);
    let mut undef: napi_value = ptr::null_mut();
    napi_get_undefined(env, &mut undef);
    let mut result: napi_value = ptr::null_mut();
    napi_call_function(env, undef, js_callback, 1, &arg, &mut result);
}

/// 进度回调桥：实现门面 `SyncProgressCallback`（Send+Sync），事件序列化为
/// JSON 字符串投递 ArkTS（06 §4.4：高频变更由核心合并后下发，此处只透传）。
pub struct ProgressBridge {
    tsfn: napi_threadsafe_function,
    _ctx: Arc<()>, // 占位共享（ctx 生命周期由 tsfn finalize 管理）
}

unsafe impl Send for ProgressBridge {}
unsafe impl Sync for ProgressBridge {}

impl Drop for ProgressBridge {
    fn drop(&mut self) {
        unsafe {
            jmail_release_threadsafe_function_compat(self.tsfn, NAPI_TSFN_RELEASE);
        }
    }
}

impl jmail_api::SyncProgressCallback for ProgressBridge {
    fn on_event(&self, event: jmail_api::SyncEventRecord) {
        let json = serde_json::json!({
            "accountId": event.account_id,
            "kind": event.kind,
            "folder": event.folder,
            "detail": event.detail,
        })
        .to_string();
        let cstr = match CString::new(json) {
            Ok(c) => c,
            Err(_) => return,
        };
        let payload = Box::into_raw(Box::new(ProgressPayload(cstr))) as *mut c_void;
        unsafe {
            jmail_call_threadsafe_function_compat(self.tsfn, payload, NAPI_TSFN_BLOCKING);
        }
    }
}

/// 在 JS 线程把 ArkTS callback 包成 threadsafe function 桥。
/// 返回 (bridge, 交给宿主的 ctx 指针不可见——ctx 由 tsfn finalize 自管理)。
pub fn make_progress_bridge(env: napi_env, callback: napi_value) -> Option<ProgressBridge> {
    unsafe {
        let mut cb_ref: napi_ref = ptr::null_mut();
        if napi_create_reference(env, callback, 1, &mut cb_ref) != NAPI_OK {
            return None;
        }
        let ctx = Box::into_raw(Box::new(ProgressCtx { cb_ref })) as *mut c_void;
        let mut name: napi_value = ptr::null_mut();
        let cname = c"jmail_sync_progress";
        napi_create_string_utf8(env, cname.as_ptr(), cname.to_bytes().len(), &mut name);
        let mut tsfn: napi_threadsafe_function = ptr::null_mut();
        if jmail_create_threadsafe_function_compat(
            env,
            callback, // 用户 function：call_js_cb 的 js_callback 形参即此值
            ptr::null_mut(),
            name,
            0,
            1,
            ctx,
            Some(progress_ctx_finalize),
            ctx,
            Some(progress_call_cb),
            &mut tsfn,
        ) != NAPI_OK
        {
            drop(Box::from_raw(ctx as *mut ProgressCtx));
            return None;
        }
        Some(ProgressBridge { tsfn, _ctx: Arc::new(()) })
    }
}

// ── 参数/返回值工具 ──

pub struct CbArgs {
    pub argv: Vec<napi_value>,
    pub argc: usize,
}

pub unsafe fn read_args(env: napi_env, cbinfo: napi_callback_info, max: usize) -> CbArgs {
    let mut argc: usize = max;
    let mut argv: Vec<napi_value> = vec![ptr::null_mut(); max];
    napi_get_cb_info(env, cbinfo, &mut argc, argv.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
    argv.set_len(argc.min(max));
    CbArgs { argv, argc }
}

pub unsafe fn arg_string(env: napi_env, v: napi_value) -> Option<String> {
    if v.is_null() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, v, &mut ty);
    if ty != NAPI_STRING {
        return None;
    }
    let mut len: usize = 0;
    napi_get_value_string_utf8(env, v, ptr::null_mut(), 0, &mut len);
    let mut buf = vec![0 as c_char; len + 1];
    let mut written: usize = 0;
    napi_get_value_string_utf8(env, v, buf.as_mut_ptr(), buf.len(), &mut written);
    let bytes = slice::from_raw_parts(buf.as_ptr() as *const u8, written);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// 可选参数：null/undefined/缺位 → None
pub unsafe fn arg_optional_string(env: napi_env, args: &CbArgs, idx: usize) -> Option<String> {
    if idx >= args.argv.len() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, args.argv[idx], &mut ty);
    if ty == NAPI_UNDEFINED || ty == NAPI_NULL {
        return None;
    }
    arg_string(env, args.argv[idx])
}

/// 可选 number（null/undefined/缺位 → None；i64 语义 = SQLite rowid（D-24 口径））
pub unsafe fn arg_optional_i64(env: napi_env, args: &CbArgs, idx: usize) -> Option<i64> {
    if idx >= args.argv.len() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, args.argv[idx], &mut ty);
    if ty == NAPI_UNDEFINED || ty == NAPI_NULL {
        return None;
    }
    arg_i64(env, args.argv[idx])
}

pub unsafe fn arg_i64(env: napi_env, v: napi_value) -> Option<i64> {
    if v.is_null() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, v, &mut ty);
    if ty != NAPI_NUMBER {
        return None;
    }
    let mut out: i64 = 0;
    napi_get_value_int64(env, v, &mut out);
    Some(out)
}

/// 可选 boolean（null/undefined/缺位 → None；`resolveConflict` 的 keepLocal 用）。
pub unsafe fn arg_optional_bool(env: napi_env, args: &CbArgs, idx: usize) -> Option<bool> {
    if idx >= args.argv.len() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, args.argv[idx], &mut ty);
    if ty != NAPI_BOOLEAN {
        return None;
    }
    let mut out: bool = false;
    napi_get_value_bool(env, args.argv[idx], &mut out);
    Some(out)
}

/// 字符串数组参数（statsReportEvent 的交替 k,v 对用）；非数组或缺位 → None。
pub unsafe fn arg_optional_string_array(env: napi_env, args: &CbArgs, idx: usize) -> Option<Vec<String>> {
    if idx >= args.argv.len() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, args.argv[idx], &mut ty);
    if ty != NAPI_OBJECT {
        return None;
    }
    let mut len: u32 = 0;
    if napi_get_array_length(env, args.argv[idx], &mut len) != NAPI_OK {
        return None;
    }
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        let mut elem: napi_value = ptr::null_mut();
        if napi_get_element(env, args.argv[idx], i as u32, &mut elem) != NAPI_OK {
            return None;
        }
        out.push(arg_string(env, elem)?);
    }
    Some(out)
}

pub unsafe fn arg_function(env: napi_env, args: &CbArgs, idx: usize) -> Option<napi_value> {
    if idx >= args.argv.len() {
        return None;
    }
    let mut ty: napi_valuetype = NAPI_UNDEFINED;
    napi_typeof(env, args.argv[idx], &mut ty);
    if ty == NAPI_FUNCTION {
        Some(args.argv[idx])
    } else {
        None
    }
}

pub fn str_to_value(env: napi_env, s: &str) -> napi_value {
    unsafe {
        let mut out: napi_value = ptr::null_mut();
        let c = CString::new(s).unwrap_or_default();
        napi_create_string_utf8(env, c.as_ptr(), s.len(), &mut out);
        out
    }
}

pub fn i64_to_value(env: napi_env, v: i64) -> napi_value {
    unsafe {
        let mut out: napi_value = ptr::null_mut();
        napi_create_int64(env, v, &mut out);
        out
    }
}

pub fn bool_to_value(env: napi_env, v: bool) -> napi_value {
    unsafe {
        let mut out: napi_value = ptr::null_mut();
        napi_get_boolean(env, v, &mut out);
        out
    }
}

/// 常量字段名直接来自 `'static` 字面量，`CString` 必成功（unwrap_or_default 兜底不 panic）。
pub fn obj_to_value(env: napi_env, fields: &[(&'static str, JsField)]) -> napi_value {
    unsafe {
        let mut obj: napi_value = ptr::null_mut();
        if napi_create_object(env, &mut obj) != NAPI_OK {
            // 对象创建失败：退回 undefined（调用方 Promise 已 resolve，不静默 reject）
            let mut undef: napi_value = ptr::null_mut();
            napi_get_undefined(env, &mut undef);
            return undef;
        }
        for (name, value) in fields {
            let v = match value {
                JsField::Str(s) => str_to_value(env, s),
                JsField::Num(n) => i64_to_value(env, *n),
                JsField::Bool(b) => bool_to_value(env, *b),
                JsField::Null => {
                    let mut v: napi_value = ptr::null_mut();
                    napi_get_null(env, &mut v);
                    v
                }
            };
            let cname = CString::new(*name).unwrap_or_default();
            napi_set_named_property(env, obj, cname.as_ptr(), v);
        }
        obj
    }
}

/// 模块导出：把 Rust 函数挂到 exports 对象（camelCase 属性名）。
pub fn export_fn(env: napi_env, exports: napi_value, name: &str, cb: napi_callback) {
    unsafe {
        let cname = CString::new(name).unwrap_or_default();
        let mut func: napi_value = ptr::null_mut();
        if napi_create_function(env, cname.as_ptr(), name.len(), cb, ptr::null_mut(), &mut func) == NAPI_OK {
            napi_set_named_property(env, exports, cname.as_ptr(), func);
        }
    }
}
