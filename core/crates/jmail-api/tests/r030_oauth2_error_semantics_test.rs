//! R-20261211-030：OAuth2 未完成授权时的**明确错误**语义（真机判据⑤的代码级证据）。
//!
//! 背景：v0.8.0 把 OAuth2 档收窄隐藏（R-025），R-026 放开档位后必须保证「选了但没走
//! 授权」不是静默失败或含糊的服务器认证失败，而是明确告知缺 access token / CLIENT_ID。
//!
//! 说明：本测试只覆盖「错误语义」这一层；真实 OAuth 授权流（code→token）需外部
//! CLIENT_ID，属外部条件（见 docs/v081-external-prerequisites.md №1）。

use jmail_api::{AccountConfig, JmailCore};

fn tmp(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!(
        "jmail-r030-{tag}-{}-{}",
        std::process::id(),
        jmail_model::now_epoch_ms()
    ));
    std::fs::create_dir_all(&d).unwrap();
    let db = d.join("jmail.db");
    (d.clone(), db)
}

/// 选 OAuth2 档、凭据为空 → `sync_account` 必须报「尚未完成授权/缺少 access token」。
#[tokio::test]
async fn oauth2_account_without_token_reports_clear_error() {
    let (dir, db) = tmp("oauth");
    let core = JmailCore::new(
        db.to_string_lossy().into_owned(),
        dir.to_string_lossy().into_owned(),
        Some("pw".into()),
    )
    .expect("new core");

    // 模拟「选了 OAuth2 档但没走授权」：凭据为空串
    let cfg = AccountConfig {
        provider: jmail_model::Provider::Imap,
        auth_type: jmail_model::AuthType::OAuth2,
        email: "oauth@example.com".into(),
        display_name: None,
        color: None,
        imap_host: Some("imap.gmail.com".into()),
        imap_port: Some(993),
        imap_security: Some(jmail_model::Security::Tls),
        smtp_host: Some("smtp.gmail.com".into()),
        smtp_port: Some(465),
        smtp_security: Some(jmail_model::Security::Tls),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    };
    // R-20261211-033：现在在 **add_account 阶段**即拒绝（不再等到 sync 才炸）
    let err = core
        .add_account(cfg, String::new())
        .await
        .expect_err("未授权 OAuth2 账户必须在 add_account 阶段被拒绝");
    let msg = format!("{err:?}");
    assert!(
        msg.contains("授权") || msg.contains("access token") || msg.contains("令牌"),
        "错误文案应明确指向「未完成授权/缺访问令牌」，实际: {msg}"
    );
    assert!(
        msg.contains("CLIENT_ID") || msg.contains("授权登录"),
        "错误文案应提示 CLIENT_ID/授权流程，实际: {msg}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// R-20261211-033 正向：授权流写入的 token（带 `oauth2:` 前缀）应被 add_account 接受。
#[tokio::test]
async fn oauth2_account_with_authorized_token_is_accepted() {
    let (dir, db) = tmp("oauth-ok");
    let core = JmailCore::new(
        db.to_string_lossy().into_owned(),
        dir.to_string_lossy().into_owned(),
        Some("pw".into()),
    )
    .expect("new core");

    let cfg = AccountConfig {
        provider: jmail_model::Provider::Imap,
        auth_type: jmail_model::AuthType::OAuth2,
        email: "oauth-ok@example.com".into(),
        display_name: None,
        color: None,
        imap_host: Some("imap.example.invalid".into()),
        imap_port: Some(993),
        imap_security: Some(jmail_model::Security::Tls),
        smtp_host: Some("smtp.example.invalid".into()),
        smtp_port: Some(465),
        smtp_security: Some(jmail_model::Security::Tls),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    };
    // 授权流写入的形态：oauth2:<token>
    let id = core
        .add_account(cfg, "oauth2:ya29.fake-access-token".into())
        .await
        .expect("带 oauth2: 前缀的 token 应被接受");
    assert!(id > 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// POP3 + OAuth2 组合在同一语义下也应给明确错误（不是「缺 imap_host」）。
#[tokio::test]
async fn pop3_oauth2_without_token_reports_clear_error() {
    let (dir, db) = tmp("pop3oauth");
    let core = JmailCore::new(
        db.to_string_lossy().into_owned(),
        dir.to_string_lossy().into_owned(),
        Some("pw".into()),
    )
    .expect("new core");

    let cfg = AccountConfig {
        provider: jmail_model::Provider::Pop3,
        auth_type: jmail_model::AuthType::OAuth2,
        email: "pop3oauth@example.com".into(),
        display_name: None,
        color: None,
        imap_host: None,
        imap_port: None,
        imap_security: None,
        smtp_host: None,
        smtp_port: None,
        smtp_security: None,
        pop3_host: Some("pop3.example.com".into()),
        pop3_port: Some(995),
        pop3_security: Some(jmail_model::Security::Tls),
        sync_window_days: 90,
    };
    // POP3+OAuth2 同样在 add_account 阶段拒绝
    let err = core
        .add_account(cfg, String::new())
        .await
        .expect_err("POP3+OAuth2 未授权也必须在 add_account 阶段被拒绝");
    let msg = format!("{err:?}");
    assert!(
        !msg.contains("imap_host"),
        "不应再出现「缺 imap_host」（那是 R-025 收窄前的错误语义），实际: {msg}"
    );
    assert!(msg.contains("授权") || msg.contains("access token"), "实际: {msg}");

    let _ = std::fs::remove_dir_all(&dir);
}
