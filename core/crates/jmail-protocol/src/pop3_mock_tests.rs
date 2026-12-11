//! POP3 协议层 mock 单测（R-20261211-021 / docs/07 §4）。
//!
//! 覆盖：登录成功/失败、STAT/LIST/UIDL、RETR 取字节、dot-stuffing 反转义、
//! TOP n 0 头占位、STLS 升级路径（**协议文本级验证**——mock 不做真 TLS 握手，
//! 见每个用例注释）、AUTH XOAUTH2 载荷逐字节、以及纯函数（状态行分类/头解析/
//! 日期窗口/UIDL→uid/地址解析）。
//!
//! 全部走本地回环 TCP（禁联网；不得真连任何外部邮件服务器）。

use crate::pop3::{
    classify_status_line, envelope_from_headers, header_date_days, header_get, message_from_raw,
    parse_address_list, parse_headers, rfc5322_date_to_days, split_header_body, strip_crlf,
    uid_from_uidl, uidl_diff, Pop3Client, Pop3Config, Pop3Line, POP3_UIDVALIDITY,
};
use crate::testmock::{spawn_mini_pop3, MiniPop3Config, MiniPop3Message};
use crate::{MailProvider, ProtocolError};
use jmail_model::Security;
use std::time::Duration;

fn cfg(addr: &std::net::SocketAddr) -> Pop3Config {
    Pop3Config::new(addr.ip().to_string(), addr.port(), Security::None)
}

fn three_messages() -> Vec<MiniPop3Message> {
    vec![
        MiniPop3Message::new(
            "UID-A",
            "登录确认",
            "no-reply@example.test",
            "me@local.test",
            "Thu, 10 Dec 2026 09:00:00 +0800",
            "您的验证码是482913",
        ),
        MiniPop3Message::new(
            "UID-B",
            "Weekly report",
            "boss@example.test",
            "me@local.test",
            "Fri, 11 Dec 2026 10:30:00 +0800",
            "hello body",
        ),
        MiniPop3Message::new(
            "UID-C",
            "Dot stuffing",
            "dots@example.test",
            "me@local.test",
            "Sat, 12 Dec 2026 11:45:00 -0500",
            "line1",
        ),
    ]
}

#[tokio::test]
async fn pop3_login_stat_list_uidl_flow() {
    let server = spawn_mini_pop3(MiniPop3Config::new("me@local.test", "pw123", three_messages())).await;
    let mut c = Pop3Client::new(cfg(&server.addr));
    let caps = c.connect().await.expect("connect + CAPA");
    assert!(caps.iter().any(|x| x == "UIDL"), "CAPA 应含 UIDL: {caps:?}");
    assert!(!c.has_cap("STLS"), "该 fixture 未宣告 STLS");

    // 正确登录
    c.login("me@local.test", "pw123").await.expect("USER/PASS 成功");
    assert!(c.authed);

    let total: u64 = three_messages().iter().map(|m| m.size()).sum();
    let (count, bytes) = c.stat().await.expect("STAT");
    assert_eq!(count, 3);
    assert_eq!(bytes, total);

    let list = c.list().await.expect("LIST");
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].0, 1);
    assert_eq!(list[0].1, three_messages()[0].size());
    assert_eq!(c.list_one(2).await.unwrap(), three_messages()[1].size());

    let uidl = c.uidl().await.expect("UIDL");
    assert_eq!(
        uidl,
        vec![
            (1, "UID-A".to_string()),
            (2, "UID-B".to_string()),
            (3, "UID-C".to_string())
        ]
    );
    assert_eq!(c.uidl_one(3).await.unwrap(), "UID-C");

    c.quit().await.expect("QUIT");
    assert!(!c.authed, "QUIT 后会话结束");
    // 线上命令顺序回归
    let cmds = server.commands();
    assert_eq!(cmds[0], "CAPA");
    assert!(cmds.iter().any(|l| l == "USER me@local.test"), "{cmds:?}");
    assert!(cmds.iter().any(|l| l == "PASS pw123"), "{cmds:?}");
    assert_eq!(cmds.last().map(|s| s.as_str()), Some("QUIT"));
}

