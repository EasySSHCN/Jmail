//! OAuth2 授权码 + PKCE（S256）+ 刷新（docs/07 §6 / docs/02 协议栈 协议适配器）。
//!
//! 覆盖（07 §6.1 Gmail 内测 XOAUTH2 / §6.2 Outlook Entra 公共客户端 + PKCE）：
//! - `authorize_url()`：系统浏览器授权页 URL（含 PKCE `code_challenge`、`state`）；
//! - `exchange_code()`：授权码 → access/refresh token（POST 表单到 token 端点）；
//! - `refresh_token()`：refresh token → 新 access token（滚动刷新）；
//! - PKCE：`code_verifier` 43~128 字符 base64url（RFC 7636 §4.1），
//!   `code_challenge = base64url(sha256(verifier))`（§4.2）；
//! - 生命周期：过期前 5 分钟主动刷新（`OAUTH_REFRESH_MARGIN_MS`）、刷新失败限 1 次
//!   （07 §6「token 生命周期统一规则」）。
//!
//! 规范遵守：
//! - **占位符纪律（AGENTS 规范 6）**：`client_id` / `client_secret` 一律由调用方
//!   以占位符参数注入（`CLIENT_ID` / `CLIENT_SECRET`），本模块不内置任何真实值；
//! - **token 不落日志**：`OAuthTokens` 的 `Debug` 全字段脱敏；一切错误文案先经
//!   `redact()` 把已知 token 值替换为 `***` 再上浮（07 §6「DB 与日志零落地」）；
//! - **TLS**：token 端点走 `jmail_crypto::tls`（rustls + ring + webpki-roots 强校验，
//!   传输安全 / ADR v0.1k）；明文 HTTP 仅在 `#[cfg(test)]` 的本地 fixture 入口可用。

use crate::ProtocolError;
use std::time::Duration;

/// Gmail 授权页（07 §6.1）。
pub const GOOGLE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
/// Gmail token 端点（07 §6.1 `POST /token`）。
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Outlook(Entra) 授权页（07 §6.2）。
pub const OUTLOOK_AUTHORIZE_URL: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
/// Outlook(Entra) token 端点（07 §6.2）。
pub const OUTLOOK_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";

/// Gmail 内测受限范围（07 §6.1：公测改 gmail.modify 走 REST）。
pub const GMAIL_SCOPE: &str = "https://mail.google.com/";
/// Outlook IMAP + SMTP + offline_access（07 §6.2 逐字）。
pub const OUTLOOK_SCOPE: &str = "https://outlook.office.com/IMAP.AccessAsUser.All \
                                https://outlook.office.com/SMTP.Send offline_access";

/// 过期前主动刷新的提前量（07 §6：过期前 5 分钟）。
pub const OAUTH_REFRESH_MARGIN_MS: i64 = 5 * 60 * 1000;

/// token 端点请求超时（与 IMAP 读行 30s 同量级）。
pub const OAUTH_HTTP_TIMEOUT: Duration = Duration::from_secs(30);

/// OAuth 提供方（端点/scope 常量表；07 §6.1/§6.2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthProvider {
    Gmail,
    Outlook,
}

impl OAuthProvider {
    pub fn authorize_endpoint(self) -> &'static str {
        match self {
            Self::Gmail => GOOGLE_AUTHORIZE_URL,
            Self::Outlook => OUTLOOK_AUTHORIZE_URL,
        }
    }

    pub fn token_endpoint(self) -> &'static str {
        match self {
            Self::Gmail => GOOGLE_TOKEN_URL,
            Self::Outlook => OUTLOOK_TOKEN_URL,
        }
    }

    /// 授权范围（Gmail 单 scope；Outlook 三 scope 空格分隔）。
    pub fn scope(self) -> &'static str {
        match self {
            Self::Gmail => GMAIL_SCOPE,
            Self::Outlook => OUTLOOK_SCOPE,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gmail => "gmail",
            Self::Outlook => "outlook",
        }
    }

    /// 是否需要 `access_type=offline` + `prompt=consent`（Google 才认这两个参数）。
    fn wants_offline_consent(self) -> bool {
        matches!(self, Self::Gmail)
    }
}

