//! 协议层 mock 集成测试（迷你 IMAP/SMTP fixture，cfg(test) 内构建）：
//! 登录（正确/错误/XOAUTH2）、LIST/SELECT、UID SEARCH+FETCH（字面量+ENVELOPE）、
//! 正文取回、IDLE 事件退出、APPEND、SMTP 全链发送（SIZE 拒绝/点倒置捕获）。

use crate::imap::{connect_and_login, ImapClient, ImapConfig};
use crate::smtp::{AuthMech, SmtpClient, SmtpConfig};
use crate::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_smtp, spawn_mini_smtp_with_mechs,
    LiteralFault, MiniImapConfig, MockMessage,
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

    // 旧路径在此 fixture 必须报不支持（复现 用户 反馈的缺陷面）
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

/// A 修复：`uids_since` 返回窗口内 **UID 全集**（不再只回 min）；
/// `all_uids` 返回该夹全量 UID 列表（全量窗口按 UID 集合抓取）。
#[tokio::test]
async fn uids_since_returns_full_hit_set_and_all_uids_lists_everything() {
    let today = crate::imap::imap_date_from_days(jmail_model::now_epoch_ms().div_euclid(86_400_000));
    let old = crate::imap::imap_date_from_days(jmail_model::now_epoch_ms().div_euclid(86_400_000) - 400);
    let msgs = vec![
        MockMessage::new(1, "old-1", "a@x.test", "me@local.test", "b1").with_internaldate(&old),
        MockMessage::new(2, "new-2", "a@x.test", "me@local.test", "b2").with_internaldate(&today),
        MockMessage::new(3, "old-3", "a@x.test", "me@local.test", "b3").with_internaldate(&old),
        MockMessage::new(4, "new-4", "a@x.test", "me@local.test", "b4").with_internaldate(&today),
        MockMessage::new(5, "new-5", "a@x.test", "me@local.test", "b5").with_internaldate(&today),
    ];
    let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", msgs)).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.expect("connect");
    client.login("me@local.test", "pw").await.expect("login");
    client.select("INBOX").await.expect("select");

    let set = client.uids_since("INBOX", &today).await.expect("uids_since");
    assert_eq!(set, vec![2, 4, 5], "SINCE 命中全集（非 min=2 单值）");
    assert_eq!(client.all_uids("INBOX").await.expect("all_uids"), vec![1, 2, 3, 4, 5]);
    let cmds = server.control.commands();
    assert!(cmds.iter().any(|c| c.contains("UID SEARCH SINCE")), "序列: {cmds:?}");
    assert!(cmds.iter().any(|c| c.contains("UID SEARCH ALL")), "序列: {cmds:?}");
}

/// B 修复（协议层）：服务器对某 UID 回 6xm 形态畸形 literal（声明 1077 字节
/// 却 0 字节）→ 客户端 ≤3s 内判协议错误并重置连接（不再卡满 30s）；重连后
/// 正常响应不被污染。
#[tokio::test]
async fn malformed_literal_short_timeout_and_connection_reset() {
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![
            MockMessage::new(1, "好邮件", "a@x.test", "me@local.test", "正常正文"),
            MockMessage::new(2, "畸形旧邮件", "a@x.test", "me@local.test", "畸形正文"),
        ],
    )
    .with_malformed_literal("INBOX", 2);
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.expect("connect");
    client.login("me@local.test", "pw").await.expect("login");
    client.select("INBOX").await.expect("select");

    let started = std::time::Instant::now();
    let err = client.fetch_body("INBOX", 2).await.expect_err("畸形 literal 必须报错");
    let elapsed = started.elapsed();
    assert!(matches!(err, ProtocolError::Proto(_)), "应判协议错误（非笼统超时/io）: {err:?}");
    assert!(err.to_string().contains("字面量"), "错误应点明字面量: {err}");
    assert!(
        elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(5),
        "literal 短超时应在 3s 量级（非 30s 命令超时），实际 {elapsed:?}"
    );
    assert!(client.selected.is_none(), "协议错误后必须重置连接（selected 清空）");
    let err2 = client.fetch_body("INBOX", 1).await.expect_err("重置后未重连不可继续");
    assert!(matches!(err2, ProtocolError::Proto(_)), "实际: {err2:?}");

    // 重连后正常取回（后续响应未被畸形 literal 污染）
    client.connect().await.expect("reconnect");
    client.login("me@local.test", "pw").await.expect("relogin");
    client.select("INBOX").await.expect("reselect");
    let good = client.fetch_body("INBOX", 1).await.expect("重连后取正常邮件");
    assert_eq!(String::from_utf8_lossy(&good), "正常正文");
}

