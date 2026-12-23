//! # jmail-platform
//!
//! 平台差异注入 trait 集合（D-02：核心不写平台分支，差异全部经 trait 注入）。
//! 各端实现：
//! - Windows：DPAPI（安装模式）/ 主密码 Argon2id（便携模式）（D-15 / 04 §4.3）
//! - Android：Keystore AES-256-GCM（05 §3.2）
//! - 鸿蒙：Asset Store（06，`@ohos.security.asset`）
//!
//! M1-W3：`DpapiProvider`（DPAPI trait + Windows 默认实现）归位本 crate——
//! jmail-crypto 不再持有任何平台 FFI（D-02 红线修正，见 docs/m1-w3-fix-report.md）。
//! 本 crate 即平台边界层，FFI 仅允许在此（及各端壳）出现。

pub mod data_dir;
pub mod dpapi;
pub mod proxy;

pub use data_dir::{migrate_data_dir, DataRoot, DataRootMode, ResolveInput};
pub use dpapi::{DpapiProvider, WindowsDpapiProvider};
pub use proxy::{
    parse_proxy_url, wininet_proxy, CustomProxy, NoProxyProvider, ProxyConfig, ProxyKind,
    ProxyMode, ProxyTarget, WindowsProxyProvider,
};

use jmail_model::now_epoch_ms;

/// 凭据桥（D-15 注入点，05 §3.2 KeyStoreBridge 同形）。
/// 实现方保证：密钥材料不落 DB；DB 中只存 `cred_ref`。
pub trait KeyStore: Send + Sync {
    fn get(&self, cred_ref: &str) -> Option<Vec<u8>>;
    fn put(&self, cred_ref: &str, blob: &[u8]) -> bool;
    fn delete(&self, cred_ref: &str) -> bool;
}

/// 时钟注入（测试可打桩，生产端直接用系统时间）。
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64 {
        now_epoch_ms()
    }
}

/// 系统代理探测（D-16：更新/收发出站走系统代理，由平台实现）。
pub trait ProxyProvider: Send + Sync {
    /// 返回 `scheme://host:port`；None = 直连。
    fn system_proxy(&self, scheme: &str) -> Option<String>;
}

/// 日志写入（D-19：子系统分文件 + 地址脱敏；实现方负责脱敏，核心只产出结构化字段）。
pub trait Logger: Send + Sync {
    fn log(&self, subsystem: &str, level: Level, message: &str);
}

/// 日志级别（落库/落文件为 TEXT）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(&self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClock;
    impl Clock for FakeClock {}

    #[test]
    fn default_clock_uses_utc_epoch_ms() {
        let c = FakeClock;
        assert!(c.now_ms() > 1_767_225_600_000);
    }

    #[test]
    fn level_text() {
        assert_eq!(Level::Warn.as_str(), "warn");
    }
}
