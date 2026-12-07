//! DPAPI 平台注入（D-02 红线修正，M1-W3）：`CryptProtectData`/`CryptUnprotectData`
//! （用户范围，CRYPTPROTECT_UI_FORBIDDEN）FFI 绑定与默认实现**归位本平台 crate**——
//! jmail-crypto 只经 `DpapiProvider` trait 注入调用，核心 crate 内零平台 API/平台分支。
//!
//! 手写 extern（零额外依赖，"最小依赖"路径，brief 明确允许）：仅 DPAPI 两函数 + LocalFree；
//! CRYPTPROTECT_PROMPTSTRUCT 传 null。DPAPI 绑定用户配置文件，U 盘换机不可解密
//! → 便携模式必须主密码（D-15 / 04 §4.3）。

/// DPAPI 注入 trait（D-02 注入点）：实现方保证 protect 输出绑定当前用户配置文件。
/// 错误统一 String（本 crate 不依赖 jmail-crypto，依赖单向 crypto → platform）。
pub trait DpapiProvider: Send + Sync {
    /// 保护（用户范围）。`description` 供 DPAPI 数据描述（CryptUnprotectData 可回读）。
    fn protect(&self, plaintext: &[u8], description: &str) -> Result<Vec<u8>, String>;
    /// 解保护；换机/换用户/篡改 → Err。
    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>, String>;
}

#[cfg(windows)]
#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[cfg(windows)]
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
#[cfg(windows)]
type WinBool = i32;

#[cfg(windows)]
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        data_in: *const DataBlob,
        data_descr: *const u16,
        optional_entropy: *const DataBlob,
        reserved: *mut core::ffi::c_void,
        prompt_struct: *mut core::ffi::c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> WinBool;

    fn CryptUnprotectData(
        data_in: *const DataBlob,
        ppsz_descr: *mut *mut u16,
        optional_entropy: *const DataBlob,
        reserved: *mut core::ffi::c_void,
        prompt_struct: *mut core::ffi::c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> WinBool;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

/// Windows 默认实现（jmail-crypto `DpapiStore` 的出厂注入档）。
/// 类型本身全平台可见（便于门面引用）；FFI 实现仅 Windows 编译（D-02：平台代码只在本 crate）。
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsDpapiProvider;

impl WindowsDpapiProvider {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl DpapiProvider for WindowsDpapiProvider {
    fn protect(&self, plaintext: &[u8], description: &str) -> Result<Vec<u8>, String> {
        let input = DataBlob {
            cb_data: plaintext.len() as u32,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut descr: Vec<u16> = description.encode_utf16().chain(std::iter::once(0)).collect();
        let mut output = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let ok = unsafe {
            CryptProtectData(
                &input,
                descr.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("CryptProtectData 失败".into());
        }
        let out = unsafe {
            let slice = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize);
            let v = slice.to_vec();
            LocalFree(output.pb_data as *mut core::ffi::c_void);
            v
        };
        Ok(out)
    }

    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>, String> {
        let input = DataBlob {
            cb_data: protected.len() as u32,
            pb_data: protected.as_ptr() as *mut u8,
        };
        let mut output = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let mut descr_ptr: *mut u16 = std::ptr::null_mut();
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                &mut descr_ptr,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("CryptUnprotectData 失败（当前用户无法解密，换机/换用户？）".into());
        }
        let out = unsafe {
            let slice = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize);
            let v = slice.to_vec();
            if !descr_ptr.is_null() {
                LocalFree(descr_ptr as *mut core::ffi::c_void);
            }
            LocalFree(output.pb_data as *mut core::ffi::c_void);
            v
        };
        Ok(out)
    }
}

#[cfg(windows)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_dpapi_roundtrip_and_tamper() {
        let p = WindowsDpapiProvider::new();
        let sealed = p.protect("授权码机密".as_bytes(), "Jmail credential").unwrap();
        assert_ne!(sealed, "授权码机密".as_bytes().to_vec());
        assert_eq!(p.unprotect(&sealed).unwrap(), "授权码机密".as_bytes());
        // 篡改 → 解保护失败
        let mut t = sealed.clone();
        let last = t.len() - 1;
        t[last] ^= 1;
        assert!(p.unprotect(&t).is_err());
    }
}