/// B 修复（协议层·batch）：`UID FETCH 1,2,3 (UID BODY.PEEK[TEXT])` 中 uid2 回
/// 畸形 literal → 整批 Err（≤3s）、连接重置；畸形之后的正常记录（uid3）不会
/// 被错位解析进结果；重连后 `fetch_body_set` 能干净取回 uid1/uid3。
/// 同时断言命令确为集合式 `1,2,3`（非 `1:2` 连续区间）。
#[tokio::test]
async fn malformed_literal_in_uid_set_batch_errors_and_resets_without_poisoning() {
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![
            MockMessage::new(1, "好1", "a@x.test", "me@local.test", "正文一"),
            MockMessage::new(2, "畸形", "a@x.test", "me@local.test", "畸形正文"),
            MockMessage::new(3, "好3", "a@x.test", "me@local.test", "正文三"),
        ],
    )
    .with_malformed_literal("INBOX", 2);
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.expect("connect");
    client.login("me@local.test", "pw").await.expect("login");
    client.select("INBOX").await.expect("select");

    let started = std::time::Instant::now();
    let err = client
        .fetch_body_set("INBOX", &[1, 2, 3])
        .await
        .expect_err("批量含畸形 literal 必须整体报错（不吞后续响应）");
    assert!(matches!(err, ProtocolError::Proto(_)), "实际: {err:?}");
    assert!(err.to_string().contains("字面量"), "错误应点明字面量: {err}");
    assert!(started.elapsed() < Duration::from_secs(5), "literal 短超时 ≤3s 量级: {:?}", started.elapsed());
    assert!(client.selected.is_none(), "协议错误后连接已重置");

    let cmds = server.control.commands();
    assert!(
        cmds.iter().any(|c| c.contains("UID FETCH 1,2,3 (UID BODY.PEEK[TEXT])")),
        "必须发集合式 UID FETCH 1,2,3: {cmds:?}"
    );

    // 重连后集合抓取干净：uid1/uid3 正文正确、uid2 未混入
    client.connect().await.expect("reconnect");
    client.login("me@local.test", "pw").await.expect("relogin");
    client.select("INBOX").await.expect("reselect");
    let mut bodies = client.fetch_body_set("INBOX", &[1, 3]).await.expect("重连后集合取正文");
    bodies.sort_by_key(|(uid, _)| *uid);
    assert_eq!(bodies.len(), 2, "重连后干净结果: {bodies:?}");
    assert_eq!(String::from_utf8_lossy(&bodies[0].1), "正文一");
    assert_eq!(String::from_utf8_lossy(&bodies[1].1), "正文三");
}

// ─────────────────────────────────────────────────────────────────────────────
// P0（0.8.21）：大 literal 进度型/空闲超时回归。
// 事故：CTO@trae.email Sent/Drafts 的 28,962,727 字节大邮件在旧实现
// （整段 read_exact 包 3s timeout）下被判「字面量读取超时」，添加账号失败。
// ─────────────────────────────────────────────────────────────────────────────

/// 真实事故声明长度：28,962,727 字节。
const P0_LARGE_LITERAL: usize = 28_962_727;

