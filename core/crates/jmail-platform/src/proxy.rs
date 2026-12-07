//! M1-W34（R-20261204-102）：代理配置与系统代理探测。
//!
//! 三态模型（网络 Tab 三按钮）：
//! - `None`（不使用）→ 直连（现状回归）；
//! - `System`（系统代理）→ 经 `ProxyProvider` 读 Windows WinINET 设置（注册表）；
//! - `Custom`（自定义）→ SOCKS5 / HTTP CONNECT + 可选用户名密码认证。
//!
//! 结构归属（D-02 口径）：用户配置（`ProxyConfig`）与隧道目标（`ProxyTarget`）
//! 落本平台 crate；jmail-protocol 经 `ProxyTarget` 建隧道（rustls 链不变——
//! 代理隧道建立后再 TLS 握手，v0.1j 协议栈自建 / v0.1h rustls 选型零变更）。
//! SOCKS5 客户端**手写**（RFC 1928 CONNECT + RFC 1929 用户名密码认证，约 130 行，
//! 见 jmail-protocol::proxy_tunnel）：不引 tokio-socks——沿用 DPAPI 同款
//! "最小依赖"路径（dpapi.rs 注记），体积门禁（LTO=fat ≤25MB）下零依赖增量。
//!
//! Windows 注册表读取走手写 advapi32 extern（RegOpenKeyExW/RegQueryValueExW/
//! RegCloseKey），与 dpapi.rs 同款零额外依赖；非 Windows 平台 `system_proxy`
//! 恒 None（Android/鸿蒙系统代理由各端壳实现本 trait 注入，D-02）。

use serde::{Deserialize, Serialize};

use crate::ProxyProvider;

/// 代理模式（网络 Tab 三按钮）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    /// 不使用（直连）。
    #[default]
    None,
    /// 系统代理（Windows WinINET 注册表）。
    System,
    /// 自定义（SOCKS5 / HTTP）。
    Custom,
}

impl ProxyMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProxyMode::None => "none",
            ProxyMode::System => "system",
            ProxyMode::Custom => "custom",
        }
    }

    /// 反解（FFI/壳侧字符串入口；非法值 → None 直连，保守降级）。
    pub fn from_str_lossy(s: &str) -> ProxyMode {
        match s {
            "system" => ProxyMode::System,
            "custom" => ProxyMode::Custom,
            _ => ProxyMode::None,
        }
    }
}

/// 自定义代理类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyKind {
    /// SOCKS5（RFC 1928）。
    #[default]
    Socks5,
    /// HTTP CONNECT 隧道。
    Http,
}

impl ProxyKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProxyKind::Socks5 => "socks5",
            ProxyKind::Http => "http",
        }
    }

    pub fn from_str_lossy(s: &str) -> ProxyKind {
        match s {
            "http" => ProxyKind::Http,
            _ => ProxyKind::Socks5,
        }
    }
}

/// 用户代理配置（持久化 data\proxy.json；密码明文落盘与 ui-config 同级——
/// 代理凭据非账户凭据，不入 KeyStore（D-15 口径：cred_ref 只管邮件账户）；
/// 报告注记后续可升级 DPAPI 包装）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    /// `mode == Custom` 时生效；其余模式忽略。
    #[serde(default)]
    pub custom: Option<CustomProxy>,
}

impl ProxyConfig {
    /// 直连配置。
    pub fn none() -> ProxyConfig {
        ProxyConfig { mode: ProxyMode::None, custom: None }
    }

    /// 自定义配置（host 非空校验交给 resolve——空 host 降级 None 并留 Err 路径）。
    pub fn custom(kind: ProxyKind, host: impl Into<String>, port: u16) -> ProxyConfig {
        ProxyConfig {
            mode: ProxyMode::Custom,
            custom: Some(CustomProxy {
                kind,
                host: host.into(),
                port,
                username: None,
                password: None,
            }),
        }
    }

