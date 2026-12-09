//! Build script: compile the NAPI compat weak-symbol shim into the cdylib.
//! Rationale in napi_compat_shim.c (emulator API 19 lacks
//! napi_release_threadsafe_function; weak fallback is interposed by the strong
//! runtime symbol on full devices).
fn main() {
    // 真机修复（2026-12-10 真机验证驱动）：cdylib 的 napi_* 强 UND 符号若不产生
    // libace_napi.z.so 的 NEEDED，设备命名空间 dlopen 时解析不到 platformsdk 库
    // → 整个 so 加载失败（"Cannot read property init of undefined"）。
    // 链接 sysroot stub（usr/lib/<triple>/libace_napi.z.so）产生 NEEDED；
    // 运行时由设备真库满足；模拟器 tsfn 组仍走 napi_compat_shim.c 的 weak 兜底。
    println!("cargo:rustc-link-lib=dylib=ace_napi.z");
    cc::Build::new()
        .file("napi_compat_shim.c")
        .compile("jmail_napi_compat_shim");
    println!("cargo:rerun-if-changed=napi_compat_shim.c");
    // NAPI symbol-scope forensics probe (x64 emulator line, LB task A):
    // constructor T0-T4 chain + napi_jprobe_run_impl for the ROUND2 re-export.
    // OH_LOG_Print is dlsym-resolved at runtime inside probe.c, so no
    // libhilog_ndk.z link dependency is added (baseline load semantics kept).
    cc::Build::new()
        .file("probe.c")
        .compile("jmail_napi_probe");
    println!("cargo:rerun-if-changed=probe.c");
    // 静态模块注册（nm_modname="jmail_core_ohos"）：ArkTS 运行时按 nm_modname
    // 查表解析 'libjmail_core_ohos.so' import；无此注册则串包（真机实证
    // module keys=["Checksum","Zip","GZip"]，2026-12-10）。
    cc::Build::new()
        .file("napi_module_register.c")
        .compile("jmail_napi_module_register");
    println!("cargo:rerun-if-changed=napi_module_register.c");
}