// ── PKCE（RFC 7636）────────────────────────────────────────────────────────

/// `code_verifier` 最短长度（RFC 7636 §4.1）。
pub const PKCE_VERIFIER_MIN: usize = 43;
/// `code_verifier` 最长长度（RFC 7636 §4.1）。
pub const PKCE_VERIFIER_MAX: usize = 128;

/// base64url 无填充（RFC 4648 §5；PKCE 全程使用该形态）。
pub fn base64url_nopad(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// `code_verifier` 合法性（RFC 7636 §4.1：43~128 个 unreserved 字符）。
pub fn is_valid_code_verifier(v: &str) -> bool {
    let n = v.chars().count();
    if !(PKCE_VERIFIER_MIN..=PKCE_VERIFIER_MAX).contains(&n) {
        return false;
    }
    v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~'))
}

/// 生成 `code_verifier`：32 字节 CSPRNG → base64url 无填充 = 43 字符（合法下界）。
pub fn new_code_verifier() -> String {
    use rand::RngCore;
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    base64url_nopad(&buf)
}

/// `code_challenge = base64url(sha256(ascii(verifier)))`（RFC 7636 §4.2 S256）。
pub fn code_challenge_s256(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(verifier.as_bytes());
    base64url_nopad(&digest)
}

// ── URL / 表单编码 ────────────────────────────────────────────────────────

/// RFC 3986 百分号编码（unreserved 原样，其余 `%XX` 大写；空格 → `%20`）。
/// 自实现（10 行）以免为协议层引入额外依赖。
pub fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `application/x-www-form-urlencoded` 键值对拼装（每项均编码）。
pub fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", pct_encode(k), pct_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// 授权页 URL（07 §6.1/§6.2）：`response_type=code` + PKCE S256 + state。
///
/// Gmail 追加 `access_type=offline&prompt=consent`（要 refresh token）；
/// Outlook 追加 `response_mode=query`（Entra 公共客户端默认 frag。
/// 显式要 query 便于本机 loopback 回调直接取 `?code=`）。
pub fn authorize_url(
    provider: OAuthProvider,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    state: &str,
) -> String {
    let mut pairs: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("scope", provider.scope()),
        ("code_challenge", code_challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
    ];
    if provider.wants_offline_consent() {
        pairs.push(("access_type", "offline"));
        pairs.push(("prompt", "consent"));
    } else {
        pairs.push(("response_mode", "query"));
    }
    format!("{}?{}", provider.authorize_endpoint(), form_encode(&pairs))
}

// ── token 端点 ────────────────────────────────────────────────────────────

/// token 端点返回（`access_token` / `refresh_token` / `expires_in`）。
/// `Debug` 手写脱敏：access/refresh token 一律不落日志（07 §6）。
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: Option<String>,
    pub scope: Option<String>,
    /// `expires_in`（秒）；响应未给则 None（按 1 小时保守估）。
    pub expires_in: Option<i64>,
    /// 签发时刻（epoch ms，调用方传入，便于离线测试）。
    pub issued_at_ms: i64,
}

impl std::fmt::Debug for OAuthTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthTokens")
            .field("access_token", &"***redacted***")
            .field(
                "refresh_token",
                &if self.refresh_token.is_some() { "***redacted***" } else { "none" },
            )
            .field("token_type", &self.token_type)
            .field("scope", &self.scope)
            .field("expires_in", &self.expires_in)
            .field("issued_at_ms", &self.issued_at_ms)
            .finish()
    }
}

impl OAuthTokens {
    /// 绝对过期时刻（epoch ms）。`expires_in` 缺失 → 1 小时（Google/Entra 实际值）。
    pub fn expires_at_ms(&self) -> i64 {
        self.issued_at_ms + self.expires_in.unwrap_or(3600).max(0) * 1000
    }

