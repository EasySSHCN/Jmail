//! OAuth2 授权流（PKCE）—— 纯逻辑层，不含 HTTP 客户端。
//!
//! 设计取舍（2026-12-12）：
//!   `jmail-api` 没有 reqwest/hyper，引入并把 TLS 栈带进来会让三端产物变大且编译变慢。
//!   因此本模块只做三件**纯函数**的事：
//!     ① 生成 PKCE code_verifier / code_challenge（S256）
//!     ② 拼授权 URL（用户在浏览器打开）
//!     ③ 拼 token 交换请求 + 解析响应 JSON
//!   **HTTP 发送交给平台侧**（Android 用系统网络，鸿蒙用 http 模块，Windows 用 Tauri 的 fetch），
//!   平台拿到 (url, body) 发出去，把响应体回传给 `oauth2_parse_token_response`。
//!
//! 这样做的代价：调用方多一步。收益：core 零新依赖，且各端能用自己最可靠的网络栈。
//!
//! 协议要点（RFC 6749 + RFC 7636）：
//!   - 授权端点：`{auth_url}?response_type=code&client_id=...&redirect_uri=...&scope=...&state=...&code_challenge=...&code_challenge_method=S256`
//!   - 交换端点：POST `{token_url}`，`grant_type=authorization_code&code=...&redirect_uri=...&client_id=...&code_verifier=...[&client_secret=...]`
//!   - PKCE：`code_challenge = base64url(sha256(code_verifier))`，verifier 为 43–128 字符的
//!     `[A-Za-z0-9-._~]`

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::JmailError;

/// 支持的 OAuth2 提供方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OAuth2Provider {
    Gmail,
    Outlook,
}

impl OAuth2Provider {
    /// 授权端点
    pub fn auth_url(&self) -> &'static str {
        match self {
            OAuth2Provider::Gmail => "https://accounts.google.com/o/oauth2/v2/auth",
            OAuth2Provider::Outlook => "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        }
    }

    /// token 交换端点
    pub fn token_url(&self) -> &'static str {
        match self {
            OAuth2Provider::Gmail => "https://oauth2.googleapis.com/token",
            OAuth2Provider::Outlook => "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        }
    }

    /// 默认 scope。Gmail 需要 mail 全权（IMAP/SMTP 的 XOAUTH2 走这个）；
    /// Outlook 用 offline_access 拿 refresh_token。
    pub fn default_scope(&self) -> &'static str {
        match self {
            OAuth2Provider::Gmail => "https://mail.google.com/",
            OAuth2Provider::Outlook => {
                "https://outlook.office.com/IMAP.AccessAsUser.All \
                 https://outlook.office.com/SMTP.Send offline_access"
            }
        }
    }
}

/// PKCE 密钥对。
#[derive(Debug, Clone, uniffi::Record)]
pub struct OAuth2Pkce {
    pub code_verifier: String,
    pub code_challenge: String,
}

/// 授权 URL 构建结果（同时把 state 与 verifier 带回去，调用方需保存到授权完成）。
#[derive(Debug, Clone, uniffi::Record)]
pub struct OAuth2AuthRequest {
    pub url: String,
    pub state: String,
    pub code_verifier: String,
}

/// token 交换请求（URL + 表单体 + Content-Type），由平台侧发送。
#[derive(Debug, Clone, uniffi::Record)]
pub struct OAuth2TokenRequest {
    pub url: String,
    pub content_type: String,
    pub body: String,
}

/// token 交换结果。
#[derive(Debug, Clone, uniffi::Record)]
pub struct OAuth2TokenBundle {
    /// 访问令牌（**已加 `oauth2:` 前缀**，可直接作为账户凭据落 keystore——
    /// 与 `jmail-api::OAUTH2_TOKEN_PREFIX` 的约定一致）
    pub access_token_prefixed: String,
    /// 原始 access token（不含前缀，供诊断/测试使用，落库时不要用这个）
    pub access_token_raw: String,
    /// refresh token（可能为空：Gmail 只在首次授权给，Outlook 需要 offline_access）
    pub refresh_token: Option<String>,
    /// access token 有效期（秒），未知时为 None
    pub expires_in: Option<u64>,
    /// scope（服务端可能缩减）
    pub scope: Option<String>,
}

// ---------------------------------------------------------------- 内部工具

