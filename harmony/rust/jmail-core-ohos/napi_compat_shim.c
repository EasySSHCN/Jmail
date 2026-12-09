// napi_compat_shim.c -- x86_64 emulator (OpenHarmony API 19) NAPI compat.
//
// Problem: DevEco emulator 5.1.0.235 (API 19) app symbol namespace does not
// resolve the threadsafe-function export group of libace_napi.z.so for
// natively loaded NAPI modules, while dlopen resolves with RTLD_NOW, so any
// hard UND reference makes the whole libjmail_core_ohos.so load fail
// ("Error relocating ...: napi_call_threadsafe_function: symbol not found").
// Evidence: the platform lib /system/lib64/platformsdk/libace_napi.z.so DOES
// export napi_create/call/release_threadsafe_function (0x853b0/0x85440/
// 0x85510), yet relocation fails -> namespace visibility gap, not absence.
//
// Fix: weak-undefined externs + null-checked wrappers for the tsfn group.
//  - Full runtimes (real devices API >= 26): ld.so fills the weak UND slots
//    with the real strong symbols -> wrappers call through unchanged.
//  - Emulator API 19: slots stay 0 -> wrappers return non-OK. Rust side turns
//    a failed create into an immediate Promise reject, so the app still loads
//    and all non-tsfn NAPI surface works (deterministic capability probe).
//
// arm64-v8a rebuild via build-ohos.ps1 picks this up equally and stays safe
// on devices for the same reason.

#include <stdint.h>
#include <stddef.h>

typedef int napi_status;
typedef void *napi_env;
typedef void *napi_value;
typedef void *napi_async_resource;
typedef void *napi_threadsafe_function;
typedef void *napi_finalize_data;
typedef void *napi_finalize_hint;
typedef void *napi_threadsafe_function_ctx;
typedef int napi_threadsafe_function_release_mode;
typedef int napi_threadsafe_function_call_mode;
typedef void (*napi_finalize)(napi_env, void *, void *);
typedef void (*napi_threadsafe_function_call_js)(napi_env, napi_value, void *, void *);

extern napi_status napi_create_threadsafe_function(
    napi_env env, napi_value func, napi_async_resource async_resource,
    napi_value async_resource_name, size_t max_queue_size,
    size_t initial_thread_count, napi_finalize_data thread_finalize_data,
    napi_finalize thread_finalize_cb, napi_threadsafe_function_ctx context,
    napi_threadsafe_function_call_js call_js_cb,
    napi_threadsafe_function *result)
    __attribute__((weak));

extern napi_status napi_call_threadsafe_function(
    napi_threadsafe_function func, void *data,
    napi_threadsafe_function_call_mode is_blocking)
    __attribute__((weak));

extern napi_status napi_release_threadsafe_function(
    napi_threadsafe_function func,
    napi_threadsafe_function_release_mode mode)
    __attribute__((weak));

napi_status jmail_create_threadsafe_function_compat(
    napi_env env, napi_value func, napi_async_resource async_resource,
    napi_value async_resource_name, size_t max_queue_size,
    size_t initial_thread_count, napi_finalize_data thread_finalize_data,
    napi_finalize thread_finalize_cb, napi_threadsafe_function_ctx context,
    napi_threadsafe_function_call_js call_js_cb,
    napi_threadsafe_function *result)
{
    if (napi_create_threadsafe_function)
        return napi_create_threadsafe_function(
            env, func, async_resource, async_resource_name, max_queue_size,
            initial_thread_count, thread_finalize_data, thread_finalize_cb,
            context, call_js_cb, result);
    return 1; /* non-OK; caller rejects the promise deterministically */
}

napi_status jmail_call_threadsafe_function_compat(
    napi_threadsafe_function func, void *data,
    napi_threadsafe_function_call_mode is_blocking)
{
    if (napi_call_threadsafe_function)
        return napi_call_threadsafe_function(func, data, is_blocking);
    return 1;
}

napi_status jmail_release_threadsafe_function_compat(
    napi_threadsafe_function func,
    napi_threadsafe_function_release_mode mode)
{
    if (napi_release_threadsafe_function)
        return napi_release_threadsafe_function(func, mode);
    return 1; /* non-OK status; all callers ignore the return value */
}
