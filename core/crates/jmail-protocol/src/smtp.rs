//! SMTP 发送客户端（07 §5）：EHLO → SIZE 探测 → STARTTLS(587)/隐式TLS(465) → AUTH 协商
//! （LOGIN 优先于 PLAIN，R-20261203-005：QQ smtp.qq.com:465 不支持 AUTH PLAIN）→
//! MAIL FROM/RCPT TO/DATA（点倒置 dot-stuffing）→ 成功记录 message_id。
//! 重试状态机：attempts ≤ 5，退避 1m/5m/15m/1h/6h（`smtp_retry_delay_ms`），由门面
//! outbox 循环驱动；发送失败原因映射用户可读文案由 UI 层做（last_error 存原始响应）。

use crate::{proxy_tunnel::dial_with_proxy, sasl_plain, sasl_xoauth2, ProtocolError};
use crate::imap::Stream;
use jmail_model::Security;
use jmail_platform::ProxyTarget;
use rustls_pki_types::ServerName;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio_rustls::TlsConnector;

/// 上推重试上限（07 §5：退避 ≤5 次后 failed + 通知）。
pub const SMTP_MAX_ATTEMPTS: i64 = 5;

/// 无 SIZE 扩展时的大附件预警线（07 §11「发：限额探测」：EHLO `SIZE` 扩展取上限；
/// **无 SIZE 扩展按 25MB 预警**——主流服务商实际上限 15~50MB 不等，RFC 1870 的
/// SIZE 是可选扩展，大量中小型/自建 SMTP 不宣告）。
pub const SMTP_UNKNOWN_SIZE_WARN_BYTES: usize = 25 * 1024 * 1024;

/// 重试退避（毫秒）：attempt 从 1 计 → 1m/5m/15m/1h/6h。
pub fn smtp_retry_delay_ms(attempt: i64) -> i64 {
    const LADDER: [i64; 5] = [60_000, 5 * 60_000, 15 * 60_000, 60 * 60_000, 6 * 60 * 60_000];
    LADDER[(attempt.saturating_sub(1)).clamp(0, 4) as usize]
}

/// SMTP 连接配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// M1-W34（R-20261204-102）：代理隧道目标（None = 直连）。
    /// 隧道建立后再 TLS 握手（07 §8.3 架构不变）。
    pub proxy: Option<ProxyTarget>,
}

impl SmtpConfig {
    pub fn new(host: impl Into<String>, port: u16, security: Security) -> Self {
        Self { host: host.into(), port, security, proxy: None }
    }

    /// M1-W34：带代理目标构造（test_connection / 门面注入用）。
    pub fn with_proxy(mut self, proxy: Option<ProxyTarget>) -> Self {
        self.proxy = proxy;
        self
    }
}

/// SMTP AUTH 机制（RFC 4954 EHLO 扩展行宣告；未识别机制解析时忽略）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthMech {
    /// RFC 4616 SASL PLAIN（单行 initial response）。
    Plain,
    /// RFC 4954 AUTH LOGIN 状态机（QQ 等服务器仅支持此机制）。
    Login,
    /// RFC 7628 XOAUTH2（OAuth 账户；R-20261211-021 起真发，07 §6）。
    Xoauth2,
    /// RFC 2195 CRAM-MD5（识别但不实现）。
    CramMd5,
}

impl AuthMech {
    /// 大小写不敏感解析；未识别返回 None（调用方忽略该 token）。
    pub fn parse(tok: &str) -> Option<Self> {
        match tok.to_ascii_uppercase().as_str() {
            "PLAIN" => Some(Self::Plain),
            "LOGIN" => Some(Self::Login),
            "XOAUTH2" => Some(Self::Xoauth2),
            "OAUTHBEARER" => None, // 识别策略：仅 XOAUTH2 预留；OAUTHBEARER 忽略
            "CRAM-MD5" => Some(Self::CramMd5),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Plain => "PLAIN",
            Self::Login => "LOGIN",
            Self::Xoauth2 => "XOAUTH2",
            Self::CramMd5 => "CRAM-MD5",
        }
    }
}