    /// 解析为隧道目标。`provider` 仅 `System` 模式使用（WinINET 探测）。
    ///
    /// 返回 `None` = 直连（None 模式 / System 探测不到代理）。
    /// `Err` = Custom 配置非法（host 空 / 端口 0）——调用方应提示用户。
    pub fn resolve(
        &self,
        provider: &dyn ProxyProvider,
    ) -> Result<Option<ProxyTarget>, String> {
        match self.mode {
            ProxyMode::None => Ok(None),
            ProxyMode::System => {
                // IMAP/SMTP 出站均以 TLS 为主（993/465），WinINET per-protocol
                // 映射优先 https，缺省回落总代理；明文 143/587 同样经 https 槽位
                // 代理（CONNECT/socks 均可承载，无须区分明密）。
                let raw = provider
                    .system_proxy("https")
                    .or_else(|| provider.system_proxy("http"))
                    .or_else(|| provider.system_proxy("socks5"));
                Ok(raw.and_then(|s| parse_proxy_url(&s)))
            }
            ProxyMode::Custom => {
                let c = self
                    .custom
                    .as_ref()
                    .ok_or_else(|| "自定义代理配置缺失（kind/host/port）".to_string())?;
                if c.host.trim().is_empty() {
                    return Err("自定义代理地址为空".into());
                }
                if c.port == 0 {
                    return Err("自定义代理端口非法（0）".into());
                }
                Ok(Some(ProxyTarget {
                    kind: c.kind,
                    host: c.host.trim().to_string(),
                    port: c.port,
                    username: c.username.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                    password: c.password.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                }))
            }
        }
    }
}

/// 自定义代理条目（网络 Tab 展开表单）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CustomProxy {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

/// 隧道目标（jmail-protocol 消费；ImapConfig.proxy / SmtpConfig.proxy）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyTarget {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    /// SOCKS5 RFC 1929 / HTTP CONNECT Basic 认证（None = 匿名）。
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ProxyTarget {
    /// 展示摘要（密码掩码；测试连接明细/日志用，D-19 脱敏口径）。
    pub fn display(&self) -> String {
        let auth = if self.username.is_some() { "+auth" } else { "" };
        format!("{} {}:{}{}", self.kind.as_str(), self.host, self.port, auth)
    }
}

/// 代理 URL 解析（WinINET ProxyServer / 探测值共用）：
/// - `host:port` → HTTP（WinINET 总代理语义）；
/// - `socks=host:port` / `socks5=…` → SOCKS5；
/// - `https=host:port` / `http=host:port` → HTTP（per-protocol）；
/// - `http://host:port` / `socks5://host:port` URL 形态。
pub fn parse_proxy_url(s: &str) -> Option<ProxyTarget> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // URL 形态
    for (prefix, kind) in
        [("socks5://", ProxyKind::Socks5), ("socks://", ProxyKind::Socks5), ("http://", ProxyKind::Http)]
    {
        if let Some(rest) = s.strip_prefix(prefix) {
            let (host, port) = split_host_port(rest, if kind == ProxyKind::Http { 80 } else { 1080 })?;
            return Some(ProxyTarget { kind, host, port, username: None, password: None });
        }
    }
    // WinINET 分号映射：socks 槽位优先（承载全部协议）；无 socks 时
    // https > http > 总代理（IMAP/SMTP 出站以 TLS 为主，https 槽位语义最贴）。
    let mut http_fallback: Option<ProxyTarget> = None;
    let mut https_fallback: Option<ProxyTarget> = None;
    for part in s.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (scheme, addr) = match part.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim()),
            None => {
                // 总代理 "host:port"（可含 ":port" 缺省 → 默认 80）；仅在无槽位映射时记
                if https_fallback.is_none() && http_fallback.is_none() {
                    http_fallback = split_host_port(part, 80).map(|(host, port)| ProxyTarget {
                        kind: ProxyKind::Http,
                        host,
                        port,
                        username: None,
                        password: None,
                    });
                }
                continue;
            }
        };
        let target = match scheme.as_str() {
            "socks" | "socks5" => split_host_port(addr, 1080).map(|(host, port)| ProxyTarget {
                kind: ProxyKind::Socks5,
                host,
                port,
                username: None,
                password: None,
            }),
            "http" => split_host_port(addr, 80).map(|(host, port)| ProxyTarget {
                kind: ProxyKind::Http,
                host,
                port,
                username: None,
                password: None,
            }),
            "https" => split_host_port(addr, 80).map(|(host, port)| ProxyTarget {
                kind: ProxyKind::Http,
                host,
                port,
                username: None,
                password: None,
            }),
            _ => None,
        };
        match scheme.as_str() {
            "socks" | "socks5" => {
                if let Some(t) = target {
                    return Some(t);
                }
            }
            "https" => https_fallback = https_fallback.or(target),
            "http" => http_fallback = http_fallback.or(target),
            _ => {}
        }
    }
    https_fallback.or(http_fallback)
}

