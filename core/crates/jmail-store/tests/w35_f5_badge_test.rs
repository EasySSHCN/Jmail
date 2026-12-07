//! W35-F5（R-103①）未读徽章双行为级 bug 回归锁：
//! ①Bug B 真根因——`list_threads` folder 过滤行投影列取账号级最新一封（跨文件夹），
//!   垃圾夹行点击 openThread 把收件箱副本标已读、夹内真未读永不被置读。修复后
//!   folder 过滤行的 last_message_id/flags 必须为**该夹内**最新一封。
//! ②Bug B flags 落库路径——`set_message_flags` 本地即时生效 + thread.unread_count
//!   投影同步（folder_unread_counts 徽章数据面口径）。
//! ③Bug A 保真锁——入库未读保持未读（message.flags 忠实映射 FETCH FLAGS）；
//!   同代重拉（dedup）以远端 flags 为准刷新。
//!
//! 取证背景（data-w35 冻结库，2026-12-07）：
//! - id=45（uid=3371）insert 时 flags_changed_at=NULL（未读入库），SEEN 于
//!   +10.7min 由 openThread→set_message_flags 写入（sync_op #95/#96 吻合）
//!   —— 收取管线无罪，本文件 ③ 锁定该保真行为。
//! - thread 25 账号级投影 mid=40（收件箱副本 flags=1）vs 夹内真值 mid=29
//!   （垃圾夹 flags=8）—— 本文件 ① 锁定修复后投影。

use jmail_model::msg_flags;
use jmail_store::{generate_db_key_hex, InsertOutcome, NewAccountInput, NewMessage, Store};

fn test_store() -> Store {
    Store::open_memory(&generate_db_key_hex()).expect("加密内存库")
}

fn new_account(s: &Store, email: &str) -> i64 {
    s.insert_account(&NewAccountInput {
        uuid: jmail_model::new_ulid(),
        provider: jmail_model::Provider::Imap,
        auth_type: jmail_model::AuthType::AppPassword,
        email: email.to_string(),
        display_name: Some("测试账户".into()),
        imap_host: Some("IMAP_HOST".into()),
        imap_port: Some(993),
        imap_security: Some(jmail_model::Security::Tls),
        smtp_host: Some("SMTP_HOST".into()),
        smtp_port: Some(465),
        smtp_security: Some(jmail_model::Security::Tls),
        cred_ref: format!("cred:{email}"),
        sync_window_days: 90,
        ..Default::default()
    })
    .expect("insert_account")
}

fn msg(account_id: i64, folder_id: i64, uid: i64, subject: &str, flags: i64) -> NewMessage {
    NewMessage {
        uuid: jmail_model::new_ulid(),
        account_id,
        folder_id,
        uid,
        uidvalidity: 42,
        message_id: format!("<{uid}@test.local>"),
        subject: Some(subject.into()),
        from_text: "张三 <zhang@example.test>".into(),
        received_at: 1_800_000_000_000 + uid * 1000,
        body_text: "正文内容".into(),
        flags,
        fetch_state: jmail_model::FetchState::Full,
        ..Default::default()
    }
}

fn insert(s: &Store, m: &NewMessage) -> i64 {
    match s.insert_message(m).expect("insert_message") {
        InsertOutcome::Inserted(id) => id,
        InsertOutcome::DedupFlagsUpdated(id) => id,
    }
}

/// ① Bug B 投影错位回归：跨文件夹线程——收件箱副本较新（已读），垃圾夹副本较旧
/// （未读）。folder 过滤垃圾夹时，行投影必须是垃圾夹内那封（last_message_id/flags）；
/// 账号级视图仍是账号级最新。修复前：夹过滤行也投影账号级最新 → 点击标错封。
#[test]
fn w35_f5_folder_filtered_thread_projects_folder_scoped_last_message() {
    let s = test_store();
    let acc = new_account(&s, "proj@example.test");
    let inbox = s.upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();
    let junk = s.upsert_folder(acc, "Junk", "垃圾邮件", Some(jmail_model::SpecialUse::Junk), 5).unwrap();

    // 同主题 → 归并同一线程（thread_for 按 norm_subject 归并）
    // 垃圾夹副本 uid=100（较早 received_at，未读 flags=8=DELETED 位）
    let junk_mid = insert(&s, &msg(acc, junk, 100, "带附件测试", msg_flags::DELETED));
    // 收件箱副本 uid=200（较晚 received_at，已读）
    let inbox_mid = insert(&s, &msg(acc, inbox, 200, "带附件测试", msg_flags::SEEN));

    // 夹过滤（垃圾夹）：投影必须是垃圾夹内那封（未读 flags=8）
    let rows = s.list_threads(acc, Some(junk), 0, 20).unwrap();
    assert_eq!(rows.len(), 1, "垃圾夹视图一行");
    let r = &rows[0];
    assert_eq!(r.last_message_id, junk_mid, "夹过滤投影=夹内最新一封（修复前=账号级最新 {}）", inbox_mid);
    assert_eq!(r.flags, msg_flags::DELETED, "投影 flags=垃圾夹内真值");
    assert_eq!(r.unread_count, 1, "线程未读=1（垃圾夹副本未读）");

    // 账号级视图：投影仍是账号级最新（收件箱副本）
    let all = s.list_threads(acc, None, 0, 20).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].last_message_id, inbox_mid, "账号级投影不变（回归保护）");

    // 夹过滤（收件箱）：投影=收件箱副本（flags=1 已读）
    let inbox_rows = s.list_threads(acc, Some(inbox), 0, 20).unwrap();
    assert_eq!(inbox_rows.len(), 1);
    assert_eq!(inbox_rows[0].last_message_id, inbox_mid);
    assert_eq!(inbox_rows[0].flags, msg_flags::SEEN);
}

