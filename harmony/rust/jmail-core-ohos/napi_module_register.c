// napi_module_register.c -- OpenHarmony NAPI static module registration
// (standard DevEco cpp-template posture, 2026-12-10 real-device fix).
//
// Root cause chain (Mate 60 Pro / HarmonyOS 7.0.0.111 / API 26 evidence):
//   1. cdylib had no NEEDED on libace_napi.z.so -> dlopen failed outright
//      ("Cannot read property init of undefined"); fixed by linking the
//      sysroot stub in build.rs (cargo:rustc-link-lib=dylib=ace_napi.z).
//   2. With NEEDED in place the module object exists but exports nothing
//      usable (module keys = ["Checksum","Zip","GZip"] -- a mismatched
//      resolution). ArkTS runtime resolves 'libX.so' imports through the
//      napi_module registry keyed by nm_modname; the legacy bare
//      napi_register_module_v1 symbol alone is not discoverable by name.
//   3. Fix: static registration via constructor + napi_module_register with
//      nm_modname = "jmail_core_ohos" (lib prefix / .so suffix stripped),
//      nm_register_func pointing at the Rust napi_register_module_v1.
//      napi_module_register is weak-linked: on runtimes without it the
//      constructor no-ops (keeps the emulator line's load semantics intact).

#include <stdint.h>
#include <stddef.h>

typedef void *napi_env_v;
typedef void *napi_value_v;
typedef void *(*napi_addon_register_func)(napi_env_v env, napi_value_v exports);

typedef struct {
    int nm_version;
    unsigned int nm_flags;
    const char *nm_filename;
    napi_addon_register_func nm_register_func;
    const char *nm_modname;
    void *nm_priv;
    void *reserved[4];
} jmail_napi_module;

/* Defined by the Rust cdylib (lib.rs #[no_mangle]). Same .so, resolved at
 * static link time inside the cdylib itself. */
void *napi_register_module_v1(void *env, void *exports);

extern void napi_module_register(jmail_napi_module *mod)
    __attribute__((weak));

static jmail_napi_module g_jmail_module = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = 0,
    .nm_register_func = napi_register_module_v1,
    .nm_modname = "jmail_core_ohos",
    .nm_priv = 0,
    .reserved = {0, 0, 0, 0},
};

/* 导出（非 static）：Rust 侧 #[used] 引用此符号，确保该 .o 成员被链接器
 * 从静态库拉入——纯 constructor 成员无被引用符号时会被丢弃（实测踩坑）。 */
__attribute__((constructor))
void jmail_module_ctor_marker(void)
{
    if (napi_module_register) {
        napi_module_register(&g_jmail_module);
    }
}