/// 可校验的重复模式正文（非全 0）。
fn large_body(len: usize) -> String {
    let mut s = String::with_capacity(len + 16);
    while s.len() < len {
        s.push_str("0123456789abcdef");
    }
    s.truncate(len);
    s
}

/// 总时长预算：max(60s, n/256KiB/s) 封顶 600s（28.9MB ≈ 110s）。
#[test]
fn literal_budget_is_progress_aware_and_bounded() {
    use crate::imap::{
        literal_total_budget, LITERAL_MAX_BYTES, LITERAL_MAX_TOTAL_DURATION,
        LITERAL_MIN_TOTAL_DURATION,
    };
    assert_eq!(literal_total_budget(0), LITERAL_MIN_TOTAL_DURATION);
    let b = literal_total_budget(P0_LARGE_LITERAL);
    assert!(
        b > Duration::from_secs(100) && b < Duration::from_secs(120),
        "28.9MB 总预算应 ≈110s（旧实现只有 3s）: {b:?}"
    );
    assert_eq!(literal_total_budget(LITERAL_MAX_BYTES), LITERAL_MAX_TOTAL_DURATION);
    assert!(literal_total_budget(1 << 20) < literal_total_budget(64 << 20));
}

/// 慢速分块 28.9MB（块间 150ms，总耗时 >3s）→ 进度型空闲超时下必须收完；
/// 旧的整段 3s 超时在本用例会 FAIL。收完后同一连接仍可继续用（无残留状态）。
#[tokio::test]
async fn slow_28mb_literal_progressing_completes_beyond_3s() {
    let big = large_body(P0_LARGE_LITERAL);
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![
            MockMessage::new(1, "大附件", "a@x.test", "me@local.test", &big),
            MockMessage::new(2, "小邮件", "a@x.test", "me@local.test", "小正文"),
        ],
    )
    .with_literal_fault(
        "INBOX",
        1,
        LiteralFault::slow(1024 * 1024, Duration::from_millis(150)),
    );
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let body = client
        .fetch_body("INBOX", 1)
        .await
        .expect("28.9MB 慢速 literal 必须收完（旧 3s 整段超时会误杀）");
    let elapsed = started.elapsed();
    assert_eq!(body.len(), P0_LARGE_LITERAL);
    assert_eq!(&body[..16], b"0123456789abcdef");
    let expect_tail = &big.as_bytes()[big.len() - 16..];
    assert_eq!(&body[body.len() - 16..], expect_tail, "末尾 16 字节与源正文一致（长度非 16 倍数）");
    assert!(
        elapsed > Duration::from_secs(3),
        "本用例必须跨过旧 3s 整段超时窗口才具回归意义: {elapsed:?}"
    );
    assert!(elapsed < Duration::from_secs(30), "应在总预算内完成: {elapsed:?}");

    // 无残留状态：同一连接继续可用。
    let small = client.fetch_body("INBOX", 2).await.expect("大 literal 之后连接仍可用");
    assert_eq!(String::from_utf8_lossy(&small), "小正文");
}

/// 声明 28,962,727 字节却一字节不发 → 首字节等待 3s 空闲超时即判协议错误
/// （不挂死、不吃后续响应），连接被重置；重连后可正常取信。
#[tokio::test]
async fn declared_large_literal_never_sent_fails_in_idle_timeout_not_hang() {
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![
            MockMessage::new(1, "声明不发", "a@x.test", "me@local.test", "x"),
            MockMessage::new(2, "正常", "a@x.test", "me@local.test", "正常正文"),
        ],
    )
    .with_literal_fault("INBOX", 1, LiteralFault::stall(P0_LARGE_LITERAL, 0));
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let err = client
        .fetch_body("INBOX", 1)
        .await
        .expect_err("声明 28962727 字节但 0 字节 → 必须失败");
    let elapsed = started.elapsed();
    assert!(matches!(err, ProtocolError::Proto(_)), "应判协议错误: {err:?}");
    let msg = err.to_string();
    assert!(msg.contains("字面量读取超时"), "{msg}");
    assert!(msg.contains("28962727"), "错误须含声明长度: {msg}");
    assert!(msg.contains("已收 0 字节"), "错误须含已收字节数: {msg}");
    assert!(
        elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(6),
        "首字节等待 = 3s 空闲超时（非 30s，也不立即误报）: {elapsed:?}"
    );
    assert!(client.selected.is_none(), "读流错位 → 必须重置连接");
    let again = client.fetch_body("INBOX", 2).await.expect_err("未重连不可继续");
    assert!(matches!(again, ProtocolError::Proto(_)), "实际: {again:?}");

    // 重连后干净取回（后续响应未被污染）。
    client.connect().await.expect("reconnect");
    client.login("me@local.test", "pw").await.expect("relogin");
    client.select("INBOX").await.expect("reselect");
    let good = client.fetch_body("INBOX", 2).await.expect("重连后正常取信");
    assert_eq!(String::from_utf8_lossy(&good), "正常正文");
}