#[tokio::test]
async fn pop3_login_failures_map_to_auth() {
    let server = spawn_mini_pop3(MiniPop3Config::new("me@local.test", "pw123", three_messages())).await;

    // 用户名错 → USER -ERR → Auth
    let mut c = Pop3Client::new(cfg(&server.addr));
    c.connect().await.unwrap();
    let err = c.user("nobody@local.test").await.expect_err("错用户必须失败");
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    assert!(err.to_string().contains("no such user"), "须带服务器原文: {err}");

    // 口令错 → PASS -ERR → Auth（不得把口令回显进错误文案）
    let mut c = Pop3Client::new(cfg(&server.addr));
    c.connect().await.unwrap();
    let err = c.login("me@local.test", "wrong-pw").await.expect_err("错口令必须失败");
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    assert!(err.to_string().contains("invalid credentials"), "{err}");
    assert!(!err.to_string().contains("wrong-pw"), "口令不得进错误文案: {err}");
}

#[tokio::test]
async fn pop3_retr_bytes_exact_and_dot_unstuffing() {
    // 正文里含「以点开头的行」与「单独一个点」——服务器必须 dot-stuff，
    // 客户端必须逐字节还原，否则正文会多出点号或被截断。
    let raw = "From: dots@example.test\r\n\
               To: me@local.test\r\n\
               Subject: dotted\r\n\
               Date: Sat, 12 Dec 2026 11:45:00 +0000\r\n\
               Message-ID: <dot@mock.local>\r\n\
               \r\n\
               line1\r\n\
               .\r\n\
               ..two dots\r\n\
               .starts with dot\r\n\
               tail\r\n";
    let msg = MiniPop3Message::with_raw("UID-DOT", raw.as_bytes().to_vec());
    let server = spawn_mini_pop3(MiniPop3Config::new("u", "p", vec![msg])).await;
    let mut c = Pop3Client::new(cfg(&server.addr));
    c.connect().await.unwrap();
    c.login("u", "p").await.unwrap();

    let got = c.retr(1).await.expect("RETR");
    assert_eq!(
        String::from_utf8_lossy(&got),
        raw,
        "RETR 必须逐字节还原（dot-stuffing 反转义 / 不得吞行）"
    );

    // 头/体切分与 ENVELOPE 投影用到同一份字节
    let fm = message_from_raw(&got, 1);
    let body = fm.body.as_deref().unwrap();
    assert!(String::from_utf8_lossy(body).contains("\n.\r\n"), "正文里的单点行必须保留");
    assert_eq!(fm.envelope.as_ref().unwrap().message_id.as_deref(), Some("<dot@mock.local>"));
}

#[tokio::test]
async fn pop3_top_zero_returns_header_only() {
    let server = spawn_mini_pop3(MiniPop3Config::new("u", "p", three_messages())).await;
    let mut c = Pop3Client::new(cfg(&server.addr));
    c.connect().await.unwrap();
    c.login("u", "p").await.unwrap();

    let head = c.top(1, 0).await.expect("TOP 1 0");
    let text = String::from_utf8_lossy(&head);
    assert!(text.contains("Subject: 登录确认") || text.contains("Subject:"), "{text}");
    assert!(text.contains("Message-ID: <UID-A@mock.local>"), "{text}");
    assert!(!text.contains("482913"), "TOP 0 不得带正文: {text}");
    // 头解析 → Message-ID / Date 可用（同步链预检与窗口裁剪的输入）
    let headers = parse_headers(&head);
    assert_eq!(header_get(&headers, "message-id"), Some("<UID-A@mock.local>"));
    assert_eq!(header_date_days(&headers), rfc5322_date_to_days("Thu, 10 Dec 2026 09:00:00 +0800"));
}

#[tokio::test]
async fn pop3_auth_xoauth2_payload_bytes() {
    let server = spawn_mini_pop3(
        MiniPop3Config::new("g@gmail.test", "unused", three_messages()).with_token("tok-good"),
    )
    .await;
    let mut c = Pop3Client::new(cfg(&server.addr));
    c.connect().await.unwrap();
    c.auth_xoauth2("g@gmail.test", "tok-good").await.expect("XOAUTH2 成功");

    let payloads = server.auth_payloads();
    assert_eq!(
        payloads,
        vec!["user=g@gmail.test\x01auth=Bearer tok-good\x01\x01".to_string()],
        "载荷须逐字节符合 RFC 5034 / 07 §6.1"
    );
    assert!(server.commands().iter().any(|l| l == "AUTH XOAUTH2"));

    // 错 token → Auth，且 token 不出现在错误文案里
    let mut c2 = Pop3Client::new(cfg(&server.addr));
    c2.connect().await.unwrap();
    let err = c2.auth_xoauth2("g@gmail.test", "tok-bad").await.expect_err("错 token 必须失败");
    assert!(matches!(err, ProtocolError::Auth(_)), "实际: {err:?}");
    assert!(!err.to_string().contains("tok-bad"), "token 不得进错误文案: {err}");
}

