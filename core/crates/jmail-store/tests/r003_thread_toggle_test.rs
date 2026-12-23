//! R-20261221-003「邮件聚合显示开关（会话线程聚合）」store 层判据（0.8.22）。
//!
//! 覆盖：`list_threads_flat` / `count_threads_flat`（逐封平铺列表与计数）、
//! `search_threads_flat_q` / `count_search_threads_flat_q`（平铺搜索无去重）。
//! 判据：同主题同人邮件在聚合口径（`list_threads`）归并 1 行，平铺口径**每封
//! 独立一行**；平铺行身份 = message.id（thread_id 槽位与 last_message_id 双写）、
//! message_count 恒 1、unread_count 按该封 flags 投影；folder 过滤与排序（最新
//! 优先）同口径。

use jmail_model::*;
use jmail_store::{compile_search_query, InsertOutcome, NewAccountInput, NewMessage, Store};

fn test_store() -> Store {
    Store::open_memory(&jmail_store::generate_db_key_hex()).expect("加密内存库")
}

fn new_account(s: &Store, email: &str) -> i64 {
    s.insert_account(&NewAccountInput {
        uuid: new_ulid(),
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: email.to_string(),
        display_name: Some("测试账户".into()),
        imap_host: Some("IMAP_HOST".into()),
        imap_port: Some(993),
        imap_security: Some(Security::Tls),
        smtp_host: Some("SMTP_HOST".into()),
        smtp_port: Some(465),
        smtp_security: Some(Security::Tls),
        cred_ref: format!("cred:{email}"),
        sync_window_days: 90,
        ..Default::default()
    })
    .expect("insert_account")
}

fn msg(account_id: i64, folder_id: i64, uid: i64, subject: &str, body: &str) -> NewMessage {
    NewMessage {
        uuid: new_ulid(),
        account_id,
        folder_id,
        uid,
        uidvalidity: 42,
        message_id: format!("<{uid}@test.local>"),
        subject: Some(subject.into()),
        from_text: "张三 <zhang@example.test>".into(),
        received_at: 1_800_000_000_000 + uid * 1000,
        body_text: body.into(),
        fetch_state: FetchState::Full,
        ..Default::default()
    }
}

fn ins(s: &Store, m: &NewMessage) -> i64 {
    match s.insert_message(m).unwrap() {
        InsertOutcome::Inserted(id) => id,
        other => panic!("预期插入成功，实得 {other:?}"),
    }
}

#[test]
fn flat_list_lists_each_message_independently() {
    let s = test_store();
    let acc = new_account(&s, "flat@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();

    let mid1 = ins(&s, &msg(acc, folder, 1, "会议纪要", "第一条"));
    let mid2 = ins(&s, &msg(acc, folder, 2, "Re: 会议纪要", "第二条"));
    let mid3 = ins(&s, &msg(acc, folder, 3, "周报", "第三条"));

    // 对照：聚合口径归并（同主题 2 封 → 1 thread 行）
    let agg = s.list_threads(acc, Some(folder), 0, 50).unwrap();
    assert_eq!(agg.len(), 2, "聚合口径同主题归并 1 行");
    let merged = agg.iter().find(|t| t.message_count == 2).expect("归并行存在");
    assert_eq!(merged.thread_id, s.get_message(mid1).unwrap().unwrap().thread_id);

    // 平铺口径：每封独立一行
    let flat = s.list_threads_flat(acc, Some(folder), 0, 50).unwrap();
    assert_eq!(flat.len(), 3, "平铺口径每封邮件独立一行");
    let ids: Vec<i64> = flat.iter().map(|t| t.thread_id).collect();
    assert_eq!(ids, vec![mid3, mid2, mid1], "平铺行身份 = message.id，最新优先");
    for t in &flat {
        assert_eq!(t.last_message_id, t.thread_id, "last_message_id = message.id");
        assert_eq!(t.message_count, 1, "平铺行 message_count 恒 1");
        assert_eq!(t.unread_count, 1, "未读邮件 unread_count=1");
    }

    // 计数同口径
    assert_eq!(s.count_threads_flat(acc, Some(folder)).unwrap(), 3);
    assert_eq!(s.count_threads_flat(acc, None).unwrap(), 3);

    // 分页与 folder 过滤
    let page = s.list_threads_flat(acc, Some(folder), 1, 1).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].thread_id, mid2);
}

#[test]
fn flat_unread_projection_follows_message_flags() {
    let s = test_store();
    let acc = new_account(&s, "flag@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mid = ins(&s, &msg(acc, folder, 1, "已读邮件", "正文"));
    s.set_message_flags(mid, jmail_model::msg_flags::SEEN).unwrap();
    let flat = s.list_threads_flat(acc, Some(folder), 0, 10).unwrap();
    assert_eq!(flat.len(), 1);
    assert_eq!(flat[0].thread_id, mid);
    assert_eq!(flat[0].unread_count, 0, "已读邮件平铺行 unread_count=0");
}

#[test]
fn flat_search_lists_each_hit_independently() {
    let s = test_store();
    let acc = new_account(&s, "search@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mid1 = ins(&s, &msg(acc, folder, 1, "验证码通知", "您的验证码是 123456"));
    let mid2 = ins(&s, &msg(acc, folder, 2, "Re: 验证码通知", "再次发送验证码"));

    let q = compile_search_query("验证码").unwrap();
    let qexpr = q.match_expr.clone().expect("验证码应产出 match_expr");
    // 对照：聚合口径按会话去重 1 行；平铺口径 2 行（命中邮件各占一行）
    let agg = s.search_threads(&qexpr, Some(acc), 0, 50).unwrap();
    assert_eq!(agg.len(), 1, "聚合搜索去重 1 会话");
    let flat = s.search_threads_flat_q(&q, Some(acc), 0, 50).unwrap();
    assert_eq!(flat.len(), 2, "平铺搜索无去重，命中邮件各占一行");
    let ids: Vec<i64> = flat.iter().map(|t| t.thread_id).collect();
    assert_eq!(ids, vec![mid2, mid1], "平铺搜索最新优先");
    assert_eq!(s.count_search_threads_flat_q(&q, Some(acc)).unwrap(), 2);
}