    /// 是否需要在 `now_ms` 时刻刷新（过期前 5 分钟口径，07 §6）。
    pub fn needs_refresh(&self, now_ms: i64) -> bool {
        now_ms >= self.expires_at_ms() - OAUTH_REFRESH_MARGIN_MS
    }

    /// 对外可用形态（构造 SASL 用；不与 Debug 混用）。
    pub fn bearer(&self) -> &str {
        &self.access_token
    }
}

/// 错误/日志文案脱敏：把已知敏感值替换为 `***`，并截断到 300 字符。
///
/// 07 §6「token 不得落日志」的落地手段：token 端点的错误响应、服务器原文
/// 在拼进 `ProtocolError` 之前必须过这一层。
pub fn redact(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if s.len() >= 4 && !s.is_empty() {
            out = out.replace(s, "***");
        }
    }
    // 兜底：形如 `access_token=xxx` / `"refresh_token":"xxx"` 的模式整段打码
    out = redact_keyed(&out, "access_token");
    out = redact_keyed(&out, "refresh_token");
    out = redact_keyed(&out, "id_token");
    if out.chars().count() > 300 {
        out = out.chars().take(300).collect::<String>() + "…";
    }
    out
}

/// 把 `key=...` / `"key":"..."` 形态的取值打码（不依赖具体值，防御未声明的 secret）。
fn redact_keyed(text: &str, key: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(key) {
        out.push_str(&rest[..pos]);
        out.push_str(key);
        let after = &rest[pos + key.len()..];
        // 吃掉键与值之间的分隔符（`"` `:` `=` 空白）
        let value_start = after
            .find(|c: char| !matches!(c, '"' | ':' | '=' | ' ' | '\t'))
            .unwrap_or(after.len());
        out.push_str(&after[..value_start]);
        let value = &after[value_start..];
        let value_end = value
            .find(|c: char| matches!(c, '&' | ',' | '"' | '}' | ' ' | '\r' | '\n'))
            .unwrap_or(value.len());
        if value_end > 0 {
            out.push_str("***");
            rest = &value[value_end..];
        } else {
            rest = value;
        }
    }
    out.push_str(rest);
    out
}

/// token 响应解析（纯函数；单测直测）。
///
/// 契约：
/// - `status != 200` → `Auth`（文案脱敏后携带服务器 `error` / `error_description`）；
/// - 200 但缺 `access_token` → `Auth`（端点异常，不当成成功）；
/// - `expires_in` 兼容数字与字符串两种 JSON 形态（Entra 偶有字符串）；
/// - `refresh_token` 缺失 = None（Gmail 仅在首次授权 / prompt=consent 时下发）。
pub fn parse_token_response(status: u16, body: &[u8], now_ms: i64) -> Result<OAuthTokens, ProtocolError> {
    let text = String::from_utf8_lossy(body).into_owned();
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        ProtocolError::Auth(format!(
            "token 端点响应非 JSON（HTTP {status}）：{}",
            redact(&text, &[])
        ))
    })?;
    // 错误响应形态（RFC 6749 §5.2）
    if let Some(err) = json.get("error").and_then(|v| v.as_str()) {
        let desc = json
            .get("error_description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let mut detail = format!("token 端点错误 {err}");
        if !desc.is_empty() {
            detail.push_str(&format!(": {desc}"));
        }
        return Err(ProtocolError::Auth(redact(&detail, &[])));
    }
    if status != 200 {
        return Err(ProtocolError::Auth(format!(
            "token 端点 HTTP {status}：{}",
            redact(&text, &[])
        )));
    }
    let access = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if access.is_empty() {
        return Err(ProtocolError::Auth(format!(
            "token 响应缺 access_token：{}",
            redact(&text, &[])
        )));
    }
    let refresh = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let expires_in = json.get("expires_in").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    });
    Ok(OAuthTokens {
        access_token: access,
        refresh_token: refresh,
        token_type: json
            .get("token_type")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        scope: json.get("scope").and_then(|v| v.as_str()).map(|s| s.to_string()),
        expires_in,
        issued_at_ms: now_ms,
    })
}