// ── STLS 升级路径（协议文本级验证）────────────────────────────────────────
//
// 说明：mock **不做真 TLS 握手**（无证书/无私钥装配）。`stls_ok=true` 时它回应
// `+OK begin TLS negotiation` 后立即关闭连接——客户端会照常在该点发起 rustls
// 握手并失败。因此本组用例验证的是：
//   ① 升级发生在「问候 → CAPA 断言 STLS → STLS 命令 → +OK」之后（命令序列断言）；
//   ② 客户端确实尝试了 TLS（错误为 Tls/Io），而不是把明文会话继续用下去；
//   ③ 服务器不宣告 STLS / 拒绝 STLS 时，客户端在握手前就中止（不降级明文）。
// 真实 TLS 链路由 `jmail-crypto::tls` 的单测与真机验收覆盖（D-16 / 07 §8）。

#[tokio::test]
async fn pop3_stls_advertised_upgrades_then_tls_handshake_attempted() {
    let server = spawn_mini_pop3(
        MiniPop3Config::new("u", "p", three_messages()).with_stls(true, true),
    )
    .await;
    let mut c = Pop3Client::new(Pop3Config::new(
        server.addr.ip().to_string(),
        server.addr.port(),
        Security::Starttls,
    ));
    let err = c.connect().await.expect_err("mock 关闭连接 → 真握手必失败");
    assert!(
        matches!(err, ProtocolError::Tls(_) | ProtocolError::Io(_)),
        "必须在 STLS 之后尝试 TLS（而非继续明文）: {err:?}"
    );
    let cmds = server.commands();
    let capa = cmds.iter().position(|l| l == "CAPA").expect("CAPA 在 STLS 前");
    let stls = cmds.iter().position(|l| l == "STLS").expect("必须发出 STLS");
    assert!(capa < stls, "序列须为 CAPA → STLS: {cmds:?}");
}

#[tokio::test]
async fn pop3_stls_not_advertised_aborts_before_handshake() {
    let server = spawn_mini_pop3(
        MiniPop3Config::new("u", "p", three_messages()).with_stls(false, true),
    )
    .await;
    let mut c = Pop3Client::new(Pop3Config::new(
        server.addr.ip().to_string(),
        server.addr.port(),
        Security::Starttls,
    ));
    let err = c.connect().await.expect_err("无 STLS 能力必须拒连");
    assert!(matches!(err, ProtocolError::Tls(_)), "实际: {err:?}");
    assert!(err.to_string().contains("STLS"), "{err}");
    assert!(
        !server.commands().iter().any(|l| l == "STLS"),
        "无能力时不得发 STLS: {:?}",
        server.commands()
    );
}

#[tokio::test]
async fn pop3_stls_refused_aborts() {
    let server = spawn_mini_pop3(
        MiniPop3Config::new("u", "p", three_messages()).with_stls(true, false),
    )
    .await;
    let mut c = Pop3Client::new(Pop3Config::new(
        server.addr.ip().to_string(),
        server.addr.port(),
        Security::Starttls,
    ));
    let err = c.connect().await.expect_err("STLS -ERR 必须拒连");
    assert!(matches!(err, ProtocolError::Tls(_)), "实际: {err:?}");
    assert!(err.to_string().contains("STLS 被拒"), "{err}");
}

// ── 纯函数 ───────────────────────────────────────────────────────────────

