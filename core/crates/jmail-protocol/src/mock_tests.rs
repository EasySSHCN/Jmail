//! 协议层 mock 集成测试（迷你 IMAP/SMTP fixture，cfg(test) 内构建）：
//! 登录（正确/错误/XOAUTH2）、LIST/SELECT、UID SEARCH+FETCH（字面量+ENVELOPE）、
//! 正文取回、IDLE 事件退出、APPEND、SMTP 全链发送（SIZE 拒绝/点倒置捕获）。

use crate::imap::{connect_and_login, ImapClient, ImapConfig};
use crate::smtp::{AuthMech, SmtpClient, SmtpConfig};
use crate::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_smtp, spawn_mini_smtp_with_mechs,
    MiniImapConfig,
};
use crate::{MailProvider, ProtocolError};
use jmail_model::Security;
use std::time::Duration;

fn mock_cfg(addr: &std::net::SocketAddr) -> ImapConfig {
    ImapConfig::new(addr.ip().to_string(), addr.port(), Security::None)
}

#[tokio::test]
async fn imap_login_list_select_fetch_full_flow() {
    let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));

    let caps = client.connect().await.expect("connect+capability");
    assert!(caps.idle && caps.uidplus);

    // 错误口令 → Auth 错误
    let bad = client.login("me@local.test", "wrong").await;
    assert!(matches!(bad, Err(ProtocolError::Auth(_))), "实际: {bad:?}");

    // 正确登录
    let caps = client.login("me@local.test", "pw123").await.expect("login");
    assert!(caps.idle);

    let folders = client.list_folders().await.expect("list");
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0].name, "INBOX");
    assert_eq!(folders[1].name, "Sent Items");
    assert_eq!(folders[1].special_use, Some(jmail_model::SpecialUse::Sent));

    let sel = client.select("INBOX").await.expect("select");
    assert_eq!(sel.exists, 2);
    assert_eq!(sel.uidvalidity, 4242);
    assert_eq!(sel.uidnext, 3);
    assert_eq!(sel.highest_modseq, Some(7));

    // UID 窗口批量取（ENVELOPE + 头字面量）
    let msgs = client.fetch_uid_range("INBOX", 1, u32::MAX).await.expect("fetch range");
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].uid, 1);
    let env0 = msgs[0].envelope.as_ref().expect("envelope 0");
    assert_eq!(env0.subject.as_deref(), Some("登录确认"));
    assert_eq!(env0.from[0].email, "no-reply@example.test");
    assert_eq!(env0.message_id.as_deref(), Some("<1@mock.local>"));
    assert!(msgs[0].header.as_ref().is_some_and(|h| h.starts_with(b"From:")));
    assert_eq!(msgs[1].envelope.as_ref().unwrap().subject.as_deref(), Some("Weekly report"));

    // 正文按需补抓
    let body = client.fetch_body("INBOX", 1).await.expect("fetch body");
    assert_eq!(String::from_utf8_lossy(&body), "您的验证码是482913");

    client.logout().await.unwrap();
}

#[tokio::test]
async fn imap_xoauth2_login_and_append() {
    let server = spawn_mini_imap(MiniImapConfig::new("g@gmail.test", "ignored", vec![])).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    let caps = client.login_xoauth2("g@gmail.test", "tok-good").await.expect("xoauth2 login");
    assert!(caps.uidplus);

    // 错误 token → Auth
    client.logout().await.unwrap();
    let mut client2 = ImapClient::new(mock_cfg(&server.addr));
    client2.connect().await.unwrap();
    let bad = client2.login_xoauth2("g@gmail.test", "tok-bad").await;
    assert!(matches!(bad, Err(ProtocolError::Auth(_))), "实际: {bad:?}");

    // APPEND（Sent 副本）：client 在 logout 后重连重登（模拟真实副本通道独立会话）
    let mut client3 = ImapClient::new(mock_cfg(&server.addr));
    client3.connect().await.unwrap();
    client3.login("g@gmail.test", "ignored").await.unwrap();
    client3.select("INBOX").await.unwrap();
    let mime = b"From: g@gmail.test\r\nTo: x@y.test\r\nSubject: sent\r\n\r\nhi\r\n";
    let uid = client3.append("Sent Items", mime, "\\Seen").await.expect("append");
    assert!(uid > 0, "APPENDUID 应回填 uid");
}

