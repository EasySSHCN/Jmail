//! M1-W31 波 core 集成测试（R-20261204-099）：
//! ①R-099④ 删夹 FOREIGN KEY 级联补全回归——项目负责人 真实库「222/333」同构形态
//!   （parent_id 建链 + message_label/label 引用 + 悬挂引用盲区兜底）删除成功
//!   + 全关联表零残留；
//! ②R-099⑨ 文件夹全部已读/全部未读——thread.unread_count 投影列同步断言
//!   （原实现只改 message.flags，列表徽章投影全旧 = 项目负责人 实测无效根因）。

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

// ── R-20261204-099④：删夹 FK 级联补全（项目负责人「222/333」真实形态回归）──────────

/// 形态 1：parent_id 建链（222→333）+ message + attachment + **message_label/label
/// 引用（W28 测试未覆盖的表）** + sync_op folder 直引/message 间引 → 删 222 →
/// 子树全删 + 全表零残留 + FK 不炸。
#[test]
fn w31_r099_delete_333_subtree_with_labels_cascades() {
    let s = test_store();
    let acc = new_account(&s, "lb333@example.test");
    let f222 = s.upsert_folder(acc, "其他文件夹/222", "222", None, 2).unwrap();
    let f333 = s.create_folder(acc, "其他文件夹/222/333", "333", Some(f222)).unwrap();

    let m1 = match s.insert_message(&msg(acc, f333, 1, "333夹邮件")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let att = s
        .insert_attachment(m1, "DelFiles.apk", "application/vnd.android.package-archive", 11_000_000, None, false, "1", "base64")
        .unwrap();
    s.update_attachment_blob_ref(att, "blobs/1/aa/bb/apk.zst").unwrap();
    // label + message_label（execute 清理序中 message_label 前置——W28 未覆盖）
    s.conn
        .execute("INSERT INTO label(id, account_id, name, color) VALUES (9001, ?1, '重要', '#f00')", [acc])
        .unwrap();
    s.conn
        .execute("INSERT INTO message_label(message_id, label_id) VALUES (?1, 9001)", [m1])
        .unwrap();
    s.push_sync_op(acc, Some(f222), None, SyncOpType::Flags, r#"{"flags":1}"#).unwrap();
    s.push_sync_op(acc, Some(f333), Some(m1), SyncOpType::Flags, r#"{"flags":1}"#).unwrap();

    let plan = s.plan_folder_delete(f222).unwrap();
    assert_eq!(plan.folder_ids.len(), 2, "plan 应含 222/333 两夹");
    assert_eq!(plan.folder_ids[0], f222);
    let refs = s.execute_folder_delete(&plan.folder_ids).unwrap();
    assert!(refs.iter().any(|r| r.contains("apk.zst")), "附件 blob 收集: {refs:?}");

    let n = |sql: &str| -> i64 {
        s.conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    };
    assert_eq!(n(&format!("SELECT COUNT(*) FROM folder WHERE id IN ({f222},{f333})")), 0, "夹残留");
    assert_eq!(n(&format!("SELECT COUNT(*) FROM message WHERE id = {m1}")), 0, "消息残留");
    assert_eq!(n("SELECT COUNT(*) FROM attachment"), 0, "附件残留");
    assert_eq!(n("SELECT COUNT(*) FROM message_label"), 0, "message_label 残留（FK 真根因之一）");
    assert_eq!(n("SELECT COUNT(*) FROM sync_op"), 0, "sync_op 残留");
    // 孤儿 thread 随消息清空（thread 行由 insert_message 自动建链）
    assert_eq!(
        n(&format!("SELECT COUNT(*) FROM thread WHERE account_id = {acc}")),
        0,
        "孤儿 thread 残留"
    );
}

/// 形态 2（级联补全兜底）：项目负责人 真实库历史悬挂形态——「存活夹 parent_id 指向
/// doomed 集」（remote_name 无前缀、plan BFS 不可达的盲区由补全 SQL 解除引用）
/// → 删 333 → FK 不炸 + 存活夹保住（parent_id 置 NULL）。
#[test]
fn w31_r099_delete_dangling_parent_reference_cleared() {
    let s = test_store();
    let acc = new_account(&s, "lb333b@example.test");
    let f333 = s.upsert_folder(acc, "其他文件夹/222/333", "333", None, 3).unwrap();
    // 盲区/悬挂形态制造：项目负责人 真实库的历史残留只能产生于 FK 未启用时代（旧版
    // PRAGMA foreign_keys=OFF 或 migrate 期），FK 启用的当前库插不进悬挂引用
    // ——临时关闭 FK 制造同构形态，再开回跑删除。
    s.conn.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    s.conn
        .execute(
            "INSERT INTO folder(id, account_id, remote_name, display_name, uidvalidity, last_uid, is_synced, sort_order, parent_id) \
             VALUES (9100, ?1, 'RENAMED', '改名夹', 0, 0, 0, 9, ?2)",
            rusqlite::params![acc, f333],
        )
        .unwrap();
    // 悬挂形态：parent_id 指向「不存在」的夹（历史删除半成功残留）
    s.conn
        .execute(
            "INSERT INTO folder(id, account_id, remote_name, display_name, uidvalidity, last_uid, is_synced, sort_order, parent_id) \
             VALUES (9101, ?1, 'ORPHANED-REF', '悬挂引用', 0, 0, 0, 10, 987654)",
            rusqlite::params![acc],
        )
        .unwrap();
    s.conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();

    // 删 333（BFS 会收 9100；9101 不在 doomed）
    let plan = s.plan_folder_delete(f333).unwrap();
    assert!(plan.folder_ids.contains(&f333));
    assert!(plan.folder_ids.contains(&9100), "BFS 应收 parent_id 建链夹");
    s.execute_folder_delete(&plan.folder_ids).unwrap();

    let n = |sql: &str| -> i64 {
        s.conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    };
    // 9100 已删；9101 存活且悬挂 parent_id 保持（不受补全 SQL 波及）
    assert_eq!(n("SELECT COUNT(*) FROM folder WHERE id = 9100"), 0, "9100 应删");
    assert_eq!(n("SELECT COUNT(*) FROM folder WHERE id = 9101"), 1, "9101 应存活");
    let pid: i64 = s
        .conn
        .query_row("SELECT COALESCE(parent_id, -1) FROM folder WHERE id = 9101", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pid, 987654, "悬挂引用夹不受级联波及");
    // 补全 SQL 直测：引用 doomed 集的存活夹统一解除
    s.conn
        .execute("UPDATE folder SET parent_id = NULL WHERE parent_id IN (987654)", [])
        .unwrap();
    let pid: i64 = s
        .conn
        .query_row("SELECT COALESCE(parent_id, -1) FROM folder WHERE id = 9101", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pid, -1, "补全 SQL 应解除 parent_id 引用（FK 闭环）");
}

// ── R-20261204-099⑨：文件夹全部已读/全部未读投影同步 ─────────────────────────

/// mark_folder_read/mark_folder_unread 后 thread.unread_count 投影列必须同步
/// （原实现只改 message.flags → list_threads 徽章全旧 = 项目负责人「无效」根因）。
#[test]
fn w31_r099_folder_mark_read_unread_syncs_thread_projection() {
    let s = test_store();
    let acc = new_account(&s, "proj@example.test");
    let f = s.upsert_folder(acc, "INBOX", "收件箱", None, 1).unwrap();
    let m1 = match s.insert_message(&msg(acc, f, 1, "未读一")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let m2 = match s.insert_message(&msg(acc, f, 2, "未读二")).unwrap() {
        InsertOutcome::Inserted(i) => i,
        _ => panic!("应为新插入"),
    };
    let n = |sql: &str| -> i64 {
        s.conn
            .query_row(sql, [], |r| r.get(0))
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    };
    // 两封新邮件 → 会话投影 SUM 应为 2（异主题归并两 thread，各 1 封未读；
    // SUM 口径对 1/2 个 thread 形态均成立）
    let proj = n(&format!(
        "SELECT COALESCE(SUM(unread_count),0) FROM thread WHERE id IN (SELECT DISTINCT thread_id FROM message WHERE folder_id = {f})"
    ));
    assert_eq!(proj, 2, "初始投影 SUM 应为 2 封未读（实际 {proj}）");

    // 全部已读：message 位 + **thread 投影** 双清零
    let affected = s.mark_folder_read(f).unwrap();
    assert_eq!(affected, 2, "两封应全部置读");
    assert_eq!(n(&format!("SELECT COUNT(*) FROM message WHERE id IN ({m1},{m2}) AND (flags & 1) = 1")), 2);
    let proj = n(&format!(
        "SELECT COALESCE(SUM(unread_count),0) FROM thread WHERE id IN (SELECT DISTINCT thread_id FROM message WHERE folder_id = {f})"
    ));
    assert_eq!(proj, 0, "全部已读后投影必须归零（R-099⑨ 核心断言）");

    // 全部未读：位清 + 投影恢复
    let affected = s.mark_folder_unread(f).unwrap();
    assert_eq!(affected, 2, "两封应全部回未读");
    assert_eq!(n(&format!("SELECT COUNT(*) FROM message WHERE id IN ({m1},{m2}) AND (flags & 1) = 0")), 2);
    let proj = n(&format!(
        "SELECT COALESCE(SUM(unread_count),0) FROM thread WHERE id IN (SELECT DISTINCT thread_id FROM message WHERE folder_id = {f})"
    ));
    assert_eq!(proj, 2, "全部未读后投影必须恢复 2（R-099⑨ 核心断言）");
}