#[test]
fn pop3_status_line_classification() {
    assert_eq!(classify_status_line(b"+OK ready\r\n").unwrap(), Pop3Line::Ok("ready".into()));
    assert_eq!(classify_status_line(b"+OK\r\n").unwrap(), Pop3Line::Ok("".into()));
    assert_eq!(
        classify_status_line(b"-ERR [AUTH] bad\r\n").unwrap(),
        Pop3Line::Err("[AUTH] bad".into())
    );
    assert_eq!(classify_status_line(b"+ \r\n").unwrap(), Pop3Line::Continue("".into()));
    assert_eq!(classify_status_line(b"+ dGVzdA==\n").unwrap(), Pop3Line::Continue("dGVzdA==".into()));
    // 大小写不敏感
    assert!(classify_status_line(b"+ok lower\r\n").unwrap().is_ok());
    // 畸形行 → Proto（不是 panic、也不当成功）
    assert!(matches!(
        classify_status_line(b"GARBAGE\r\n"),
        Err(ProtocolError::Proto(_))
    ));
    // 中文正文行不得 panic（字节切片安全）
    assert_eq!(classify_status_line("-ERR 认证失败\r\n".as_bytes()).unwrap(), Pop3Line::Err("认证失败".into()));
    assert_eq!(strip_crlf(b"abc\r\n"), b"abc");
    assert_eq!(strip_crlf(b"abc\n"), b"abc");
    assert_eq!(strip_crlf(b"abc"), b"abc");
}

#[test]
fn pop3_header_parsing_and_folding() {
    let raw = b"From: a@x.test\r\n\
                Subject: =?utf-8?B?5Li76aKY?=\r\n\tfolded-continuation\r\n\
                To: \"Doe, John\" <j@y.test>, bob@z.test\r\n\
                Cc: Group: g1@z.test, g2@z.test;\r\n\
                Message-Id: <mid@x.test>\r\n\
                Date: Thu, 10 Dec 2026 09:00:00 +0800\r\n\
                \r\n\
                body here\r\n";
    let (head, body) = split_header_body(raw);
    assert_eq!(String::from_utf8_lossy(body).trim(), "body here");
    let headers = parse_headers(head);
    // 续行折叠
    assert_eq!(
        header_get(&headers, "subject"),
        Some("=?utf-8?B?5Li76aKY?= folded-continuation")
    );
    // 地址：引号内逗号不分隔；组语法前缀剥离
    let to = parse_address_list(header_get(&headers, "To").unwrap());
    assert_eq!(to.len(), 2, "{to:?}");
    assert_eq!(to[0].name.as_deref(), Some("Doe, John"));
    assert_eq!(to[0].email, "j@y.test");
    assert_eq!(to[1].email, "bob@z.test");
    let cc = parse_address_list(header_get(&headers, "Cc").unwrap());
    assert_eq!(cc.len(), 2, "{cc:?}");
    assert_eq!(cc[0].email, "g1@z.test");
    // Message-ID 保留尖括号原文（与 IMAP ENVELOPE 落库口径一致）
    let env = envelope_from_headers(&headers);
    assert_eq!(env.message_id.as_deref(), Some("<mid@x.test>"));
    assert_eq!(env.date.as_deref(), Some("Thu, 10 Dec 2026 09:00:00 +0800"));
    assert_eq!(env.from.len(), 1);
    // 无分隔空行 → 整段当头、正文空
    let (h2, b2) = split_header_body(b"Subject: only\r\n");
    assert!(b2.is_empty());
    assert_eq!(String::from_utf8_lossy(h2).trim(), "Subject: only");
}

#[test]
fn pop3_rfc5322_date_to_days() {
    // 与 IMAP SINCE 同一坐标系（UTC 日数）
    let d = rfc5322_date_to_days("Thu, 10 Dec 2026 09:00:00 +0800").unwrap();
    assert_eq!(d, crate::imap::imap_date_to_days("10-Dec-2026").unwrap());
    // 无星期前缀 / 时区形态
    assert_eq!(
        rfc5322_date_to_days("11 Dec 2026 23:59:59 -0500").unwrap(),
        crate::imap::imap_date_to_days("11-Dec-2026").unwrap()
    );
    // 非法/缺字段 → None（窗口裁剪必须 fail-open，不能把同步搞挂）
    assert_eq!(rfc5322_date_to_days(""), None);
    assert_eq!(rfc5322_date_to_days("not a date"), None);
    assert_eq!(rfc5322_date_to_days("Dec 2026"), None);
}

#[test]
fn pop3_uid_from_uidl_is_stable_and_distinct() {
    let a = uid_from_uidl("UID-A");
    assert_eq!(a, uid_from_uidl("UID-A"), "同一 UIDL 必须得到同一 uid（去重前提）");
    assert_ne!(a, uid_from_uidl("UID-B"));
    assert!(a > 0, "uid 必须为正（DB INTEGER 语义）");
    // 62 位上界
    assert!(uid_from_uidl("x") <= 0x3fff_ffff_ffff_ffff);
    // 空串也不得为 0（rowid/uid 语义上 0 视为「无」）
    assert_ne!(uid_from_uidl(""), 0);
    assert_eq!(POP3_UIDVALIDITY, 1, "POP3 单夹恒第 1 代");
}