#[tokio::test]
async fn idle_receives_event_and_exits_cleanly() {
    let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
    let (mut client, _) = connect_and_login(mock_cfg(&server.addr), "me@local.test", "pw")
        .await
        .expect("connect_and_login");
    client.select("INBOX").await.unwrap();

    let handle =
        tokio::spawn(async move { client.idle_once("INBOX", Duration::from_secs(10)).await });
    // 给 IDLE 进入等待态留时间，然后推事件
    tokio::time::sleep(Duration::from_millis(200)).await;
    server.control.notify_exists(3);
    let ev = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("idle 等待超时")
        .expect("task join")
        .expect("idle_once");
    assert_eq!(ev, crate::IdleEvent::Exists(3));
}

#[tokio::test]
async fn idle_quiet_when_no_event() {
    let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
    let (mut client, _) = connect_and_login(mock_cfg(&server.addr), "me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();
    // 无事件 → 300ms 后 Quiet 收尾
    let ev = client.idle_once("INBOX", Duration::from_millis(300)).await.expect("idle quiet");
    assert_eq!(ev, crate::IdleEvent::Quiet);
}

#[tokio::test]
async fn smtp_send_full_flow_with_size_probe() {
    let server = spawn_mini_smtp(Some(1024), Some(("me@local.test".into(), "pw".into()))).await;
    let mut c = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    let caps = c.connect().await.expect("smtp connect+ehlo");
    assert_eq!(caps.size_max, Some(1024));
    assert!(caps.auth_plain(), "PLAIN-only fixture 应宣告 PLAIN");

    // 错误口令
    let bad = c.auth_plain("me@local.test", "wrong").await;
    assert!(matches!(bad, Err(ProtocolError::Auth(_))));

    c.auth_plain("me@local.test", "pw").await.expect("auth");

    // SIZE 超限 → 本地直接拒绝（07 §11）
    let oversize = vec![b'x'; 2048];
    let err = c
        .send("me@local.test", &["to@x.test".to_string()], &oversize)
        .await
        .err()
        .expect("超限必须报错");
    assert!(matches!(err, ProtocolError::Limit(_)), "实际: {err:?}");

    // 正常发送（含点倒置行）
    let mime = "From: me@local.test\r\nTo: to@x.test\r\nSubject: 发送测试\r\n\r\n.dot line\r\nnormal\r\n";
    let reply = c
        .send("me@local.test", &["to@x.test".to_string()], mime.as_bytes())
        .await
        .expect("send");
    assert!(reply.contains("queued as MOCK123"), "reply: {reply}");
    c.quit().await.unwrap();

    let received = server.received.lock().unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].from, "me@local.test");
    assert_eq!(received[0].rcpts, vec!["to@x.test".to_string()]);
    assert!(
        received[0].data.contains("\r\n.dot line\r\n"),
        "点倒置应在服务端还原: {:?}",
        received[0].data
    );
}

/// R-20261203-005 场景 1：QQ 式仅 LOGIN —— `auth()` 协商出 LOGIN 并走完整状态机。
#[tokio::test]
async fn smtp_auth_login_only_qq_style_full_sequence() {
    use base64::Engine as _;
    let server = spawn_mini_smtp_with_mechs(
        None,
        Some(("me@qq.test".into(), "authcode".into())),
        &["LOGIN"],
    )
    .await;
    let mut c = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    let caps = c.connect().await.expect("connect");
    assert_eq!(caps.auth_mechs, vec![AuthMech::Login], "fixture 仅 LOGIN");
    assert!(!caps.auth_plain(), "PLAIN 未宣告（QQ 现状还原）");

    // 旧路径在此 fixture 必须报不支持（复现 YG 反馈的缺陷面）
    let legacy = c.auth_plain("me@qq.test", "authcode").await;
    assert!(matches!(legacy, Err(ProtocolError::Auth(_))), "实际: {legacy:?}");

    // 协商入口走 LOGIN 全序列：AUTH LOGIN → b64(user) → b64(pass) → 235
    c.auth("me@qq.test", "authcode").await.expect("auth LOGIN");

    // 错误授权码：每步非预期码 → Auth 错误且带服务器原文（535 行文本）
    let mut bad = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    bad.connect().await.unwrap();
    let err = bad.auth("me@qq.test", "wrong").await.unwrap_err();
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    assert!(err.to_string().contains("535"), "错误须含服务器原文: {err}");

    // 断言 AUTH LOGIN 全序列（过滤 EHLO 噪音）
    let cmds = server.commands();
    let want_user = base64::engine::general_purpose::STANDARD.encode("me@qq.test");
    let want_pass = base64::engine::general_purpose::STANDARD.encode("authcode");
    let wrong_pass = base64::engine::general_purpose::STANDARD.encode("wrong");
    assert!(cmds.iter().any(|l| l.eq_ignore_ascii_case("AUTH LOGIN")), "序列: {cmds:?}");
    assert!(cmds.contains(&want_user), "完整邮箱 base64 应按行发送: {cmds:?}");
    assert!(cmds.contains(&want_pass) && cmds.contains(&wrong_pass), "授权码 base64 应按行发送");
    // 两条会话各自恰好一次 334 交互由客户端状态机保证（235 收到后不再发）
}