// ── HTTP 传输（token 端点 POST 表单）──────────────────────────────────────

/// 表单提交参数集（`exchange_code` / `refresh_token` 共用）。
fn authorization_code_form<'a>(
    client_id: &'a str,
    client_secret: Option<&'a str>,
    code: &'a str,
    code_verifier: &'a str,
    redirect_uri: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut pairs: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", code_verifier),
    ];
    if let Some(secret) = client_secret {
        pairs.push(("client_secret", secret));
    }
    pairs
}

/// 授权码换 token（07 §6.1 loopback 回调 code → POST /token）。
///
/// `client_secret = None` 即公共客户端（Entra 原生应用 + PKCE，07 §6.2）；
/// Google 桌面客户端通常带 secret（调用方以占位符参数注入）。
pub async fn exchange_code(
    provider: OAuthProvider,
    client_id: &str,
    client_secret: Option<&str>,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
    now_ms: i64,
) -> Result<OAuthTokens, ProtocolError> {
    if !is_valid_code_verifier(code_verifier) {
        return Err(ProtocolError::Proto(format!(
            "code_verifier 非法（需 {PKCE_VERIFIER_MIN}~{PKCE_VERIFIER_MAX} 个 unreserved 字符）"
        )));
    }
    let pairs = authorization_code_form(client_id, client_secret, code, code_verifier, redirect_uri);
    let form = form_encode(&pairs);
    let (status, body) = post_form(provider.token_endpoint(), &form, OAUTH_HTTP_TIMEOUT).await?;
    parse_token_response(status, &body, now_ms).map_err(|e| redact_error(e, &[code, code_verifier]))
}

/// 刷新 access token（07 §6：滚动刷新；`invalid_grant` = refresh token 失效 →
/// 调用方须把账户标「需重新授权」，禁止无限重试）。
pub async fn refresh_token(
    provider: OAuthProvider,
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
    now_ms: i64,
) -> Result<OAuthTokens, ProtocolError> {
    let mut pairs: Vec<(&str, &str)> = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", client_id),
        ("scope", provider.scope()),
    ];
    if let Some(secret) = client_secret {
        pairs.push(("client_secret", secret));
    }
    let form = form_encode(&pairs);
    let (status, body) = post_form(provider.token_endpoint(), &form, OAUTH_HTTP_TIMEOUT).await?;
    parse_token_response(status, &body, now_ms)
        .map_err(|e| redact_error(e, &[refresh_token]))
}

/// 已分类错误 → 把已知敏感值从文案里抹掉（`ProtocolError` 各变体的文本重建）。
fn redact_error(e: ProtocolError, secrets: &[&str]) -> ProtocolError {
    fn fix(s: String, secrets: &[&str]) -> String {
        redact(&s, secrets)
    }
    match e {
        ProtocolError::Auth(m) => ProtocolError::Auth(fix(m, secrets)),
        ProtocolError::Proto(m) => ProtocolError::Proto(fix(m, secrets)),
        ProtocolError::Tls(m) => ProtocolError::Tls(fix(m, secrets)),
        ProtocolError::Timeout(m) => ProtocolError::Timeout(fix(m, secrets)),
        ProtocolError::Io(m) => ProtocolError::Io(fix(m, secrets)),
        ProtocolError::ConnectionClosed(m) => ProtocolError::ConnectionClosed(fix(m, secrets)),
        ProtocolError::Unsupported(m) => ProtocolError::Unsupported(fix(m, secrets)),
        ProtocolError::Limit(m) => ProtocolError::Limit(fix(m, secrets)),
        ProtocolError::NotFound(m) => ProtocolError::NotFound(fix(m, secrets)),
    }
}

/// 生产入口：仅 https（传输安全；明文不可用）。
async fn post_form(url: &str, form: &str, timeout: Duration) -> Result<(u16, Vec<u8>), ProtocolError> {
    post_form_with_policy(url, form, timeout, false).await
}

