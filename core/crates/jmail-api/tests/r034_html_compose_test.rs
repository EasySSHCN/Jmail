//! R-034（HTML 撰写）端到端集成测试。
//!
//! 覆盖点（对齐 `docs/audit-android-m2.md` P0-3「HTML 撰写」D 档）：
//! 1. `ComposeInput.body_html = Some(..)` → **SMTP 实际收到的 DATA 是
//!    `multipart/alternative`**，且同时含 `Content-Type: text/plain`（兜底）与
//!    `Content-Type: text/html`（富文本）两个部件，两部件正文分别是
//!    `body_text` / `body_html` 的 base64 编码（传输编码 base64，RFC 2045）。
//! 2. `body_html = None` → **纯文本回归**：DATA 里没有 `multipart/alternative`，
//!    仍是单部件 `text/plain`（既有发送字节口径零变化）。
//! 3. 草稿：`save_draft` 带 HTML → `list_drafts().body_html` 读回同一内容；
//!    `update_draft` 改回纯文本（body_html=None）→ `body_html` 清空（不残留旧 HTML）。
//!
//! 断言口径 = mock SMTP 捕获的真实 wire 字节（`MiniSmtp.received`），不读中间结构体。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, spawn_mini_smtp, MiniImapConfig};

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_r034_html_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(imap_port: u16, smtp_port: u16) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("HTML 撰写测试".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(imap_port as i64),
        imap_security: Some(Security::None),
        smtp_host: Some("127.0.0.1".into()),
        smtp_port: Some(smtp_port as i64),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

/// 传输编码 base64（标准表，无折行版本——wire 上是 76 列折行，去 CRLF 后比对）。
fn b64(data: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(data.as_bytes())
}

/// 从捕获的 DATA 里取最后一个部件正文的连续 base64 串（去掉 wire 折行 CRLF）。
fn unwrap_b64(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn r034_html_body_sends_multipart_alternative() {
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test",
        "pw123",
        default_mock_messages(),
    ))
    .await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("send");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");

    let plain = "纯文本兜底正文 line1";
    let html = "<p><b>粗体</b> HTML 正文</p>";
    let receipt = core
        .send_mail(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["to@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("HTML 撰写".into()),
            body_text: plain.into(),
            body_html: Some(html.into()),
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("send_mail");
    assert_eq!(receipt.state, "sent", "detail: {}", receipt.detail);

    // ── 断言真实 wire 字节：multipart/alternative + 两个部件 ──
    let data = {
        let got = smtp.received.lock().expect("smtp received lock");
        assert_eq!(got.len(), 1, "mock SMTP 应收到 1 封");
        got[0].data.clone()
    };
    assert!(
        data.contains("multipart/alternative"),
        "DATA 应为 multipart/alternative：\n{data}"
    );
    assert!(
        data.contains("Content-Type: text/plain; charset=utf-8"),
        "缺 text/plain 兜底部件：\n{data}"
    );
    assert!(
        data.contains("Content-Type: text/html; charset=utf-8"),
        "缺 text/html 部件：\n{data}"
    );
    // 两部件正文 = base64(body_text) / base64(body_html)
    let wire = unwrap_b64(&data);
    assert!(
        wire.contains(&b64(plain)),
        "text/plain 部件正文应为 body_text 的 base64：\n{data}"
    );
    assert!(
        wire.contains(&b64(html)),
        "text/html 部件正文应为 body_html 的 base64：\n{data}"
    );
    // 顶层信封头仍在（Subject 走 RFC 2047 编码，To 明文）
    assert!(data.contains("To: to@x.test"), "缺 To 头：\n{data}");
    assert!(data.contains("MIME-Version: 1.0"), "缺 MIME-Version 头：\n{data}");
}

#[tokio::test(flavor = "multi_thread")]
async fn r034_plain_body_still_single_part() {
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test",
        "pw123",
        default_mock_messages(),
    ))
    .await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("plain");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");

    let receipt = core
        .send_mail(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["plain@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("纯文本回归".into()),
            body_text: "只有纯文本".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("send_mail");
    assert_eq!(receipt.state, "sent", "detail: {}", receipt.detail);

    let data = {
        let got = smtp.received.lock().expect("smtp received lock");
        got[0].data.clone()
    };
    assert!(
        !data.contains("multipart/alternative"),
        "body_html=None 不应产出 multipart/alternative（纯文本字节口径不变）：\n{data}"
    );
    assert!(
        !data.contains("Content-Type: text/html"),
        "body_html=None 不应有 text/html 部件：\n{data}"
    );
    assert!(
        data.contains("Content-Type: text/plain; charset=utf-8"),
        "应为单部件 text/plain：\n{data}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn r034_draft_keeps_html_and_clears_on_plain_switch() {
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test",
        "pw123",
        default_mock_messages(),
    ))
    .await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("draft");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");

    let html = "<p>草稿 HTML <i>斜体</i></p>";
    let draft_id = core
        .save_draft(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["d@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("HTML 草稿".into()),
            body_text: "草稿 HTML 斜体".into(),
            body_html: Some(html.into()),
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("save_draft");
    assert!(draft_id > 0);

    let drafts = core.list_drafts(account_id).await.expect("list_drafts");
    assert_eq!(drafts.len(), 1, "一份草稿");
    assert_eq!(drafts[0].body_html.as_deref(), Some(html), "HTML 正文随草稿持久化");
    assert_eq!(drafts[0].body_text, "草稿 HTML 斜体");

    // 切回纯文本（body_html=None）→ 旧 HTML 必须清空（否则重开草稿又变回 HTML 模式）
    core.update_draft(
        draft_id,
        ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["d@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("改后纯文本".into()),
            body_text: "改后纯文本正文".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        },
    )
    .await
    .expect("update_draft");

    let after = core.list_drafts(account_id).await.expect("list_drafts after update");
    assert_eq!(after.len(), 1, "update 不新增行");
    assert_eq!(after[0].body_text, "改后纯文本正文");
    assert!(after[0].body_html.is_none(), "切回纯文本后 HTML 引用应清空");
}