/// ② flags 落库生效路径：set_message_flags 即时落库 + thread.unread_count 投影
/// 同步 + folder_unread_counts 口径（orphaned=0 且 SEEN 清零）随之变化。
#[test]
fn w35_f5_set_message_flags_lands_and_refreshes_unread_projection() {
    let s = test_store();
    let acc = new_account(&s, "flags@example.test");
    let junk = s.upsert_folder(acc, "Junk", "垃圾邮件", Some(jmail_model::SpecialUse::Junk), 5).unwrap();
    let mid = insert(&s, &msg(acc, junk, 300, "未读邮件", 0));

    // 初始：未读 → folder_unread_counts 有该夹条目
    let cnt = folder_unread_of(&s, acc);
    assert_eq!(cnt.get(&junk).copied().unwrap_or(0), 1);

    // 点开 → SEEN 落库（openThread 链：dao.set_message_flags + 投影重算）
    let n = s.set_message_flags(mid, msg_flags::SEEN).expect("set_message_flags");
    assert_eq!(n, 1, "UPDATE 命中 1 行");
    let m = s.get_message(mid).unwrap().expect("message");
    assert_eq!(m.flags, msg_flags::SEEN, "flags 落库生效");

    let cnt = folder_unread_of(&s, acc);
    assert_eq!(cnt.get(&junk).copied().unwrap_or(0), 0, "徽章投影清零（无收件条目口径）");

    // 标记未读回写（markFlag 链）→ 投影恢复
    s.set_message_flags(mid, msg_flags::DELETED).unwrap();
    let cnt = folder_unread_of(&s, acc);
    assert_eq!(cnt.get(&junk).copied().unwrap_or(0), 1, "SEEN 清除后投影恢复未读");
}

/// ③ Bug A 保真锁：入库未读保持未读；同代重拉 dedup 以远端 flags 为准刷新
///（fetch 管线忠实映射——id=45 取证：insert 未读，SEEN 由用户点开写入）。
#[test]
fn w35_f5_insert_preserves_remote_unread_and_dedup_refreshes_flags() {
    let s = test_store();
    let acc = new_account(&s, "fidelity@example.test");
    let inbox = s.upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();

    // 远端未读（FLAGS () → from_imap=0）→ 入库 flags=0（folder_unread_counts 有条目）
    let m0 = msg(acc, inbox, 400, "APPEND未读邮件", 0);
    let mid = insert(&s, &m0);
    let row = s.get_message(mid).unwrap().expect("message");
    assert_eq!(row.flags, 0, "入库未读保持未读（不得置 SEEN）");
    let cnt = folder_unread_of(&s, acc);
    assert_eq!(cnt.get(&inbox).copied().unwrap_or(0), 1, "收件箱徽章=1");

    // 用户点开 → SEEN（与取证时序一致：insert 未读 + set_message_flags 置读）
    s.set_message_flags(mid, msg_flags::SEEN).unwrap();
    assert_eq!(s.get_message(mid).unwrap().unwrap().flags, msg_flags::SEEN);

    // 下一轮同代重拉：远端仍报未读（uid 400 已被用户读 → 假设远端已 SEEN）
    // dedup 分支以远端权威位集刷新（engine 直插 insert_message 同路径）
    let mut remote = msg(acc, inbox, 400, "APPEND未读邮件", msg_flags::SEEN);
    remote.snippet_text = String::new();
    match s.insert_message(&remote).unwrap() {
        InsertOutcome::DedupFlagsUpdated(id) => assert_eq!(id, mid),
        InsertOutcome::Inserted(_) => panic!("同代 (folder,uid) 应走 dedup"),
    }
    assert_eq!(
        s.get_message(mid).unwrap().unwrap().flags,
        msg_flags::SEEN,
        "dedup 后远端已读 → 本地已读（忠实映射）"
    );
}

/// folder_unread_counts 同口径复算（dao 无独立方法，门面 JSON 直查——测试内联同 SQL）。
fn folder_unread_of(s: &Store, account_id: i64) -> std::collections::HashMap<i64, i64> {
    let mut st = s
        .conn
        .prepare(
            "SELECT folder_id, COUNT(*) FROM message \
             WHERE account_id = ?1 AND orphaned = 0 AND (flags & 1) = 0 \
             GROUP BY folder_id",
        )
        .expect("prepare");
    let rows: Vec<(i64, i64)> = st
        .query_map([account_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .expect("query_map")
        .collect::<rusqlite::Result<_>>()
        .expect("rows");
    rows.into_iter().collect()
}
