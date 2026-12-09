//! Build script: compile the NAPI compat weak-symbol shim into the cdylib.
//! Rationale in napi_compat_shim.c (emulator API 19 lacks
//! napi_release_threadsafe_function; weak fallback is interposed by the strong
//! runtime symbol on full devices).
fn main() {
    cc::Build::new()
        .file("napi_compat_shim.c")
        .compile("jmail_napi_compat_shim");
    println!("cargo:rerun-if-changed=napi_compat_shim.c");
}
