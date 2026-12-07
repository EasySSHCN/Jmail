//! UniFFI 绑定生成工具（05 §3.1）。
//!
//! 用法（先构建 cdylib，再生成 Kotlin 到 `core/bindings/android/`）：
//! ```text
//! cargo build -p jmail-api
//! cargo run -p jmail-api --bin uniffi-bindgen -- generate ^
//!   --library ../../target/debug/jmail_api.dll --language kotlin --out-dir ../../bindings/android
//! ```
//! 生成物**提交仓库**（code review 可见、CI 不必装 NDK 也能编译 Kotlin 层；08 §1 CI 校验同步）。

fn main() {
    uniffi::uniffi_bindgen_main()
}