/// `host[:port]` 拆解（IPv6 裸地址按 [::1]:port 处理；缺端口 → default_port）。
fn split_host_port(s: &str, default_port: u16) -> Option<(String, u16)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('[') {
        // [::1]:8080
        let (host, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':').map(|p| p.parse::<u16>().ok()).flatten();
        return Some((host.to_string(), port.unwrap_or(default_port)));
    }
    match s.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            Some((h.to_string(), p.parse::<u16>().ok()?))
        }
        _ => Some((s.to_string(), default_port)),
    }
}

/// WinINET 系统代理默认实现（Windows；注册表 HKCU\...\Internet Settings）。
///
/// - `ProxyEnable` = 1 且 `ProxyServer` 非空 → 生效；
/// - PAC（AutoConfigURL）模式：ProxyServer 为空 → None（注记：PAC 解析不在本波）；
/// - `ProxyOverride`（例外表）含 `<loopback>`/精确 host 匹配的语义由调用方目标
///   host 判断——本 trait 只产出代理地址，IMAP/SMTP 远端 host 不在例外判断范围
///   （出站邮件服务器通常不进 WinINET 例外表；报告注记）。
pub struct WindowsProxyProvider;

impl ProxyProvider for WindowsProxyProvider {
    fn system_proxy(&self, scheme: &str) -> Option<String> {
        wininet_proxy(scheme)
    }
}

/// 直连 provider（测试/降级注入）。
pub struct NoProxyProvider;

impl ProxyProvider for NoProxyProvider {
    fn system_proxy(&self, _scheme: &str) -> Option<String> {
        None
    }
}

// ── WinINET 注册表读取（手写 advapi32 extern，零额外依赖；dpapi.rs 同款路径）──

#[cfg(windows)]
mod wininet {
    // HKEY 常量与 REG 类型（避免引入 windows-sys——platform crate 依赖面最小化）
    const HKEY_CURRENT_USER: isize = 0x8000_0001isize;
    const KEY_READ: u32 = 0x2001_9; // KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS | STANDARD_RIGHTS_READ
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;
    const ERROR_SUCCESS: i32 = 0;

    type Hkey = isize;
    type Lstatus = i32;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            subkey: *const u16,
            options: u32,
            sam: u32,
            result: *mut Hkey,
        ) -> Lstatus;
        fn RegQueryValueExW(
            hkey: Hkey,
            name: *const u16,
            reserved: *mut u32,
            ptype: *mut u32,
            data: *mut u8,
            cb: *mut u32,
        ) -> Lstatus;
        fn RegCloseKey(hkey: Hkey) -> Lstatus;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 读 REG_SZ / REG_DWORD 原始值（存在且类型可解 → Some）。
    fn query(hkey: Hkey, name: &str) -> Option<RegValue> {
        let wname = to_wide(name);
        let mut vtype: u32 = 0;
        let mut cb: u32 = 0;
        let st = unsafe { RegQueryValueExW(hkey, wname.as_ptr(), std::ptr::null_mut(), &mut vtype, std::ptr::null_mut(), &mut cb) };
        if st != ERROR_SUCCESS {
            return None;
        }
        match vtype {
            REG_SZ => {
                let mut buf = vec![0u8; cb as usize];
                let st = unsafe { RegQueryValueExW(hkey, wname.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), buf.as_mut_ptr(), &mut cb) };
                if st != ERROR_SUCCESS {
                    return None;
                }
                buf.truncate(cb as usize);
                let wide: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                let s = String::from_utf16_lossy(&wide);
                Some(RegValue::Sz(s.trim_end_matches('\0').to_string()))
            }
            REG_DWORD if cb as usize >= 4 => {
                let mut buf = [0u8; 4];
                let mut cb2 = 4u32;
                let st = unsafe { RegQueryValueExW(hkey, wname.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), buf.as_mut_ptr(), &mut cb2) };
                if st != ERROR_SUCCESS {
                    return None;
                }
                Some(RegValue::Dword(u32::from_le_bytes(buf)))
            }
            _ => None,
        }
    }

    enum RegValue {
        Sz(String),
        Dword(u32),
    }

    /// WinINET Internet Settings 快照（ProxyEnable/ProxyServer/ProxyOverride）。
    pub struct WininetSettings {
        pub proxy_enable: u32,
        pub proxy_server: String,
        /// PAC 地址（AutoConfigURL）；M1-W34 不做 PAC 解析（wininet_proxy 对
        /// ProxyServer 空即 None），字段保留供壳侧诊断显示。
        #[allow(dead_code)]
        pub auto_config_url: String,
    }

    pub fn read_settings() -> Option<WininetSettings> {
        const SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
        let sub = to_wide(SUBKEY);
        let mut hkey: Hkey = 0;
        let st = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) };
        if st != ERROR_SUCCESS {
            return None;
        }
        let enable = query(hkey, "ProxyEnable");
        let server = query(hkey, "ProxyServer");
        let pac = query(hkey, "AutoConfigURL");
        unsafe { RegCloseKey(hkey) };
        Some(WininetSettings {
            proxy_enable: match enable {
                Some(RegValue::Dword(v)) => v,
                _ => 0,
            },
            proxy_server: match server {
                Some(RegValue::Sz(s)) => s,
                _ => String::new(),
            },
            auto_config_url: match pac {
                Some(RegValue::Sz(s)) => s,
                _ => String::new(),
            },
        })
    }
}