/// 慢无进展：先发 1MiB（有进展），随后停住 → 连续 3s 无新字节判超时，
/// 错误带已收字节数（证明不是整段 3s 总时限）。
#[tokio::test]
async fn stalled_after_partial_bytes_fails_on_idle_timeout() {
    let big = large_body(P0_LARGE_LITERAL);
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![MockMessage::new(1, "传一半停住", "a@x.test", "me@local.test", &big)],
    )
    .with_literal_fault("INBOX", 1, LiteralFault::stall(P0_LARGE_LITERAL, 1024 * 1024));
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let err = client.fetch_body("INBOX", 1).await.expect_err("无进展 3s 必须失败");
    let elapsed = started.elapsed();
    let msg = err.to_string();
    assert!(matches!(err, ProtocolError::Proto(_)), "实际: {err:?}");
    assert!(msg.contains("字面量读取超时"), "{msg}");
    assert!(msg.contains("已收 1048576 字节"), "须报告已收字节数: {msg}");
    assert!(msg.contains("无进展"), "{msg}");
    assert!(
        elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(6),
        "应为 3s 空闲超时: {elapsed:?}"
    );
    assert!(client.selected.is_none(), "连接已重置");
}

/// 截断/断线：声明 28,962,727 但发 1MiB 后断开 → 长度不符协议错误（快速失败），
/// 连接重置；重连后可恢复取信。
#[tokio::test]
async fn truncated_large_literal_disconnect_fails_and_recovers() {
    let big = large_body(P0_LARGE_LITERAL);
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![
            MockMessage::new(1, "传一半断线", "a@x.test", "me@local.test", &big),
            MockMessage::new(2, "正常", "a@x.test", "me@local.test", "正常正文"),
        ],
    )
    .with_literal_fault("INBOX", 1, LiteralFault::drop_after(P0_LARGE_LITERAL, 1024 * 1024));
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let err = client.fetch_body("INBOX", 1).await.expect_err("截断/断线必须失败");
    let msg = err.to_string();
    assert!(matches!(err, ProtocolError::Proto(_)), "实际: {err:?}");
    assert!(msg.contains("字面量长度不符"), "{msg}");
    assert!(msg.contains("已收 1048576 字节"), "{msg}");
    assert!(started.elapsed() < Duration::from_secs(4), "断线应快速失败: {:?}", started.elapsed());
    assert!(client.selected.is_none(), "连接已重置");

    client.connect().await.expect("reconnect");
    client.login("me@local.test", "pw").await.expect("relogin");
    client.select("INBOX").await.expect("reselect");
    let good = client.fetch_body("INBOX", 2).await.expect("重连后恢复");
    assert_eq!(String::from_utf8_lossy(&good), "正常正文");
}