/// 测试入口（`#[cfg(test)]` 编译期存在）：额外放行 **回环明文 http**，用于本地
/// token 端点 fixture（与 `lib.rs::https_get_bytes_fixture` 同口径）。
#[cfg(test)]
async fn post_form_fixture(
    url: &str,
    form: &str,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), ProtocolError> {
    post_form_with_policy(url, form, timeout, true).await
}

async fn post_form_with_policy(
    url: &str,
    form: &str,
    timeout: Duration,
    allow_plain_http: bool,
) -> Result<(u16, Vec<u8>), ProtocolError> {
    let (scheme, rest) = if let Some(r) = url.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = url.strip_prefix("http://") {
        if !allow_plain_http {
            return Err(ProtocolError::Proto(
                "token 端点必须 https（传输安全：明文通道不可用）".into(),
            ));
        }
        ("http", r)
    } else {
        return Err(ProtocolError::Proto("token 端点仅支持 http(s)".into()));
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let hostport = hostport.rsplit_once('@').map(|(_, h)| h).unwrap_or(hostport);
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (h, p.parse::<u16>().unwrap_or(443))
        }
        _ => (hostport, if scheme == "https" { 443 } else { 80 }),
    };
    let io = async {
        let tcp = tokio::net::TcpStream::connect((host, port))
            .await
            .map_err(ProtocolError::io)?;
        let req = format!(
            "POST {path} HTTP/1.1\r\nHost: {hostport}\r\nUser-Agent: Jmail-OAuth/1.0\r\n\
             Content-Type: application/x-www-form-urlencoded\r\nAccept: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{form}",
            form.len()
        );
        let mut raw: Vec<u8> = Vec::new();
        if scheme == "https" {
            use jmail_crypto::tls::connector;
            use rustls_pki_types::ServerName;
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let sni = ServerName::try_from(host.to_string())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            let mut tls = connector()
                .connect(sni, tcp)
                .await
                .map_err(|e| ProtocolError::Tls(e.to_string()))?;
            tls.write_all(req.as_bytes()).await.map_err(ProtocolError::io)?;
            tls.flush().await.map_err(ProtocolError::io)?;
            tls.read_to_end(&mut raw).await.map_err(ProtocolError::io)?;
        } else {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut plain = tcp;
            plain.write_all(req.as_bytes()).await.map_err(ProtocolError::io)?;
            plain.flush().await.map_err(ProtocolError::io)?;
            plain.read_to_end(&mut raw).await.map_err(ProtocolError::io)?;
        }
        split_http_response(&raw)
    };
    tokio::time::timeout(timeout, io)
        .await
        .map_err(|_| ProtocolError::Timeout(format!("token 端点请求超时 {timeout:?}")))?
}

/// HTTP/1.1 响应拆分（状态码 + 体；Content-Length 优先，否则按 chunked/读尽）。
pub fn split_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), ProtocolError> {
    let head_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| ProtocolError::Proto("HTTP 响应缺头部结束标记".into()))?;
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| ProtocolError::Proto(format!("HTTP 状态行异常: {status_line}")))?;
    let mut chunked = false;
    let mut content_len: Option<usize> = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            let k = k.trim();
            let v = v.trim();
            if k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.parse::<usize>().ok();
            }
        }
    }
    let body_raw = &raw[head_end + 4..];
    let body = if chunked {
        decode_chunked(body_raw).ok_or_else(|| ProtocolError::Proto("chunked 响应解码失败".into()))?
    } else if let Some(n) = content_len {
        body_raw[..n.min(body_raw.len())].to_vec()
    } else {
        body_raw.to_vec()
    };
    Ok((status, body))
}