#[test]
fn pop3_uidl_diff_semantics() {
    let remote = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let local = vec!["B".to_string(), "Z".to_string()];
    let (added, gone) = uidl_diff(&remote, &local);
    assert_eq!(added, vec!["A".to_string(), "C".to_string()]);
    assert_eq!(gone, vec!["Z".to_string()]);
    let (added, gone) = uidl_diff(&remote, &remote);
    assert!(added.is_empty() && gone.is_empty());
}

#[test]
fn pop3_command_arg_injection_rejected() {
    // POP3 无引号转义机制：用户名/口令含 CRLF 会把命令截断成两条 → 必须拒绝
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let mut c = Pop3Client::new(Pop3Config::new("127.0.0.1", 1, Security::None));
        let err = c.user("u\r\nDELE 1").await.expect_err("CRLF 注入必须拒绝");
        assert!(matches!(err, ProtocolError::Proto(_)), "{err:?}");
        let err = c.pass("p\nRSET").await.expect_err("LF 注入必须拒绝");
        assert!(matches!(err, ProtocolError::Proto(_)), "{err:?}");
        let err = c.user("").await.expect_err("空参数必须拒绝");
        assert!(matches!(err, ProtocolError::Proto(_)), "{err:?}");
    });
}

#[test]
fn pop3_message_from_raw_projects_envelope_and_size() {
    let raw = "From: \"张三\" <z@x.test>\r\n\
               To: me@local.test\r\n\
               Subject: 主题\r\n\
               Date: Thu, 10 Dec 2026 09:00:00 +0800\r\n\
               Message-ID: <m1@x.test>\r\n\
               \r\n\
               正文\r\n";
    let fm = message_from_raw(raw.as_bytes(), 2);
    assert_eq!(fm.seq, 2);
    assert_eq!(fm.uid, 0, "uid 由同步链按 UIDL 覆盖（FetchedMessage.uid 是 u32）");
    assert_eq!(fm.size, Some(raw.len() as u64));
    assert_eq!(fm.envelope.as_ref().unwrap().subject.as_deref(), Some("主题"));
    assert_eq!(fm.envelope.as_ref().unwrap().from[0].name.as_deref(), Some("张三"));
    assert!(fm.header.as_ref().unwrap().starts_with(b"From:"));
    assert_eq!(String::from_utf8_lossy(fm.body.as_deref().unwrap()).trim(), "正文");
    assert!(fm.flags.is_empty(), "POP3 标志仅本地（入库即未读）");
    assert!(fm.internal_date.is_some());
}

#[test]
fn pop3_mail_provider_surface_is_inbox_only() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let server = spawn_mini_pop3(MiniPop3Config::new("u", "p", three_messages())).await;
        let mut c = Pop3Client::new(cfg(&server.addr));
        let caps = MailProvider::connect(&mut c).await.expect("provider connect");
        assert!(!caps.idle && !caps.uidplus, "POP3 无 IDLE/UIDPLUS");
        MailProvider::login(&mut c, "u", "p").await.expect("provider login");
        let folders = MailProvider::list_folders(&mut c).await.expect("LIST");
        assert_eq!(folders.len(), 1, "07 §4：POP3 仅 INBOX");
        assert_eq!(folders[0].name, "INBOX");
        assert_eq!(folders[0].exists, Some(3));
        let sel = MailProvider::select(&mut c, "INBOX").await.expect("select INBOX");
        assert_eq!(sel.exists, 3);
        assert_eq!(sel.uidvalidity as i64, POP3_UIDVALIDITY);
        // 非 INBOX / IMAP 专有能力一律 Unsupported（不静默假装成功）
        assert!(matches!(
            MailProvider::select(&mut c, "Sent").await,
            Err(ProtocolError::Unsupported(_))
        ));
        assert!(matches!(
            MailProvider::idle_once(&mut c, "INBOX", Duration::from_millis(10)).await,
            Err(ProtocolError::Unsupported(_))
        ));
        assert!(matches!(
            MailProvider::store_flags(&mut c, "INBOX", "1", "+FLAGS (\\Seen)").await,
            Err(ProtocolError::Unsupported(_))
        ));
    });
}