/// 超大声明（> 256MB 上限）→ 立即拒绝（不分配 256MB+ 内存、不读流、不等待超时）。
#[tokio::test]
async fn oversized_literal_declaration_rejected_without_reading_or_allocating() {
    use crate::imap::LITERAL_MAX_BYTES;
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![MockMessage::new(1, "恶意超大声明", "a@x.test", "me@local.test", "tiny")],
    )
    .with_literal_fault("INBOX", 1, LiteralFault::stall(LITERAL_MAX_BYTES + 1, 0));
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let err = client.fetch_body("INBOX", 1).await.expect_err("超过上限必须拒绝");
    let msg = err.to_string();
    assert!(matches!(err, ProtocolError::Proto(_)), "实际: {err:?}");
    assert!(msg.contains("字面量过大"), "{msg}");
    assert!(msg.contains("上限"), "{msg}");
    assert!(msg.contains("268435457"), "须报告声明长度: {msg}");
    assert!(started.elapsed() < Duration::from_secs(1), "必须立即拒绝: {:?}", started.elapsed());
    assert!(client.selected.is_none(), "连接已重置");
}

/// 命令控制行读空闲超时：服务端对命令不回任何数据 → 空闲超时（测试用 300ms
/// 覆盖值）后判 Timeout、连接重置；重连后其他命令正常。
#[tokio::test]
async fn command_read_idle_timeout_resets_connection() {
    let cfg = MiniImapConfig::new("me@local.test", "pw", default_mock_messages())
        .with_silent_command("UID SEARCH ALL");
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(
        mock_cfg(&server.addr).with_line_idle_timeout(Some(Duration::from_millis(300))),
    );
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();

    let started = std::time::Instant::now();
    let err = client.all_uids("INBOX").await.expect_err("服务端静默 → 控制行空闲超时");
    let elapsed = started.elapsed();
    assert!(matches!(err, ProtocolError::Timeout(_)), "应为 Timeout: {err:?}");
    assert!(
        elapsed >= Duration::from_millis(250) && elapsed < Duration::from_secs(3),
        "空闲超时应 ≈300ms: {elapsed:?}"
    );
    assert!(client.selected.is_none(), "超时后连接已重置");

    // 重连后其他命令正常（UID SEARCH ALL 的静默注入只影响该命令）。
    client.connect().await.expect("reconnect");
    client.login("me@local.test", "pw").await.expect("relogin");
    client.select("INBOX").await.expect("reselect");
    let body = client.fetch_body("INBOX", 1).await.expect("重连后取信");
    assert!(!body.is_empty());
}

