//! Build script: compile the NAPI compat weak-symbol shim into the cdylib.
//! Rationale in napi_compat_shim.c (emulator API 19 lacks
//! napi_release_threadsafe_function; weak fallback is interposed by the strong
//! runtime symbol on full devices).
fn main() {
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
}