/// EHLO 扩展探测结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SmtpCaps {
    pub starttls: bool,
    pub size_max: Option<u64>,
    /// 服务器宣告的 AUTH 机制集合（去重保序；空 = 未宣告 AUTH 扩展）。
    pub auth_mechs: Vec<AuthMech>,
    /// EHLO 扩展清单原文（不含问候行；用于无 AUTH 时的结构化错误信息）。
    pub ehlo_extensions: Vec<String>,
    pub pipelining: bool,
    pub eight_bitmime: bool,
    pub smtputf8: bool,
}

impl SmtpCaps {
    pub fn auth_plain(&self) -> bool {
        self.auth_mechs.contains(&AuthMech::Plain)
    }
    pub fn auth_login(&self) -> bool {
        self.auth_mechs.contains(&AuthMech::Login)
    }
}

/// EHLO 250 响应扩展行解析（纯函数，单测直测）。
/// AUTH 行两种形态都收：`AUTH PLAIN LOGIN`（RFC 4954）与旧式 `AUTH=PLAIN LOGIN`（Courier）。
pub fn parse_ehlo_extensions(lines: &[String]) -> SmtpCaps {
    let mut caps = SmtpCaps::default();
    for l in lines {
        let up = l.trim().to_ascii_uppercase();
        if up == "STARTTLS" {
            caps.starttls = true;
        } else if up.starts_with("SIZE") {
            let n = up["SIZE".len()..]
                .trim()
                .split_whitespace()
                .next()
                .and_then(|x| x.parse::<u64>().ok());
            caps.size_max = n.or(caps.size_max);
        } else if let Some(rest) = up
            .strip_prefix("AUTH ")
            .or_else(|| up.strip_prefix("AUTH="))
        {
            for tok in rest.split_whitespace() {
                if let Some(m) = AuthMech::parse(tok) {
                    if !caps.auth_mechs.contains(&m) {
                        caps.auth_mechs.push(m);
                    }
                }
            }
        } else if up == "PIPELINING" {
            caps.pipelining = true;
        } else if up == "8BITMIME" {
            caps.eight_bitmime = true;
        } else if up == "SMTPUTF8" {
            caps.smtputf8 = true;
        }
    }
    caps.ehlo_extensions = lines.iter().map(|s| s.trim().to_string()).collect();
    caps
}

/// AUTH 机制选择策略（ADR 建议 v0.1o 输入）：交集中 **LOGIN 优先于 PLAIN**（QQ 场景）；
/// 仅宣告 XOAUTH2 → `Xoauth2`（R-20261211-021 起真发，`auth()` 会把 secret 当
/// access token 送 RFC 7628 载荷）；仅 CRAM-MD5 → Unsupported；未宣告任何 AUTH →
/// Auth 结构化错误（带 EHLO 扩展清单原文）。
pub fn negotiate_auth_mech(server_mechs: &[AuthMech], ehlo_extensions: &[String]) -> Result<AuthMech, ProtocolError> {
    if server_mechs.contains(&AuthMech::Login) {
        return Ok(AuthMech::Login);
    }
    if server_mechs.contains(&AuthMech::Plain) {
        return Ok(AuthMech::Plain);
    }
    if server_mechs.contains(&AuthMech::Xoauth2) {
        return Ok(AuthMech::Xoauth2);
    }
    if !server_mechs.is_empty() {
        let list = server_mechs.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(" ");
        return Err(ProtocolError::Unsupported(format!(
            "服务器仅宣告暂不支持的 AUTH 机制（{list}）；CRAM-MD5 未实现"
        )));
    }
    Err(ProtocolError::Auth(format!(
        "服务器未宣告 AUTH 机制（EHLO 扩展清单：{}）",
        if ehlo_extensions.is_empty() {
            "（空）".to_string()
        } else {
            ehlo_extensions.join("; ")
        }
    )))
}

/// 一条 SMTP 回复（状态码 + 全部行文本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub code: u16,
    pub lines: Vec<String>,
}

impl Reply {
    pub fn is_positive(&self) -> bool {
        (200..400).contains(&self.code)
    }
    pub fn text(&self) -> String {
        self.lines.join(" | ")
    }
}

impl std::fmt::Display for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.code, self.lines.join(" / "))
    }
}