/// R-20261203-005 场景 2：仅 PLAIN —— `auth()` 协商保持原 PLAIN 路径（RFC 4616 构造不变）。
#[tokio::test]
async fn smtp_auth_plain_only_keeps_plain_path() {
    use base64::Engine as _;
    let server = spawn_mini_smtp_with_mechs(
        None,
        Some(("me@local.test".into(), "pw".into())),
        &["PLAIN"],
    )
    .await;
    let mut c = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    c.connect().await.unwrap();
    assert_eq!(c.caps.auth_mechs, vec![AuthMech::Plain]);
    // 协商入口在 PLAIN-only 服务器应选择 PLAIN（不是 LOGIN）
    c.auth("me@local.test", "pw").await.expect("auth plain via negotiate");
    let cmds = server.commands();
    let want = format!(
        "AUTH PLAIN {}",
        base64::engine::general_purpose::STANDARD.encode("\x00me@local.test\x00pw")
    );
    assert!(
        cmds.iter().any(|l| *l == want),
        "RFC 4616 单行构造必须保持: {cmds:?}"
    );
    assert!(!cmds.iter().any(|l| l.eq_ignore_ascii_case("AUTH LOGIN")), "PLAIN-only 不应发 LOGIN");
}

/// R-20261203-005 场景 3：服务器未宣告任何 AUTH 扩展 → 结构化错误（含 EHLO 扩展清单）。
#[tokio::test]
async fn smtp_auth_none_declared_structured_error() {
    let server = spawn_mini_smtp_with_mechs(None, None, &[]).await;
    let mut c = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    let caps = c.connect().await.unwrap();
    assert!(caps.auth_mechs.is_empty(), "无 AUTH 行 fixture");
    let err = c.auth("me@local.test", "pw").await.unwrap_err();
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    let msg = err.to_string();
    assert!(msg.contains("服务器未宣告 AUTH 机制"), "{msg}");
    assert!(msg.contains("8BITMIME") && msg.contains("SMTPUTF8"), "错误须带 EHLO 扩展清单: {msg}");
}

/// R-20261203-005 机制选择：双机制并存时 LOGIN 优先于 PLAIN。
#[tokio::test]
async fn smtp_auth_login_preferred_over_plain_when_both() {
    let server = spawn_mini_smtp_with_mechs(
        None,
        Some(("me@local.test".into(), "pw".into())),
        &["PLAIN", "LOGIN"],
    )
    .await;
    let mut c = SmtpClient::new(SmtpConfig::new(server.addr.ip().to_string(), server.addr.port(), Security::None));
    c.connect().await.unwrap();
    c.auth("me@local.test", "pw").await.expect("auth negotiate");
    let cmds = server.commands();
    assert!(
        cmds.iter().any(|l| l.eq_ignore_ascii_case("AUTH LOGIN")),
        "并存时 LOGIN 优先: {cmds:?}"
    );
    assert!(
        !cmds.iter().any(|l| l.starts_with("AUTH PLAIN")),
        "选择了 LOGIN 就不应再发 PLAIN: {cmds:?}"
    );
}

/// R-20261211-021：XOAUTH2-only 服务器 → 协商到 XOAUTH2 并真发（不再是「分支预留」）。
/// 载荷逐字节校验 + 成功/失败两态（失败走 RFC 7628 §3.2.3 的 334 → 空行 → 535 序列）。
#[tokio::test]
async fn smtp_auth_xoauth2_success_and_failure() {
    use base64::Engine as _;
    let server = spawn_mini_smtp_with_mechs(
        None,
        Some(("g@gmail.test".into(), "tok-good".into())),
        &["XOAUTH2"],
    )
    .await;
    let mut c = SmtpClient::new(SmtpConfig::new(
        server.addr.ip().to_string(),
        server.addr.port(),
        Security::None,
    ));
    c.connect().await.unwrap();

    // 成功：AUTH XOAUTH2 <b64> 单行 initial response，235
    c.auth("g@gmail.test", "tok-good").await.expect("xoauth2 认证成功");
    let cmds = server.commands();
    let auth_line = cmds
        .iter()
        .find(|l| l.to_ascii_uppercase().starts_with("AUTH XOAUTH2 "))
        .expect("必须发出 AUTH XOAUTH2 带 initial response");
    let b64 = auth_line.split_whitespace().nth(2).expect("载荷");
    assert_eq!(
        base64::engine::general_purpose::STANDARD.decode(b64).unwrap(),
        b"user=g@gmail.test\x01auth=Bearer tok-good\x01\x01",
        "XOAUTH2 载荷须逐字节符合 RFC 7628 §3.2 / 07 §6.1"
    );

    // 失败：535 上浮 Auth，且 token 不得出现在错误文案（07 §6）
    let mut c2 = SmtpClient::new(SmtpConfig::new(
        server.addr.ip().to_string(),
        server.addr.port(),
        Security::None,
    ));
    c2.connect().await.unwrap();
    let err = c2.auth("g@gmail.test", "tok-bad").await.expect_err("错 token 必须失败");
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    let msg = err.to_string();
    assert!(msg.contains("535"), "须携带服务器最终失败码原文: {msg}");
    assert!(!msg.contains("tok-bad"), "access token 不得进错误文案: {msg}");
}