/// 生成 PKCE code_verifier：32 字节随机 → base64url（43 字符，落在 RFC 7636 的 43–128 区间）。
fn make_code_verifier() -> String {
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// `code_challenge = base64url(sha256(verifier))`（S256）。
fn make_code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// 生成 state：16 字节随机 → base64url（用于防 CSRF，回调时比对）。
fn make_state() -> String {
    let mut buf = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// 极简 URL 查询串编码（只编码必须编码的字符；比引 url crate 轻）。
fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 表单体编码（`application/x-www-form-urlencoded`）。
fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

// ---------------------------------------------------------------- 公开 API（纯函数）

/// 生成 PKCE 密钥对。
pub fn oauth2_pkce_pair() -> OAuth2Pkce {
    let verifier = make_code_verifier();
    let challenge = make_code_challenge(&verifier);
    OAuth2Pkce {
        code_verifier: verifier,
        code_challenge: challenge,
    }
}

/// 构建授权 URL（含 PKCE）。
///
/// `client_id` 为空时返回 `JmailError::Config`——这是"应用未配置 CLIENT_ID"的明确落点，
/// 与真机判据⑤「选 OAuth2 档应报 CLIENT_ID 类明确错误」一致。
pub fn oauth2_build_auth_url(
    provider: OAuth2Provider,
    client_id: &str,
    redirect_uri: &str,
    scope: Option<&str>,
) -> Result<OAuth2AuthRequest, JmailError> {
    if client_id.trim().is_empty() {
        return Err(JmailError::Config(
            "OAuth2 未配置 CLIENT_ID：请先在构建配置或设置中填入提供方分配的客户端 ID".into(),
        ));
    }
    if redirect_uri.trim().is_empty() {
        return Err(JmailError::Config(
            "OAuth2 回调地址为空：应形如 jmail://oauth2/callback".into(),
        ));
    }
    let pkce = oauth2_pkce_pair();
    let state = make_state();
    let sc = scope.unwrap_or_else(|| provider.default_scope());

    let query = form_encode(&[
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("scope", sc),
        ("state", &state),
        ("code_challenge", &pkce.code_challenge),
        ("code_challenge_method", "S256"),
        // 部分提供方（Google）需要显式要 offline 才能拿 refresh_token
        ("access_type", "offline"),
        ("prompt", "consent"),
    ]);

    Ok(OAuth2AuthRequest {
        url: format!("{}?{}", provider.auth_url(), query),
        state,
        code_verifier: pkce.code_verifier,
    })
}

/// 构建 token 交换请求（PKCE，`grant_type=authorization_code`）。
///
/// `client_secret` 传空串表示 public client（纯 PKCE，无 secret）——Gmail 的"桌面应用"
/// 类型与 Outlook 的"移动应用"类型都支持这种方式。
pub fn oauth2_build_token_request(
    provider: OAuth2Provider,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<OAuth2TokenRequest, JmailError> {
    if code.trim().is_empty() {
        return Err(JmailError::Config("OAuth2 授权码为空".into()));
    }
    if code_verifier.trim().is_empty() {
        return Err(JmailError::Config("OAuth2 code_verifier 为空".into()));
    }
    let mut pairs: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", code_verifier),
    ];
    if !client_secret.trim().is_empty() {
        pairs.push(("client_secret", client_secret));
    }
    Ok(OAuth2TokenRequest {
        url: provider.token_url().to_string(),
        content_type: "application/x-www-form-urlencoded".into(),
        body: form_encode(&pairs),
    })
}

/// 解析 token 端点返回的 JSON。
///
/// 成功响应含 `access_token` / 可选 `refresh_token` / `expires_in` / `scope`；
/// 失败响应含 `error` / `error_description`。
pub fn oauth2_parse_token_response(json_body: &str) -> Result<OAuth2TokenBundle, JmailError> {
    let v: serde_json::Value = serde_json::from_str(json_body)
        .map_err(|e| JmailError::Config(format!("OAuth2 token 响应不是合法 JSON: {e}")))?;

    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        let desc = v
            .get("error_description")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let hint = match err {
            "invalid_client" => "（CLIENT_ID/SECRET 不正确，或该客户端类型不允许此流程）",
            "invalid_grant" => "（授权码已过期/已使用，或 code_verifier 与 challenge 不匹配）",
            "redirect_uri_mismatch" => "（回调地址与提供方登记的不一致）",
            "invalid_scope" => "（scope 未在提供方控制台开通）",
            _ => "",
        };
        return Err(JmailError::Config(format!(
            "OAuth2 授权失败: {err}{hint}{}",
            if desc.is_empty() {
                String::new()
            } else {
                format!(" — {desc}")
            }
        )));
    }

    let raw = v
        .get("access_token")
        .and_then(|x| x.as_str())
        .ok_or_else(|| JmailError::Config("OAuth2 token 响应缺少 access_token".into()))?;

    // 与 add_account 的约定一致：keystore 里存带 oauth2: 前缀的令牌
    let prefixed = format!("{}{}", crate::OAUTH2_TOKEN_PREFIX, raw);

    Ok(OAuth2TokenBundle {
        access_token_prefixed: prefixed,
        access_token_raw: raw.to_string(),
        refresh_token: v
            .get("refresh_token")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        expires_in: v.get("expires_in").and_then(|x| x.as_u64()),
        scope: v.get("scope").and_then(|x| x.as_str()).map(|s| s.to_string()),
    })
}

/// 从回调 URL 里取出 `code` 与 `state`（形如 `jmail://oauth2/callback?code=...&state=...`）。
///
/// 调用方需自行比对返回的 `state` 与发起授权时保存的 `state` 一致。
pub fn oauth2_parse_callback(callback_url: &str) -> Result<(String, Option<String>), JmailError> {
    let q = callback_url
        .split_once('?')
        .map(|(_, q)| q)
        .ok_or_else(|| JmailError::Config("OAuth2 回调 URL 缺少查询串".into()))?;

    let mut code = None;
    let mut state = None;
    let mut err = None;

    for pair in q.split('&') {
        let (k, v) = match pair.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        let decoded = percent_decode(v);
        match k {
            "code" => code = Some(decoded),
            "state" => state = Some(decoded),
            "error" => err = Some(decoded),
            _ => {}
        }
    }

    if let Some(e) = err {
        return Err(JmailError::Config(format!(
            "OAuth2 授权被拒绝或失败: {e}"
        )));
    }
    let code = code.ok_or_else(|| JmailError::Config("OAuth2 回调 URL 缺少 code 参数".into()))?;
    Ok((code, state))
}

/// 回调 URL 里的百分号解码（只处理 %XX 与 '+'）。
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_pair_shape() {
        let p = oauth2_pkce_pair();
        // RFC 7636：verifier 43–128 字符
        assert!(
            (43..=128).contains(&p.code_verifier.len()),
            "verifier 长度 {} 不在 43–128",
            p.code_verifier.len()
        );
        // S256 challenge 是 32 字节的 base64url no-pad = 43 字符
        assert_eq!(p.code_challenge.len(), 43);
        // 挑战必须能被独立算出来
        let again = make_code_challenge(&p.code_verifier);
        assert_eq!(again, p.code_challenge);
        // 必须是 URL 安全字符
        assert!(p.code_verifier.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
    }

    #[test]
    fn pkce_is_random_per_call() {
        let a = oauth2_pkce_pair();
        let b = oauth2_pkce_pair();
        assert_ne!(a.code_verifier, b.code_verifier, "两次 PKCE 不应相同");
    }

    #[test]
    fn auth_url_contains_required_params() {
        let r = oauth2_build_auth_url(
            OAuth2Provider::Gmail,
            "client-123.apps.googleusercontent.com",
            "jmail://oauth2/callback",
            None,
        )
        .expect("应能构建");
        for key in [
            "response_type=code",
            "client_id=client-123.apps.googleusercontent.com",
            "redirect_uri=jmail%3A%2F%2Foauth2%2Fcallback",
            "code_challenge=",
            "code_challenge_method=S256",
            "state=",
            "access_type=offline",
        ] {
            assert!(r.url.contains(key), "授权 URL 缺 {key}: {}", r.url);
        }
        assert!(r.url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(!r.state.is_empty());
        assert!(!r.code_verifier.is_empty());
    }

    #[test]
    fn outlook_uses_its_own_endpoints() {
        let r = oauth2_build_auth_url(
            OAuth2Provider::Outlook,
            "cid",
            "jmail://oauth2/callback",
            None,
        )
        .unwrap();
        assert!(r.url.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"));
        let t = oauth2_build_token_request(
            OAuth2Provider::Outlook,
            "cid",
            "",
            "the-code",
            "jmail://oauth2/callback",
            "verifier",
        )
        .unwrap();
        assert_eq!(t.url, "https://login.microsoftonline.com/common/oauth2/v2.0/token");
    }

    #[test]
    fn empty_client_id_is_explicit_config_error() {
        let e = oauth2_build_auth_url(OAuth2Provider::Gmail, "", "jmail://oauth2/callback", None)
            .unwrap_err();
        let msg = format!("{e}");
        assert!(msg.contains("CLIENT_ID"), "错误文案应点明 CLIENT_ID: {msg}");
    }

    #[test]
    fn empty_redirect_uri_is_rejected() {
        let e = oauth2_build_auth_url(OAuth2Provider::Gmail, "cid", "  ", None).unwrap_err();
        assert!(format!("{e}").contains("回调地址"));
    }

    #[test]
    fn token_request_includes_verifier_and_omits_empty_secret() {
        let t = oauth2_build_token_request(
            OAuth2Provider::Gmail,
            "cid",
            "",
            "code-abc",
            "jmail://oauth2/callback",
            "verifier-xyz",
        )
        .unwrap();
        assert!(t.body.contains("grant_type=authorization_code"));
        assert!(t.body.contains("code=code-abc"));
        assert!(t.body.contains("code_verifier=verifier-xyz"));
        assert!(!t.body.contains("client_secret"), "空 secret 不应出现在表单里");
        assert_eq!(t.content_type, "application/x-www-form-urlencoded");
    }

    #[test]
    fn token_request_includes_secret_when_given() {
        let t = oauth2_build_token_request(
            OAuth2Provider::Gmail,
            "cid",
            "s3cret",
            "c",
            "jmail://oauth2/callback",
            "v",
        )
        .unwrap();
        assert!(t.body.contains("client_secret=s3cret"));
    }

    #[test]
    fn parse_success_response_prefixes_token() {
        let body = r#"{"access_token":"ya29.abc","refresh_token":"1//ref","expires_in":3599,"scope":"https://mail.google.com/"}"#;
        let b = oauth2_parse_token_response(body).unwrap();
        assert_eq!(b.access_token_raw, "ya29.abc");
        // 关键：落 keystore 的那个必须带前缀
        assert_eq!(b.access_token_prefixed, format!("{}ya29.abc", crate::OAUTH2_TOKEN_PREFIX));
        assert_eq!(b.refresh_token.as_deref(), Some("1//ref"));
        assert_eq!(b.expires_in, Some(3599));
    }

    #[test]
    fn parse_error_response_is_actionable() {
        let body = r#"{"error":"invalid_grant","error_description":"Bad Request"}"#;
        let e = oauth2_parse_token_response(body).unwrap_err();
        let msg = format!("{e}");
        assert!(msg.contains("invalid_grant"));
        assert!(msg.contains("code_verifier"), "应提示 verifier 不匹配的可能: {msg}");
        assert!(msg.contains("Bad Request"), "应带服务端描述: {msg}");
    }

    #[test]
    fn parse_missing_access_token_is_reported() {
        let e = oauth2_parse_token_response(r#"{"token_type":"Bearer"}"#).unwrap_err();
        assert!(format!("{e}").contains("access_token"));
    }

    #[test]
    fn parse_callback_extracts_code_and_state() {
        let (code, state) =
            oauth2_parse_callback("jmail://oauth2/callback?code=4/0Aabc&state=xyz").unwrap();
        assert_eq!(code, "4/0Aabc");
        assert_eq!(state.as_deref(), Some("xyz"));
    }

    #[test]
    fn parse_callback_decodes_percent_escapes() {
        let (code, _) =
            oauth2_parse_callback("jmail://oauth2/callback?code=4%2F0A%2Bbc&state=s").unwrap();
        assert_eq!(code, "4/0A+bc");
    }

    #[test]
    fn parse_callback_surfaces_error_param() {
        let e = oauth2_parse_callback("jmail://oauth2/callback?error=access_denied").unwrap_err();
        assert!(format!("{e}").contains("access_denied"));
    }

    #[test]
    fn parse_callback_requires_code() {
        let e = oauth2_parse_callback("jmail://oauth2/callback?state=only").unwrap_err();
        assert!(format!("{e}").contains("code"));
    }
}