/// DATA 点倒置：行首 `.` → `..`（保留 CRLF 结构）。
pub fn dot_stuff(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    let mut at_line_start = true;
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if at_line_start && b == b'.' {
            out.push(b'.');
            out.push(b'.');
            at_line_start = false;
            i += 1;
            continue;
        }
        out.push(b);
        at_line_start = b == b'\n';
        i += 1;
    }
    out
}

impl SmtpClient {
    #[allow(unused_assignments)]
    pub async fn read_reply(&mut self) -> Result<Reply, ProtocolError> {
        let conn = self.stream.as_mut().ok_or_else(|| ProtocolError::Proto("SMTP 未连接".into()))?;
        let mut lines = Vec::new();
        let mut code = 0u16;
        loop {
            let mut line = Vec::new();
            tokio::time::timeout(Duration::from_secs(30), conn.read_until(b'\n', &mut line))
                .await
                .map_err(|_| ProtocolError::Timeout("SMTP 读回复超时".into()))?
                .map_err(ProtocolError::io)?;
            if line.is_empty() {
                return Err(ProtocolError::Io("SMTP 连接关闭".into()));
            }
            let s = String::from_utf8_lossy(&line).trim_end().to_string();
            let b = s.as_bytes();
            if s.len() >= 3 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2].is_ascii_digit() {
                code = s[..3].parse().expect("已验证数字");
                if s.len() >= 4 && b[3] == b'-' {
                    // 多行回复续行
                    lines.push(if s.len() > 4 { s[4..].to_string() } else { String::new() });
                    continue;
                }
                if s.len() > 4 {
                    lines.push(s[4..].to_string());
                }
                break;
            }
            return Err(ProtocolError::Proto(format!("SMTP 回复异常: {s}")));
        }
        Ok(Reply { code, lines })
    }

    async fn write_line(&mut self, line: &str) -> Result<(), ProtocolError> {
        let conn = self.stream.as_mut().ok_or_else(|| ProtocolError::Proto("SMTP 未连接".into()))?;
        conn.get_mut().write_all(format!("{line}\r\n").as_bytes()).await.map_err(ProtocolError::io)?;
        conn.get_mut().flush().await.map_err(ProtocolError::io)
    }

    async fn write_raw(&mut self, bytes: &[u8]) -> Result<(), ProtocolError> {
        let conn = self.stream.as_mut().ok_or_else(|| ProtocolError::Proto("SMTP 未连接".into()))?;
        conn.get_mut().write_all(bytes).await.map_err(ProtocolError::io)?;
        conn.get_mut().flush().await.map_err(ProtocolError::io)
    }

    async fn ehlo(&mut self) -> Result<SmtpCaps, ProtocolError> {
        self.write_line("EHLO jmail.local").await?;
        let reply = self.read_reply().await?;
        if !reply.is_positive() {
            return Err(ProtocolError::Proto(format!("EHLO 被拒: {reply}")));
        }
        let caps = parse_ehlo_extensions(&reply.lines);
        self.caps = caps.clone();
        Ok(caps)
    }

    /// 连接 + EHLO（+ STARTTLS 升级按配置强制）。
    pub async fn connect(&mut self) -> Result<SmtpCaps, ProtocolError> {
        let timeout = Duration::from_secs(15);
        // M1-W34：代理经 dial_with_proxy（None = 直连回归路径）
        let tcp = dial_with_proxy(self.config.proxy.as_ref(), &self.config.host, self.config.port, timeout)
            .await
            .map_err(|e| match e {
                ProtocolError::Timeout(m) => ProtocolError::Timeout(format!("SMTP {m}")),
                other => other,
            })?;
        let stream = if self.config.security == Security::Tls {
            let sni = ServerName::try_from(self.config.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            Stream::Tls(
                TlsConnector::from(jmail_crypto::tls::strict_client_config())
                    .connect(sni, tcp)
                    .await
                    .map_err(|e| ProtocolError::Tls(e.to_string()))?,
            )
        } else {
            Stream::Plain(tcp)
        };
        self.stream = Some(BufReader::new(stream));
        let greeting = self.read_reply().await?;
        if greeting.code != 220 {
            return Err(ProtocolError::Proto(format!("SMTP 异常问候: {greeting}")));
        }
        let caps = self.ehlo().await?;
        if self.config.security == Security::Starttls {
            if !caps.starttls {
                return Err(ProtocolError::Tls("服务器无 STARTTLS 能力（587 强校验口径）".into()));
            }
            self.write_line("STARTTLS").await?;
            let r = self.read_reply().await?;
            if r.code != 220 {
                return Err(ProtocolError::Tls(format!("STARTTLS 被拒: {r}")));
            }
            let br = self.stream.take().ok_or_else(|| ProtocolError::Proto("SMTP 状态异常".into()))?;
            let plain = match br.into_inner() {
                Stream::Plain(tcp) => tcp,
                Stream::Tls(_) => return Err(ProtocolError::Proto("SMTP 已是 TLS".into())),
            };
            let sni = ServerName::try_from(self.config.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            let tls = TlsConnector::from(jmail_crypto::tls::strict_client_config())
                .connect(sni, plain)
                .await
                .map_err(|e| ProtocolError::Tls(e.to_string()))?;
            self.stream = Some(BufReader::new(Stream::Tls(tls)));
            // 升级后二次 EHLO（07 §8.3 同构序列）
            self.ehlo().await?;
        }
        Ok(self.caps.clone())
    }

    /// AUTH PLAIN（RFC 4616 单行 initial response：base64("\0user\0pass")）。
    /// 保持原路径：PLAIN-only 服务器（163 等）与 RFC 4616 回归口径不变。
    pub async fn auth_plain(&mut self, username: &str, password: &str) -> Result<(), ProtocolError> {
        if !self.caps.auth_plain() {
            return Err(ProtocolError::Auth("服务器不支持 AUTH PLAIN".into()));
        }
        self.write_line(&format!("AUTH PLAIN {}", sasl_plain(username, password))).await?;
        let r = self.read_reply().await?;
        if r.code != 235 {
            return Err(ProtocolError::Auth(format!("认证失败: {r}")));
        }
        Ok(())
    }

    /// AUTH LOGIN 状态机（RFC 4954；R-20261203-005 QQ 场景）：
    /// `AUTH LOGIN` → 期待 334（裸提示或 base64 "VXNlcm5hbWU6" 均接受，不依赖提示文本）
    /// → 发 base64(完整邮箱) → 期待 334 → 发 base64(授权码) → 期待 235；
    /// 每步非预期码即失败，错误文本携带服务器原文。
    pub async fn auth_login(&mut self, username: &str, password: &str) -> Result<(), ProtocolError> {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        self.write_line("AUTH LOGIN").await?;
        let r = self.read_reply().await?;
        if r.code != 334 {
            return Err(ProtocolError::Auth(format!("AUTH LOGIN 起始被拒: {r}")));
        }
        self.write_line(&b64(username)).await?;
        let r = self.read_reply().await?;
        if r.code != 334 {
            return Err(ProtocolError::Auth(format!("AUTH LOGIN 用户名步被拒: {r}")));
        }
        self.write_line(&b64(password)).await?;
        let r = self.read_reply().await?;
        if r.code != 235 {
            return Err(ProtocolError::Auth(format!("认证失败: {r}")));
        }
        Ok(())
    }

    /// AUTH XOAUTH2（RFC 7628 §3.2；07 §6 OAuth 账户真发，R-20261211-021）：
    /// 单行 initial response `AUTH XOAUTH2 <base64("user=<email>\x01auth=Bearer <tok>\x01\x01")>`。
    ///
    /// 成功码 235。失败两态都覆盖：
    /// - 直接 `535` → `Auth`（服务器原文上浮）；
    /// - `334 <base64 错误 JSON>`（RFC 7628 §3.2.3 规定的失败形态）→ 必须先回**空行**
    ///   终止 SASL 交换，再读最终失败码；错误详情随文案上浮（07 §5 `last_error`
    ///   存原始响应），并做 token 脱敏（07 §6 token 不落日志）。
    pub async fn auth_xoauth2(
        &mut self,
        username: &str,
        access_token: &str,
    ) -> Result<(), ProtocolError> {
        if !self.caps.auth_mechs.contains(&AuthMech::Xoauth2) {
            return Err(ProtocolError::Auth(
                "服务器未宣告 AUTH XOAUTH2（OAuth 账户无法认证；password 账户请用 AUTH LOGIN/PLAIN）"
                    .into(),
            ));
        }
        let b64 = sasl_xoauth2(username, access_token);
        self.write_line(&format!("AUTH XOAUTH2 {b64}")).await?;
        let r = self.read_reply().await?;
        if r.code == 235 {
            return Ok(());
        }
        if r.code == 334 {
            let detail = r
                .lines
                .first()
                .map(|l| {
                    use base64::Engine as _;
                    let dec = base64::engine::general_purpose::STANDARD
                        .decode(l.trim())
                        .unwrap_or_default();
                    String::from_utf8_lossy(&dec).into_owned()
                })
                .unwrap_or_default();
            // RFC 7628：失败后客户端必须送空行结束 SASL 交换，服务器再回最终失败码
            self.write_line("").await?;
            let fin = self.read_reply().await?;
            return Err(ProtocolError::Auth(crate::oauth2::redact(
                &format!(
                    "认证失败: {fin}（XOAUTH2 详情: {}）",
                    if detail.is_empty() { "（空）".to_string() } else { detail }
                ),
                &[access_token],
            )));
        }
        Err(ProtocolError::Auth(crate::oauth2::redact(
            &format!("认证失败: {r}"),
            &[access_token],
        )))
    }

    /// AUTH 机制协商入口（门面 send/test_connection 统一走这里）：
    /// 交集中 LOGIN 优先于 PLAIN；XOAUTH2 已在 R-20261211-021 真发（OAuth 账户的
    /// secret 位即 access token）；CRAM-MD5 → Unsupported；
    /// 服务器未宣告任何 AUTH 扩展 → Auth 结构化错误（含 EHLO 扩展清单）。
    pub async fn auth(&mut self, username: &str, password: &str) -> Result<(), ProtocolError> {
        let mech = negotiate_auth_mech(&self.caps.auth_mechs, &self.caps.ehlo_extensions)?;
        match mech {
            AuthMech::Login => self.auth_login(username, password).await,
            AuthMech::Plain => self.auth_plain(username, password).await,
            AuthMech::Xoauth2 => self.auth_xoauth2(username, password).await,
            AuthMech::CramMd5 => Err(ProtocolError::Unsupported(format!(
                "AUTH {} 分支预留，当前不支持",
                mech.as_str()
            ))),
        }
    }

    /// 发送一封信（MAIL FROM / RCPT TO* / DATA + 点倒置流式上传）。
    /// 返回服务器 250 行文本（一般含队列 id；message_id 由 MIME Message-ID 头承载）。
    pub async fn send(
        &mut self,
        from: &str,
        recipients: &[String],
        data: &[u8],
    ) -> Result<String, ProtocolError> {
        if recipients.is_empty() {
            return Err(ProtocolError::Proto("无收件人".into()));
        }
        // SIZE 探测：本地直接报超限（07 §11：不做云中转，提示网盘链接）
        if let Some(max) = self.caps.size_max {
            if data.len() as u64 > max {
                return Err(ProtocolError::Limit(format!(
                    "邮件 {}B 超过服务器附件限额 {max}B",
                    data.len()
                )));
            }
        } else if data.len() > SMTP_UNKNOWN_SIZE_WARN_BYTES {
            // R-20261211-021 子项（07 §11「无 SIZE 扩展按 25MB 预警」）：服务器未
            // 宣告 SIZE（RFC 1870 可选）→ 本地无从取上限，按 25MB 预警线拦下，
            // 与「宣告 SIZE 且超限」同族 `Limit` 错误（outbox 状态机/前端提示同
            // 一条通道）；文案指引改走链接/网盘（Jmail 不做云中转）。
            // 位置与上分支一致：**线上不发送任何字节**（早于 MAIL FROM）。
            return Err(ProtocolError::Limit(format!(
                "邮件 {}B 超过 25MB 预警线，且该服务器未宣告 SIZE 上限：大附件极可能被拒收。\
                 请改用网盘/文件链接方式发送（Jmail 不做云中转）",
                data.len()
            )));
        }
        self.write_line(&format!("MAIL FROM:<{from}>")).await?;
        let r = self.read_reply().await?;
        if r.code != 250 {
            return Err(ProtocolError::Proto(format!("MAIL FROM 被拒: {r}")));
        }
        for rcpt in recipients {
            self.write_line(&format!("RCPT TO:<{rcpt}>")).await?;
            let r = self.read_reply().await?;
            if !(250..260).contains(&r.code) && r.code != 251 {
                return Err(ProtocolError::Proto(format!("RCPT TO <{rcpt}> 被拒: {r}")));
            }
        }
        self.write_line("DATA").await?;
        let r = self.read_reply().await?;
        if r.code != 354 {
            return Err(ProtocolError::Proto(format!("DATA 未就绪: {r}")));
        }
        let mut payload = dot_stuff(data);
        if !payload.ends_with(b"\r\n") {
            payload.extend_from_slice(b"\r\n");
        }
        payload.extend_from_slice(b".\r\n");
        self.write_raw(&payload).await?;
        let r = self.read_reply().await?;
        if r.code != 250 {
            return Err(ProtocolError::Proto(format!("DATA 上传被拒: {r}")));
        }
        Ok(r.text())
    }

    pub async fn quit(&mut self) -> Result<(), ProtocolError> {
        if self.stream.is_some() {
            let _ = self.write_line("QUIT").await;
            let _ = self.read_reply().await;
            self.stream = None;
        }
        Ok(())
    }
}

/// SMTP 客户端。
pub struct SmtpClient {
    stream: Option<BufReader<Stream>>,
    pub config: SmtpConfig,
    pub caps: SmtpCaps,
}

impl SmtpClient {
    pub fn new(config: SmtpConfig) -> Self {
        Self { stream: None, config, caps: SmtpCaps::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_stuffing() {
        assert_eq!(dot_stuff(b"hello"), b"hello");
        assert_eq!(dot_stuff(b".hidden"), b"..hidden");
        assert_eq!(dot_stuff(b"a\r\n.b\r\n.c"), b"a\r\n..b\r\n..c");
        assert_eq!(dot_stuff(b"line\n.dot"), b"line\n..dot");
        assert_eq!(dot_stuff(b"..."), b"....");
    }

    #[test]
    fn retry_ladder_matches_spec() {
        assert_eq!(smtp_retry_delay_ms(1), 60_000);
        assert_eq!(smtp_retry_delay_ms(2), 5 * 60_000);
        assert_eq!(smtp_retry_delay_ms(3), 15 * 60_000);
        assert_eq!(smtp_retry_delay_ms(4), 60 * 60_000);
        assert_eq!(smtp_retry_delay_ms(5), 6 * 60 * 60_000);
        assert_eq!(smtp_retry_delay_ms(6), 6 * 60 * 60_000, "≥5 触顶（状态机已 failed）");
        assert_eq!(smtp_retry_delay_ms(0), 60_000);
        assert_eq!(SMTP_MAX_ATTEMPTS, 5);
    }

    #[test]
    fn reply_positive_window_and_display() {
        assert!(Reply { code: 250, lines: vec!["queued".into()] }.is_positive());
        assert!(Reply { code: 235, lines: vec![] }.is_positive());
        assert!(Reply { code: 354, lines: vec![] }.is_positive());
        assert!(!Reply { code: 535, lines: vec![] }.is_positive());
        assert!(!Reply { code: 421, lines: vec![] }.is_positive());
        let r = Reply { code: 250, lines: vec!["a".into(), "b".into()] };
        assert_eq!(r.to_string(), "250 a / b");
    }

    #[test]
    fn ehlo_parse_auth_plain_only() {
        let caps = parse_ehlo_extensions(&[
            "mock greets you".into(),
            "SIZE 10485760".into(),
            "8BITMIME".into(),
            "AUTH PLAIN".into(),
            "SMTPUTF8".into(),
        ]);
        assert_eq!(caps.auth_mechs, vec![AuthMech::Plain]);
        assert!(caps.auth_plain() && !caps.auth_login());
        assert_eq!(caps.size_max, Some(10_485_760));
        assert!(caps.eight_bitmime && caps.smtputf8 && !caps.starttls);
        assert_eq!(caps.ehlo_extensions.len(), 5);
    }

    #[test]
    fn ehlo_parse_auth_multi_mech_and_legacy_form() {
        // RFC 4954 多机制行 + 大小写混合（read_reply 已剥 250-/250 空格前缀，这里收裸扩展行）
        let caps = parse_ehlo_extensions(&["AUTH LOGIN PLAIN XOAUTH2".into()]);
        assert_eq!(caps.auth_mechs, vec![AuthMech::Login, AuthMech::Plain, AuthMech::Xoauth2]);
        // 旧式 Courier AUTH= 形态
        let caps2 = parse_ehlo_extensions(&["AUTH=PLAIN".into()]);
        assert_eq!(caps2.auth_mechs, vec![AuthMech::Plain]);
        // 双行同机制去重保序
        let caps3 =
            parse_ehlo_extensions(&["AUTH PLAIN".into(), "AUTH=LOGIN PLAIN".into()]);
        assert_eq!(caps3.auth_mechs, vec![AuthMech::Plain, AuthMech::Login]);
    }

    #[test]
    fn ehlo_parse_unknown_mechs_ignored() {
        // CRAM-MD5 识别；GSSAPI/FOO 未识别忽略；SMTPUTF8 不误吞为 AUTH
        let caps = parse_ehlo_extensions(&["AUTH CRAM-MD5 GSSAPI FOO".into(), "SMTPUTF8".into()]);
        assert_eq!(caps.auth_mechs, vec![AuthMech::CramMd5]);
        assert!(caps.smtputf8);
    }

    #[test]
    fn ehlo_parse_no_auth_extension() {
        let caps = parse_ehlo_extensions(&["PIPELINING".into(), "SIZE 1000".into()]);
        assert!(caps.auth_mechs.is_empty());
        assert!(!caps.auth_plain() && !caps.auth_login());
    }

    #[test]
    fn negotiate_login_preferred_over_plain() {
        let exts = vec!["PIPELINING".to_string(), "AUTH PLAIN LOGIN".to_string()];
        let m = negotiate_auth_mech(&parse_ehlo_extensions(&exts).auth_mechs, &exts).unwrap();
        assert_eq!(m, AuthMech::Login, "交集内 LOGIN 优先（QQ 场景）");
        let exts2 = vec!["AUTH PLAIN".to_string()];
        let m2 = negotiate_auth_mech(&parse_ehlo_extensions(&exts2).auth_mechs, &exts2).unwrap();
        assert_eq!(m2, AuthMech::Plain);
    }

    #[test]
    fn negotiate_no_auth_structured_error_with_ehlo_list() {
        let exts = vec!["PIPELINING".to_string(), "SIZE 10485760".to_string()];
        let err = negotiate_auth_mech(&[], &exts).unwrap_err();
        let msg = err.to_string();
        assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
        assert!(msg.contains("服务器未宣告 AUTH 机制"), "{msg}");
        assert!(msg.contains("PIPELINING") && msg.contains("SIZE 10485760"), "须带 EHLO 扩展清单: {msg}");
    }

    #[test]
    fn negotiate_xoauth2_now_supported_crammd5_still_unsupported() {
        // R-20261211-021：XOAUTH2 已真发 → 仅宣告 XOAUTH2 时协商到 Xoauth2（不再 Unsupported）
        let m = negotiate_auth_mech(&[AuthMech::Xoauth2], &["AUTH XOAUTH2".into()]).unwrap();
        assert_eq!(m, AuthMech::Xoauth2);
        // 仍有 LOGIN/PLAIN 时优先口令机制（OAuth 账户由门面直接走 auth_xoauth2）
        let m = negotiate_auth_mech(&[AuthMech::Xoauth2, AuthMech::Plain], &[]).unwrap();
        assert_eq!(m, AuthMech::Plain);
        let err2 = negotiate_auth_mech(&[AuthMech::CramMd5], &["AUTH CRAM-MD5".into()]).unwrap_err();
        assert!(matches!(err2, ProtocolError::Unsupported(_)), "实际: {err2:?}");
    }

    #[test]
    fn auth_login_wire_shape_rfc4954() {
        // 与 mock 联动的线上形状回归：AUTH LOGIN 裸命令 + 两步 base64（完整邮箱/授权码）
        use base64::Engine as _;
        let dec = |s: &str| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(s).unwrap()).unwrap();
        assert_eq!(dec("VXNlcm5hbWU6"), "Username:", "QQ 风格 334 挑战");
        assert_eq!(dec("UGFzc3dvcmQ6"), "Password:");
        let enc_user = base64::engine::general_purpose::STANDARD.encode("me@qq.test");
        assert_eq!(dec(&enc_user), "me@qq.test", "发送完整邮箱 base64");
        // RFC 4616 PLAIN 构造不变（既有 sasl_plain 回归交叉确认）
        let plain = sasl_plain("me@qq.test", "authcode");
        let dec2 = base64::engine::general_purpose::STANDARD.decode(plain).unwrap();
        assert_eq!(dec2, b"\x00me@qq.test\x00authcode");
    }

    // ── T3（R-20261211-021 子项）：无 SIZE 扩展 → 25MB 本地预警 ──────────────

    /// `send` 的 SIZE 检查发生在**任何线上写之前**（早于 MAIL FROM）——因此
    /// 不建连接即可直测本地拦截分支：`caps.size_max = None`（服务器未宣告
    /// SIZE）+ >25MB → 同族 `Limit` 错误且文案含网盘指引；≤25MB 越过后才会
    /// 触碰 socket（无连接 → 非 Limit 的 Proto/io 错误）。宣告 SIZE 时既有
    /// 「超过服务器附件限额」语义零变化（回归锁）。
    #[tokio::test]
    async fn size_probe_unknown_extension_warns_at_25mb() {
        let cfg = SmtpConfig::new("SMTP_HOST", 465, Security::Tls);
        let mut client = SmtpClient::new(cfg);
        let rcpt = vec!["to@local.test".to_string()];

        // ① 无 SIZE 扩展 + 超 25MB → Limit（文案指引链接/网盘，中文原文）
        client.caps.size_max = None;
        let big = vec![b'x'; SMTP_UNKNOWN_SIZE_WARN_BYTES + 1];
        let err = client.send("me@local.test", &rcpt, &big).await.unwrap_err();
        assert!(matches!(err, ProtocolError::Limit(_)), "实际: {err:?}");
        let msg = err.to_string();
        assert!(msg.contains("25MB"), "须标注预警线: {msg}");
        assert!(msg.contains("网盘") || msg.contains("链接"), "须指引链接/网盘: {msg}");
        assert_eq!(SMTP_UNKNOWN_SIZE_WARN_BYTES, 25 * 1024 * 1024);

        // ② 无 SIZE 扩展 + 未超线 → 不本地拦截（进入线上流程：无连接即失败，
        //    但**不是** Limit——证明预警线不误伤正常邮件）
        let small = vec![b'x'; 1024 * 1024];
        let err2 = client.send("me@local.test", &rcpt, &small).await.unwrap_err();
        assert!(!matches!(err2, ProtocolError::Limit(_)), "正常邮件不得被预警线拦下: {err2:?}");

        // ③ 宣告 SIZE 且超限 → 原语义（服务器限额），与 25MB 预警互不影响
        client.caps.size_max = Some(4096);
        let err3 = client.send("me@local.test", &rcpt, &vec![b'x'; 8192]).await.unwrap_err();
        let msg3 = err3.to_string();
        assert!(matches!(err3, ProtocolError::Limit(_)), "实际: {err3:?}");
        assert!(msg3.contains("服务器附件限额") && msg3.contains("4096"), "{msg3}");

        // ④ 宣告 SIZE 且未超限 → 原语义（不拦截）
        client.caps.size_max = Some(1_000_000);
        let err4 = client.send("me@local.test", &rcpt, &vec![b'x'; 2048]).await.unwrap_err();
        assert!(!matches!(err4, ProtocolError::Limit(_)), "实际: {err4:?}");
    }
}