/// R-20261216-004：LIST fixture 10 夹——INBOX（无属性）+ 4 个 INBOX.* 自定义夹
/// + 5 个标准夹（带 LIST 属性）→ list_folders 返回 10 条且 special_use 正确；
/// INBOX.* 四条均为 None（不得前缀误判为 Inbox），INBOX 按名称精确回退为 Inbox。
#[tokio::test]
async fn r004_list_folders_ten_with_special_use_fallback() {
    let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
    cfg.list_lines = Some(vec![
        r#"* LIST (\HasNoChildren) "/" "INBOX""#.to_string(),
        r#"* LIST (\HasNoChildren) "/" "INBOX.npm""#.to_string(),
        r#"* LIST (\HasNoChildren) "/" "INBOX.GitHub""#.to_string(),
        r#"* LIST (\HasNoChildren) "/" "INBOX.&kBp35Q-""#.to_string(),
        r#"* LIST (\HasNoChildren) "/" "INBOX.&YqWIaA-""#.to_string(),
        r#"* LIST (\Sent \HasNoChildren) "/" "Sent Messages""#.to_string(),
        r#"* LIST (\Drafts \HasNoChildren) "/" "Drafts""#.to_string(),
        r#"* LIST (\Trash \HasNoChildren) "/" "Deleted Messages""#.to_string(),
        r#"* LIST (\Junk \HasNoChildren) "/" "Junk""#.to_string(),
        r#"* LIST (\Archive \HasNoChildren) "/" "Archive""#.to_string(),
    ]);
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.expect("connect");
    client.login("me@local.test", "pw").await.expect("login");
    let folders = client.list_folders().await.expect("list");
    assert_eq!(folders.len(), 10, "10 条全量返回: {folders:?}");

    let su = |name: &str| {
        folders
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("缺文件夹 {name}"))
            .special_use
    };
    use jmail_model::SpecialUse as SU;
    assert_eq!(su("INBOX"), Some(SU::Inbox), "无属性 INBOX 按名称精确回退");
    for custom in [
        "INBOX.npm",
        "INBOX.GitHub",
        "INBOX.&kBp35Q-",
        "INBOX.&YqWIaA-",
    ] {
        assert_eq!(su(custom), None, "INBOX.* 自定义夹不得当标准夹: {custom}");
    }
    assert_eq!(su("Sent Messages"), Some(SU::Sent));
    assert_eq!(su("Drafts"), Some(SU::Drafts));
    assert_eq!(su("Deleted Messages"), Some(SU::Trash));
    assert_eq!(su("Junk"), Some(SU::Junk));
    assert_eq!(su("Archive"), Some(SU::Archive));

    // INBOX.* 含 mUTF-7 编码名仍原样保留 wire remote_name（协议命令用）
    assert!(folders.iter().any(|f| f.name == "INBOX.&kBp35Q-"));
}

/// R-20261216-004：SELECT 中途对端断开 → 协议层归为 ConnectionClosed（EOF），
/// 不再是含糊的泛化 io 文案。
#[tokio::test]
async fn r004_select_eof_is_connection_closed() {
    let cfg = MiniImapConfig::new("me@local.test", "pw", default_mock_messages());
    cfg.select_drop.lock().expect("lock").insert("INBOX".to_string());
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.expect("connect");
    client.login("me@local.test", "pw").await.expect("login");
    let err = client.select("INBOX").await.expect_err("SELECT 应因断线失败");
    assert!(
        matches!(err, ProtocolError::ConnectionClosed(_)),
        "应先分类为 ConnectionClosed，实际: {err:?}"
    );
}
