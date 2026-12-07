//! M1-W28 波 core 集成测试：
//! ①R-20261204-091（P0）删除文件夹 FOREIGN KEY 修复——子树收集（parent_id BFS
//!   ∪ 路径前缀补集）+ 事务级联（sync_op/message_label/attachment/message/孤儿
//!   thread/folder 依赖序）+ blob_ref 收集；
//! ②R-20261204-090⑤ 文件夹全部未读（mark_folder_unread 清 SEEN + 受影响行数）。

use jmail_model::*;
use jmail_store::{generate_db_key_hex, InsertOutcome, NewAccountInput, NewMessage, Store};

fn test_store() -> Store {
    Store::open_memory(&generate_db_key_hex()).expect("加密内存库")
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

fn msg(account_id: i64, folder_id: i64, uid: i64, subject: &str) -> NewMessage {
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
        body_text: "正文内容".into(),
        fetch_state: FetchState::Full,
        ..Default::default()
    }
}

// ── R-20261204-091：删除文件夹级联（FOREIGN KEY 真根因回归）──────────────────

/// 有子夹（parent_id 建链）+ 路径式孙夹 + 附件消息 + sync_op 引用 → 删除后
/// 全部关联表零残留 + blob_refs 正确收集（修复前：FOREIGN KEY constraint failed）。
#[test]
fn w28_r091_delete_folder_cascades_children_attachments_syncops() {
    let s = test_store();
    let acc = new_account(&s, "del@example.test");
    let parent = s.upsert_folder(acc, "222", "222", None, 1).unwrap();
    let child = s.create_folder(acc, "222/子夹", "子夹", Some(parent)).unwrap();
    // 路径式孙夹（parent_id 未建链，靠 remote_name 前缀补集回收）
    let grand = s.upsert_folder(acc, "222/子夹/孙夹", "孙夹", None, 3).unwrap();

    // 消息：父夹 1 封（无附件）+ 子夹 1 封（带附件 blob）+ 孙夹 1 封
    let m1 = match s.insert_message(&msg(acc, parent, 1, "父夹邮件")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let m2 = match s.insert_message(&msg(acc, child, 1, "子夹邮件")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let m3 = match s.insert_message(&msg(acc, grand, 1, "孙夹邮件")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let att = s
        .insert_attachment(m2, "report.pdf", "application/pdf", 1024, None, false, "1", "base64")
        .unwrap();
    s.update_attachment_blob_ref(att, "blobs/1/aa/bb/att.zst").unwrap();

    // sync_op：folder 直引（父）+ message 间引（子夹消息）
    s.push_sync_op(acc, Some(parent), None, SyncOpType::Flags, r#"{"flags":1}"#).unwrap();
    s.push_sync_op(acc, Some(child), Some(m2), SyncOpType::Flags, r#"{"flags":1}"#).unwrap();

    // plan：父在前 + 三夹全收（BFS ∪ 路径前缀）
    let plan = s.plan_folder_delete(parent).unwrap();
    assert_eq!(plan.folder_ids.len(), 3, "plan 应含 父/子/孙 三夹");
    assert_eq!(plan.folder_ids[0], parent, "父夹在首位");
    assert_eq!(plan.remote_names[0], "222");
    assert!(plan.folder_ids.contains(&child) && plan.folder_ids.contains(&grand));

    // execute：事务级联
    let refs = s.execute_folder_delete(&plan.folder_ids).unwrap();
    assert!(
        refs.iter().any(|r| r.contains("att.zst")),
        "附件 blob_ref 应被收集（实际: {refs:?}）"
    );

    // 全关联表零残留（s.conn 为 pub，测试直查）
    let n = |sql: &str| -> i64 {
        s.conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    };
    assert_eq!(
        n(&format!(
            "SELECT COUNT(*) FROM folder WHERE account_id = {acc} AND remote_name LIKE '222%'"
        )),
        0,
        "文件夹残留"
    );
    assert_eq!(
        n(&format!("SELECT COUNT(*) FROM message WHERE id IN ({m1},{m2},{m3})")),
        0,
        "消息残留"
    );
    assert_eq!(n("SELECT COUNT(*) FROM attachment"), 0, "附件残留（FK 真根因）");
    assert_eq!(n("SELECT COUNT(*) FROM sync_op"), 0, "sync_op 残留（FK 真根因）");
    assert_eq!(n("SELECT COUNT(*) FROM message_label"), 0, "message_label 残留");
    assert_eq!(
        n(&format!("SELECT COUNT(*) FROM thread WHERE account_id = {acc}")),
        0,
        "孤儿 thread 应一并清理"
    );
}

/// 保护夹拒绝 + 只删子树不动其他夹（兄弟夹消息保留）。
#[test]
fn w28_r091_protected_reject_and_siblings_kept() {
    let s = test_store();
    let acc = new_account(&s, "prot@example.test");
    let inbox = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 1).unwrap();
    // 保护位与真实库一致（同步引擎 ensure_default_folders 建 is_protected=1；
    // 测试经 upsert 建行后手动对齐）
    s.conn.execute("UPDATE folder SET is_protected = 1 WHERE id = ?1", [inbox])
        .unwrap();
    let custom = s.upsert_folder(acc, "组", "组", None, 2).unwrap();
    let keep = s.upsert_folder(acc, "Keep", "保留", None, 3).unwrap();
    s.insert_message(&msg(acc, inbox, 1, "收件箱邮件")).unwrap();
    s.insert_message(&msg(acc, custom, 1, "自定义邮件")).unwrap();
    s.insert_message(&msg(acc, keep, 1, "保留邮件")).unwrap();

    // 保护夹拒绝（plan 段）
    let err = s.plan_folder_delete(inbox).unwrap_err();
    assert!(err.to_string().contains("不可删除"), "保护夹应拒绝: {err}");

    // 删自定义夹：保留夹消息不受影响
    let plan = s.plan_folder_delete(custom).unwrap();
    s.execute_folder_delete(&plan.folder_ids).unwrap();
    let kept = s.list_messages(keep, 0, 100).unwrap();
    assert_eq!(kept.len(), 1, "兄弟夹消息应保留");
    assert_eq!(s.list_folders(acc).unwrap().len(), 2, "INBOX+Keep 仍在");
}

// ── R-20261204-090⑤：文件夹全部未读 ─────────────────────────────────────────

#[test]
fn w28_r090_mark_folder_unread_clears_seen() {
    let s = test_store();
    let acc = new_account(&s, "unread@example.test");
    let f = s.upsert_folder(acc, "Custom", "自定义", None, 1).unwrap();
    let mut m = msg(acc, f, 1, "已读邮件");
    m.flags = 1; // SEEN
    let mid = match s.insert_message(&m).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let mut m2 = msg(acc, f, 2, "未读邮件");
    m2.flags = 0;
    s.insert_message(&m2).unwrap();

    let n = s.mark_folder_unread(f).unwrap();
    assert_eq!(n, 1, "仅已读那封受影响");
    let after = s.get_message(mid).unwrap().unwrap();
    assert_eq!(after.flags & 1, 0, "SEEN 位应已清");
    // 再跑一次 = 0（幂等）
    assert_eq!(s.mark_folder_unread(f).unwrap(), 0, "重复执行零受影响");
}