/// `Transfer-Encoding: chunked` 解码（纯函数；token 端点偶用分块传输）。
pub fn decode_chunked(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    loop {
        // 读块长行（十六进制，可带 `;ext`）
        let line_end = raw[i..].windows(2).position(|w| w == b"\r\n")? + i;
        let line = std::str::from_utf8(&raw[i..line_end]).ok()?;
        let hex = line.split(';').next()?.trim();
        let size = usize::from_str_radix(hex, 16).ok()?;
        i = line_end + 2;
        if size == 0 {
            return Some(out);
        }
        if i + size > raw.len() {
            return None;
        }
        out.extend_from_slice(&raw[i..i + size]);
        i += size;
        if raw.get(i..i + 2) == Some(b"\r\n") {
            i += 2;
        } else {
            return None;
        }
    }
}

// ── 单测（纯离线：无任何外部网络）──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7636_appendix_b_vector() {
        // RFC 7636 附录 B 已知向量
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert!(is_valid_code_verifier(verifier));
        assert_eq!(code_challenge_s256(verifier), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn pkce_verifier_rules() {
        // 长度边界：42 非法 / 43 合法 / 128 合法 / 129 非法
        assert!(!is_valid_code_verifier(&"a".repeat(42)));
        assert!(is_valid_code_verifier(&"a".repeat(43)));
        assert!(is_valid_code_verifier(&"a".repeat(128)));
        assert!(!is_valid_code_verifier(&"a".repeat(129)));
        // 字符集：`+`/`/`/`=` 不是 unreserved
        assert!(!is_valid_code_verifier(&format!("{}+", "a".repeat(43))));
        assert!(!is_valid_code_verifier(&format!("{}/", "a".repeat(43))));
        assert!(!is_valid_code_verifier(&format!("{}=", "a".repeat(43))));
        // 生成器：长度合法、两两不同（CSPRNG）
        let a = new_code_verifier();
        let b = new_code_verifier();
        assert!(is_valid_code_verifier(&a), "{a}");
        assert_ne!(a, b);
        // challenge 恒为 43 字符 base64url（sha256 → 32B → 43 字符）
        assert_eq!(code_challenge_s256(&a).len(), 43);
    }

    #[test]
    fn authorize_url_carries_pkce_and_encoded_params() {
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let ch = code_challenge_s256(v);
        let url = authorize_url(
            OAuthProvider::Gmail,
            "CLIENT_ID.apps.googleusercontent.com",
            "http://127.0.0.1:49152/cb",
            &ch,
            "STATE_XYZ",
        );
        assert!(url.starts_with(GOOGLE_AUTHORIZE_URL));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&format!("code_challenge={ch}")));
        assert!(url.contains("state=STATE_XYZ"));
        // scope 里的 `/` 与空格必须编码，不得原样出现
        assert!(url.contains("scope=https%3A%2F%2Fmail.google.com%2F"), "{url}");
        assert!(!url.contains("https://mail.google.com/ "), "scope 不得原样拼接");
        // redirect_uri 的 `:`/`/` 编码
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A49152%2Fcb"), "{url}");
        // Gmail 要 offline + consent
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));

        let out = authorize_url(
            OAuthProvider::Outlook,
            "CLIENT_ID",
            "http://localhost:49153/cb",
            &ch,
            "S2",
        );
        assert!(out.starts_with(OUTLOOK_AUTHORIZE_URL));
        assert!(out.contains("response_mode=query"));
        assert!(!out.contains("access_type=offline"), "Entra 不用 access_type");
        // 三 scope 以 %20 分隔
        assert!(
            out.contains(
                "scope=https%3A%2F%2Foutlook.office.com%2FIMAP.AccessAsUser.All%20\
                 https%3A%2F%2Foutlook.office.com%2FSMTP.Send%20offline_access"
            ),
            "{out}"
        );
    }

    #[test]
    fn percent_encoding_roundtrip_edges() {
        assert_eq!(pct_encode("abc-._~123"), "abc-._~123");
        assert_eq!(pct_encode("a b"), "a%20b");
        assert_eq!(pct_encode("a+b/c="), "a%2Bb%2Fc%3D");
        assert_eq!(pct_encode("中文"), "%E4%B8%AD%E6%96%87");
        assert_eq!(
            form_encode(&[("g", "authorization code"), ("s", "a b")]),
            "g=authorization%20code&s=a%20b"
        );
    }

    #[test]
    fn token_response_success_and_chunked_expiry() {
        let body = br#"{"access_token":"ACCESS_1","refresh_token":"REFRESH_1",
                        "expires_in":3600,"token_type":"Bearer","scope":"https://mail.google.com/"}"#;
        let t = parse_token_response(200, body, 1_000_000).expect("解析成功");
        assert_eq!(t.bearer(), "ACCESS_1");
        assert_eq!(t.refresh_token.as_deref(), Some("REFRESH_1"));
        assert_eq!(t.expires_in, Some(3600));
        assert_eq!(t.expires_at_ms(), 1_000_000 + 3_600_000);
        // 过期前 5 分钟之前不刷新；进入 5 分钟窗口即刷新（阈值 = expires_at - 300s）
        assert!(!t.needs_refresh(4_299_999), "距过期 >5 分钟不刷新");
        assert!(t.needs_refresh(4_300_000), "进入 5 分钟窗口即刷新");
        assert!(t.needs_refresh(4_600_000), "已过期必刷新");
        // expires_in 字符串形态（Entra 偶见）
        let t2 = parse_token_response(200, br#"{"access_token":"A","expires_in":"120"}"#, 0).unwrap();
        assert_eq!(t2.expires_at_ms(), 120_000);
        // 缺 expires_in → 1 小时保守估
        let t3 = parse_token_response(200, br#"{"access_token":"A"}"#, 0).unwrap();
        assert_eq!(t3.expires_at_ms(), 3_600_000);
        assert!(t3.refresh_token.is_none());
    }

    #[test]
    fn token_error_response_redacted_and_typed() {
        // RFC 6749 §5.2 错误形态 → Auth，且不得把 token 值带出去
        let body = br#"{"error":"invalid_grant","error_description":"Token has been expired or revoked. access_token=SECRET_ACCESS refresh_token=SECRET_REFRESH"}"#;
        let err = parse_token_response(400, body, 0).expect_err("必须报错");
        assert!(matches!(err, ProtocolError::Auth(_)), "{err:?}");
        let msg = err.to_string();
        assert!(msg.contains("invalid_grant"), "{msg}");
        assert!(!msg.contains("SECRET_ACCESS"), "access token 泄漏进错误文案: {msg}");
        assert!(!msg.contains("SECRET_REFRESH"), "refresh token 泄漏进错误文案: {msg}");
        assert!(msg.contains("***"), "{msg}");
        // 200 但缺 access_token → Auth（不当成功）
        let err = parse_token_response(200, br#"{"token_type":"Bearer"}"#, 0).unwrap_err();
        assert!(matches!(err, ProtocolError::Auth(_)), "{err:?}");
        // 非 JSON → Auth
        let err = parse_token_response(200, b"<html>oops</html>", 0).unwrap_err();
        assert!(matches!(err, ProtocolError::Auth(_)), "{err:?}");
    }

    #[test]
    fn debug_output_never_leaks_tokens() {
        let t = OAuthTokens {
            access_token: "MOCK_ACCESS_TOKEN_VALUE".into(),
            refresh_token: Some("MOCK_REFRESH_TOKEN_VALUE".into()),
            token_type: Some("Bearer".into()),
            scope: None,
            expires_in: Some(60),
            issued_at_ms: 0,
        };
        let dbg = format!("{t:?}");
        assert!(!dbg.contains("MOCK_ACCESS_TOKEN_VALUE"), "{dbg}");
        assert!(!dbg.contains("MOCK_REFRESH_TOKEN_VALUE"), "{dbg}");
        assert!(dbg.contains("redacted"));
        // redact() 直接调用：任意 secret 与 key=value 两种形态都打码
        let out = redact("failed for client_secret=abcdef123 and x", &["abcdef123"]);
        assert!(!out.contains("abcdef123"), "{out}");
        let out = redact(r#"{"access_token":"abc.def.ghi","ok":1}"#, &[]);
        assert!(!out.contains("abc.def.ghi"), "{out}");
    }

    #[test]
    fn chunked_decode_and_http_split() {
        let chunked = b"4\r\n{\"a\"\r\n3\r\n:1}\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(chunked).unwrap(), b"{\"a\":1}");
        assert!(decode_chunked(b"zz\r\n").is_none());

        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
        let (st, body) = split_http_response(raw).unwrap();
        assert_eq!(st, 200);
        assert_eq!(body, b"{\"a\":1}");

        let raw = b"HTTP/1.1 400 Bad Request\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n";
        let (st, body) = split_http_response(raw).unwrap();
        assert_eq!((st, body.as_slice()), (400, b"abc".as_slice()));
        // 缺结束标记 → Proto
        assert!(split_http_response(b"HTTP/1.1 200 OK").is_err());
    }

    /// 本地 token 端点 fixture（回环明文，仅测试入口放行）：证明 POST 表单 +
    /// 状态/体解析全链可用；生产入口对 http:// 一律拒（传输安全）。
    #[tokio::test]
    async fn token_endpoint_fixture_roundtrip_and_status_mapping() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_srv = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let seen = seen_srv.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    loop {
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&buf[..pos]).into_owned();
                            let len = head
                                .lines()
                                .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
                                .and_then(|l| l.split(':').nth(1))
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            if buf.len() >= pos + 4 + len {
                                seen.lock().unwrap().push(String::from_utf8_lossy(&buf[pos + 4..]).into_owned());
                                break;
                            }
                        }
                    }
                    let body = br#"{"access_token":"FIXTURE_ACCESS","refresh_token":"FIXTURE_REFRESH","expires_in":3600}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                });
            }
        });
        let url = format!("http://{addr}/token");
        let form = form_encode(&[("grant_type", "authorization_code"), ("code", "A B")]);
        let (st, body) = post_form_fixture(&url, &form, Duration::from_secs(5)).await.expect("POST 往返");
        assert_eq!(st, 200);
        let toks = parse_token_response(st, &body, 42).expect("解析");
        assert_eq!(toks.bearer(), "FIXTURE_ACCESS");
        assert_eq!(toks.refresh_token.as_deref(), Some("FIXTURE_REFRESH"));
        let sent = seen.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "服务端应收到一次表单体");
        assert_eq!(sent[0], "grant_type=authorization_code&code=A%20B", "表单必须逐字节编码");

        // 生产入口（https-only）对明文 http:// 直接拒
        let err = post_form(&url, &form, Duration::from_secs(5)).await.expect_err("生产入口禁明文");
        assert!(err.to_string().contains("https"), "{err}");
    }

    #[test]
    fn token_forms_shape() {
        let f = form_encode(&authorization_code_form(
            "CLIENT_ID",
            None,
            "the-code",
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
            "http://localhost:49153/cb",
        ));
        assert!(f.starts_with("grant_type=authorization_code&"), "{f}");
        assert!(f.contains("code=the-code"));
        assert!(f.contains("client_id=CLIENT_ID"));
        assert!(f.contains("code_verifier=dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"));
        assert!(!f.contains("client_secret"), "公共客户端不得带 secret: {f}");
        // 带 secret 时出现 client_secret 项
        let f2 = form_encode(&authorization_code_form(
            "CLIENT_ID",
            Some("CLIENT_SECRET"),
            "c",
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
            "http://127.0.0.1:1/cb",
        ));
        assert!(f2.contains("client_secret=CLIENT_SECRET"), "{f2}");
    }

    #[tokio::test]
    async fn exchange_code_rejects_bad_verifier_before_network() {
        let err = exchange_code(
            OAuthProvider::Gmail,
            "CLIENT_ID",
            None,
            "code",
            "too-short",
            "http://127.0.0.1:1/cb",
            0,
        )
        .await
        .expect_err("非法 verifier 必须在触网前拒绝");
        assert!(matches!(err, ProtocolError::Proto(_)), "{err:?}");
    }
}