/// 复现对照（红→绿）：在**同一个**「分块 1MiB / 150ms 的 28.9MB literal」mock 夹具上，
/// 直接按旧实现写法 `timeout(3s, read_exact(n))` 读该 literal → 必在 3s 处
/// Err(Elapsed)（即线上误杀）；同一夹具用修复后的 `ImapClient` 则完整收齐。
/// 只用原始 TCP 复刻旧算法，不改生产代码，确保「旧实现会 FAIL」可执行复核。
#[tokio::test]
async fn old_whole_literal_3s_timeout_reproduces_bug_on_same_fixture() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

    let big = large_body(P0_LARGE_LITERAL);
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![MockMessage::new(1, "大附件", "a@x.test", "me@local.test", &big)],
    )
    .with_literal_fault(
        "INBOX",
        1,
        LiteralFault::slow(1024 * 1024, Duration::from_millis(150)),
    );
    let server = spawn_mini_imap(cfg).await;

    // 原始协议会话：greeting → LOGIN → SELECT → UID FETCH (BODY.PEEK[TEXT])
    let tcp = tokio::net::TcpStream::connect(server.addr).await.expect("connect raw");
    let (rd, mut wr) = tcp.into_split();
    let mut rd = tokio::io::BufReader::new(rd);
    let mut line = String::new();
    rd.read_line(&mut line).await.unwrap();
    assert!(line.starts_with("* OK"), "greeting: {line:?}");
    wr.write_all(b"A0001 LOGIN \"me@local.test\" \"pw\"\r\n").await.unwrap();
    loop {
        line.clear();
        rd.read_line(&mut line).await.unwrap();
        if line.starts_with("A0001 ") {
            assert!(line.contains(" OK"), "LOGIN: {line:?}");
            break;
        }
    }
    wr.write_all(b"A0002 SELECT \"INBOX\"\r\n").await.unwrap();
    loop {
        line.clear();
        rd.read_line(&mut line).await.unwrap();
        if line.starts_with("A0002 ") {
            assert!(line.contains(" OK"), "SELECT: {line:?}");
            break;
        }
    }
    wr.write_all(b"A0003 UID FETCH 1 (UID BODY.PEEK[TEXT])\r\n").await.unwrap();
    let declared: usize = loop {
        line.clear();
        rd.read_line(&mut line).await.unwrap();
        let t = line.trim_end();
        if let Some(brace) = t.rfind('{') {
            if t.ends_with('}') {
                let n: usize = t[brace + 1..t.len() - 1].parse().expect("declared len");
                break n;
            }
        }
    };
    assert_eq!(declared, P0_LARGE_LITERAL, "夹具声明必须是事故长度");

    // 旧实现（0.8.20）：整段 read_exact 包在 3s 超时里 → 慢速 28.9MB 必被误杀。
    let mut lit = vec![0u8; declared];
    let started = std::time::Instant::now();
    let old = tokio::time::timeout(Duration::from_secs(3), rd.read_exact(&mut lit)).await;
    let elapsed = started.elapsed();
    assert!(
        old.is_err(),
        "旧写法 timeout(3s, read_exact(28962727)) 在慢速分块夹具上必须超时（复现事故）；实际 {old:?}"
    );
    assert!(
        elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(5),
        "旧写法应在 3s 处失败: {elapsed:?}"
    );

    // 同一夹具、修复后的客户端 → 完整收齐 28.9MB（>3s）。
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();
    let body = client.fetch_body("INBOX", 1).await.expect("修复后同一夹具应成功");
    assert_eq!(body.len(), P0_LARGE_LITERAL);
}

/// 取消：慢速 28.9MB literal 读取中途置取消旗标 → ≤1 chunk（300ms 块间隔）内
/// 中断读循环，连接被丢弃（selected=None，无残留半读状态）。
#[tokio::test]
async fn cancel_interrupts_slow_literal_read_and_drops_connection() {
    let big = large_body(P0_LARGE_LITERAL);
    let cfg = MiniImapConfig::new(
        "me@local.test",
        "pw",
        vec![MockMessage::new(1, "大附件", "a@x.test", "me@local.test", &big)],
    )
    .with_literal_fault(
        "INBOX",
        1,
        LiteralFault::slow(1024 * 1024, Duration::from_millis(300)),
    );
    let server = spawn_mini_imap(cfg).await;
    let mut client = ImapClient::new(mock_cfg(&server.addr));
    client.connect().await.unwrap();
    client.login("me@local.test", "pw").await.unwrap();
    client.select("INBOX").await.unwrap();
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    client.set_cancel_flag(Some(flag.clone()));
    let handle = tokio::spawn(async move {
        let r = client.fetch_body("INBOX", 1).await;
        (r, client)
    });
    // 让读取进入慢速分块传输（完整 28.9MB 需 ~8.4s），800ms 后取消。
    tokio::time::sleep(Duration::from_millis(800)).await;
    let t0 = std::time::Instant::now();
    flag.store(true, std::sync::atomic::Ordering::Relaxed);
    let (res, client) = tokio::time::timeout(Duration::from_secs(3), handle)
        .await
        .expect("取消后必须及时返回（≤3s）")
        .unwrap();
    let after = t0.elapsed();
    let err = res.expect_err("取消后读取必须 Err");
    assert!(err.to_string().contains("取消"), "错误应点明取消: {err}");
    assert!(
        after < Duration::from_secs(2),
        "取消后应 ≤1 chunk 中断（非等完 28.9MB）: {after:?}"
    );
    assert!(client.selected.is_none(), "取消后连接已丢弃（无残留半读状态）");
}