#[cfg(windows)]
/// WinINET 读取 + scheme 解析（`system_proxy` 实现体）。
pub fn wininet_proxy(scheme: &str) -> Option<String> {
    let st = wininet::read_settings()?;
    // PAC 模式（无静态 ProxyServer）：本波不做 PAC 解析 → None（报告注记）。
    if st.proxy_server.trim().is_empty() {
        return None;
    }
    if st.proxy_enable != 1 {
        return None;
    }
    // per-protocol 语义由 parse_proxy_url 承载（socks 槽位优先，https>http>总代理）；
    // scheme 参数保留 trait 形状（非 Windows 壳实现可按 scheme 精确映射）。
    let _ = scheme;
    Some(st.proxy_server.trim().to_string())
}

#[cfg(not(windows))]
#[allow(unused_variables)]
pub fn wininet_proxy(scheme: &str) -> Option<String> {
    // 非 Windows：恒 None（Android/鸿蒙由各端壳实现 ProxyProvider 注入，D-02）。
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_config_serde_roundtrip() {
        let cfg = ProxyConfig {
            mode: ProxyMode::Custom,
            custom: Some(CustomProxy {
                kind: ProxyKind::Socks5,
                host: "127.0.0.1".into(),
                port: 1080,
                username: Some("u".into()),
                password: Some("p".into()),
            }),
        };
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"mode\":\"custom\""));
        let back: ProxyConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);
    }

    #[test]
    fn proxy_config_default_is_none() {
        let cfg = ProxyConfig::default();
        assert_eq!(cfg.mode, ProxyMode::None);
        assert!(cfg.resolve(&NoProxyProvider).unwrap().is_none());
        // 向后兼容：缺 custom 字段的旧 JSON
        let cfg2: ProxyConfig = serde_json::from_str(r#"{"mode":"none"}"#).unwrap();
        assert_eq!(cfg2.mode, ProxyMode::None);
    }

    #[test]
    fn resolve_none_and_custom() {
        assert!(ProxyConfig::none().resolve(&NoProxyProvider).unwrap().is_none());

        let cfg = ProxyConfig::custom(ProxyKind::Http, " proxy.local ", 8080);
        let t = cfg.resolve(&NoProxyProvider).unwrap().unwrap();
        assert_eq!(t.kind, ProxyKind::Http);
        assert_eq!(t.host, "proxy.local"); // trim 生效
        assert_eq!(t.port, 8080);
        assert!(t.username.is_none());

        // 非法：空 host
        let bad = ProxyConfig::custom(ProxyKind::Socks5, "  ", 1080);
        assert!(bad.resolve(&NoProxyProvider).is_err());
        // 非法：端口 0
        let bad = ProxyConfig::custom(ProxyKind::Socks5, "h", 0);
        assert!(bad.resolve(&NoProxyProvider).is_err());
        // Custom 无 custom 字段
        let bad = ProxyConfig { mode: ProxyMode::Custom, custom: None };
        assert!(bad.resolve(&NoProxyProvider).is_err());
    }

    /// 认证字段裁剪：空白用户名/密码视同匿名（避免发空认证帧）。
    #[test]
    fn resolve_auth_blank_means_anonymous() {
        let mut cfg = ProxyConfig::custom(ProxyKind::Socks5, "p.local", 1080);
        cfg.custom.as_mut().unwrap().username = Some("  ".into());
        cfg.custom.as_mut().unwrap().password = Some("".into());
        let t = cfg.resolve(&NoProxyProvider).unwrap().unwrap();
        assert!(t.username.is_none());
        assert!(t.password.is_none());
    }

    struct FixedProvider(Option<String>);
    impl ProxyProvider for FixedProvider {
        fn system_proxy(&self, _scheme: &str) -> Option<String> {
            self.0.clone()
        }
    }

    #[test]
    fn resolve_system_via_provider() {
        let cfg = ProxyConfig { mode: ProxyMode::System, custom: None };
        // 探测到代理 → 解析为目标
        let p = FixedProvider(Some("10.0.0.2:7890".into()));
        let t = cfg.resolve(&p).unwrap().unwrap();
        assert_eq!(t.kind, ProxyKind::Http);
        assert_eq!(t.host, "10.0.0.2");
        assert_eq!(t.port, 7890);
        // 探测不到 → 直连
        assert!(cfg.resolve(&NoProxyProvider).unwrap().is_none());
    }

    #[test]
    fn parse_wininet_total_proxy() {
        let t = parse_proxy_url("192.168.1.1:8080").unwrap();
        assert_eq!(t.kind, ProxyKind::Http);
        assert_eq!(t.host, "192.168.1.1");
        assert_eq!(t.port, 8080);
        // 缺端口 → 默认 80
        let t = parse_proxy_url("proxy.corp").unwrap();
        assert_eq!(t.port, 80);
    }

    #[test]
    fn parse_wininet_per_protocol() {
        // socks 槽位优先（承载全部协议）
        let t = parse_proxy_url("ftp=1.1.1.1:21;http=2.2.2.2:80;https=3.3.3.3:443;socks=4.4.4.4:1080")
            .unwrap();
        assert_eq!(t.kind, ProxyKind::Socks5);
        assert_eq!(t.host, "4.4.4.4");
        assert_eq!(t.port, 1080);
        // 无 socks → https 槽位
        let t = parse_proxy_url("http=2.2.2.2:80;https=3.3.3.3:8443").unwrap();
        assert_eq!(t.kind, ProxyKind::Http);
        assert_eq!(t.host, "3.3.3.3");
        assert_eq!(t.port, 8443);
        // 无映射 → 总代理
        let t = parse_proxy_url("9.9.9.9:8888").unwrap();
        assert_eq!(t.host, "9.9.9.9");
    }

    #[test]
    fn parse_url_forms() {
        let t = parse_proxy_url("socks5://127.0.0.1:1080").unwrap();
        assert_eq!(t.kind, ProxyKind::Socks5);
        let t = parse_proxy_url("http://proxy:3128").unwrap();
        assert_eq!(t.kind, ProxyKind::Http);
        assert_eq!(t.port, 3128);
        assert!(parse_proxy_url("").is_none());
        assert!(parse_proxy_url("   ").is_none());
    }

    #[test]
    fn parse_ipv6_bracket() {
        let t = parse_proxy_url("[::1]:7897").unwrap();
        assert_eq!(t.host, "::1");
        assert_eq!(t.port, 7897);
    }

    #[test]
    fn display_masks_password() {
        let t = ProxyTarget {
            kind: ProxyKind::Socks5,
            host: "1.2.3.4".into(),
            port: 1080,
            username: Some("u".into()),
            password: Some("secret".into()),
        };
        let d = t.display();
        assert!(d.contains("+auth"));
        assert!(!d.contains("secret"), "display 不得泄漏密码");
    }

    #[cfg(windows)]
    #[test]
    fn wininet_read_real_registry() {
        // 本机注册表真实读取（无代理环境 → enable 0 → None；有代理 → 可解析）。
        let st = wininet::read_settings();
        let _ = st;
        let raw = wininet_proxy("https");
        // 只断言"可调用且返回合法形态"——值为环境相关，不硬编码。
        if let Some(raw) = raw {
            assert!(parse_proxy_url(&raw).is_some(), "WinINET 值应可解析: {raw}");
        }
    }
}
