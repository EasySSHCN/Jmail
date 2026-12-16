//! M1-W1 jmail-store DAO 集成测试（SQLCipher 加密内存库，真实 12 表 + FTS + 触发器）。
//!
//! 覆盖：账户/身份、文件夹 upsert、邮件插入与会话归并（References + 规范主题）、
//! (folder,uid) 去重、列表分页、全文搜索（CJK bigram 召回 + snippet→snippet_text 映射）、
//! 正文按需补抓重索引、UIDVALIDITY generation 置 orphaned、outbox 状态机、drafts、meta。

use jmail_model::*;
use jmail_store::{compile_match_query, InsertOutcome, NewAccountInput, NewMessage, Store};
use rusqlite::Connection;

fn test_store() -> Store {
    Store::open_memory(&jmail_store::generate_db_key_hex()).expect("加密内存库")
}

fn new_account(s: &Store, email: &str) -> i64 {
    let id = s
        .insert_account(&NewAccountInput {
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
        .expect("insert_account");
    let _ = s.insert_identity(id, email, Some("测试人"), true).unwrap();
    id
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

#[test]
fn account_identity_folder_crud() {
    let s = test_store();
    let acc = new_account(&s, "a@example.test");
    let got = s.get_account(acc).unwrap().expect("账户存在");
    assert_eq!(got.email, "a@example.test");
    assert_eq!(got.imap_port, Some(993));
    assert_eq!(s.list_accounts().unwrap().len(), 1);

    let ident = s.default_identity(acc).unwrap().expect("默认身份");
    assert!(ident.is_default && ident.email == "a@example.test");

    let f1 = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let f1_again = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 1).unwrap();
    assert_eq!(f1, f1_again, "remote_name upsert 不新建");
    let folders = s.list_folders(acc).unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].sort_order, 1);
    s.update_folder_progress(f1, 77, 10, 5, true).unwrap();
    let f = s.get_folder(f1).unwrap().unwrap();
    assert_eq!((f.uidvalidity, f.last_uid, f.highest_modseq, f.is_synced), (77, 10, 5, true));
    s.set_folder_sync_state(
        f1,
        &FolderSyncState { last_full_sync_at: Some(123), ..Default::default() },
    )
    .unwrap();
    let f = s.get_folder(f1).unwrap().unwrap();
    let st: FolderSyncState = serde_json::from_str(&f.sync_state).unwrap();
    assert_eq!(st.last_full_sync_at, Some(123));
}

#[test]
fn message_insert_thread_merge_and_list() {
    let s = test_store();
    let acc = new_account(&s, "t@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();

    // 主题会话归并
    let o1 = s.insert_message(&msg(acc, folder, 1, "会议纪要", "第一条")).unwrap();
    let o2 = s.insert_message(&msg(acc, folder, 2, "Re: 会议纪要", "第二条")).unwrap();
    let o3 = s.insert_message(&msg(acc, folder, 3, "周报", "第三条")).unwrap();
    assert!(matches!(o1, InsertOutcome::Inserted(_)));
    assert!(matches!(o2, InsertOutcome::Inserted(_)));
    assert!(matches!(o3, InsertOutcome::Inserted(_)));

    let m1 = s.get_message(match o1 { InsertOutcome::Inserted(i) => i, _ => 0 }).unwrap().unwrap();
    let m2 = s.get_message(match o2 { InsertOutcome::Inserted(i) => i, _ => 0 }).unwrap().unwrap();
    let m3 = s.get_message(match o3 { InsertOutcome::Inserted(i) => i, _ => 0 }).unwrap().unwrap();
    assert_eq!(m1.thread_id, m2.thread_id, "同规范主题归并同一 thread");
    assert_ne!(m1.thread_id, m3.thread_id);

    // References 精确归并：新邮件引用 m3 的 message_id
    let mut m4 = msg(acc, folder, 4, "Re: 周报", "引用回复");
    m4.in_reply_to = Some("<3@test.local>".into());
    let o4 = s.insert_message(&m4).unwrap();
    let m4row = s.get_message(match o4 { InsertOutcome::Inserted(i) => i, _ => 0 }).unwrap().unwrap();
    assert_eq!(m4row.thread_id, m3.thread_id, "References 归并");

    // unread/last_at 派生 + 分页
    let threads = s.list_threads(acc, None, 0, 10).unwrap();
    assert_eq!(threads.len(), 2, "两个会话");
    let inbox_thread = threads.iter().find(|t| t.thread_id == m1.thread_id).unwrap();
    assert_eq!(inbox_thread.message_count, 2);
    assert_eq!(inbox_thread.unread_count, 2);
    assert!(inbox_thread.subject.as_deref().unwrap_or("").contains("会议纪要") || inbox_thread.subject.as_deref().unwrap_or("").contains("周报"));

    // 分页
    assert_eq!(s.list_threads(acc, None, 0, 1).unwrap().len(), 1);
    assert_eq!(s.list_threads(acc, None, 1, 1).unwrap().len(), 1);
    assert_eq!(s.list_threads(acc, None, 2, 1).unwrap().len(), 0);

    // 标志 → 未读变化
    s.set_message_flags(m1.id, msg_flags::SEEN).unwrap();
    let threads = s.list_threads(acc, None, 0, 10).unwrap();
    let inbox_thread = threads.iter().find(|t| t.thread_id == m1.thread_id).unwrap();
    assert_eq!(inbox_thread.unread_count, 1, "已读后未读数 -1");
}

#[test]
fn dedupe_by_folder_uid_updates_flags_only() {
    let s = test_store();
    let acc = new_account(&s, "d@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let o1 = s.insert_message(&msg(acc, folder, 7, "唯一", "正文")).unwrap();
    let id1 = match o1 { InsertOutcome::Inserted(i) => i, _ => panic!("首插应为 Inserted") };

    let mut dup = msg(acc, folder, 7, "唯一", "正文");
    dup.flags = msg_flags::SEEN;
    let o2 = s.insert_message(&dup).unwrap();
    assert_eq!(o2, InsertOutcome::DedupFlagsUpdated(id1));
    assert_eq!(s.list_messages(folder, 0, 10).unwrap().len(), 1, "去重不重复入库");
    let m = s.get_message(id1).unwrap().unwrap();
    assert_eq!(m.flags, msg_flags::SEEN, "去重路径更新标志");
}

#[test]
fn fts_search_cjk_and_snippet_mapping() {
    let s = test_store();
    let acc = new_account(&s, "s@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    s.insert_message(&msg(acc, folder, 1, "登录确认", "您的验证码是482913，请及时填写。")).unwrap();
    s.insert_message(&msg(acc, folder, 2, "发票", "本月发票已开")).unwrap();

    // CJK bigram 召回
    let q = compile_match_query("验证码").expect("查询编译");
    let hits = s.search_threads(&q, None, 0, 10).unwrap();
    assert_eq!(hits.len(), 1, "验证码 命中一条会话");
    assert_eq!(hits[0].unread_count, 1);
    // snippet 来自 snippet_text 列（snippet() aux 映射，ADR 改名闭环）
    assert!(!hits[0].snippet.is_empty(), "snippet() 必须有输出");

    // 非子串不命中（连续性语义）
    let q2 = compile_match_query("验证代码").unwrap();
    assert!(s.search_threads(&q2, None, 0, 10).unwrap().is_empty(), "'验证代码' 不是 '验证码' 子串语义命中");

    // ASCII 命中 + 大小写归一
    let q3 = compile_match_query("482913").unwrap();
    assert_eq!(s.search_threads(&q3, None, 0, 10).unwrap().len(), 1);

    // 分页（命中'发票'的恰为一封）
    assert_eq!(s.search_threads(&compile_match_query("发票").unwrap(), None, 0, 1).unwrap().len(), 1);
}

#[test]
fn update_message_body_reindexes() {
    let s = test_store();
    let acc = new_account(&s, "b@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let o = s.insert_message(&msg(acc, folder, 1, "仅头", "")).unwrap();
    let id = match o { InsertOutcome::Inserted(i) => i, _ => 0 };
    // header_only 时正文为空 → 搜不到
    assert!(s.search_threads(&compile_match_query("机密正文").unwrap(), None, 0, 10).unwrap().is_empty());

    s.update_message_body(id, "这里是机密正文内容", "", FetchState::Full).unwrap();
    let hits = s.search_threads(&compile_match_query("机密正文").unwrap(), None, 0, 10).unwrap();
    assert_eq!(hits.len(), 1, "正文补抓后 FTS 重索引生效");
    let m = s.get_message(id).unwrap().unwrap();
    assert_eq!(m.fetch_state, FetchState::Full);
    assert_eq!(m.body_text, "这里是机密正文内容");
}

#[test]
fn generation_change_orphans_old_messages() {
    let s = test_store();
    let acc = new_account(&s, "g@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    s.insert_message(&msg(acc, folder, 1, "旧代", "old")).unwrap();
    s.insert_message(&msg(acc, folder, 2, "旧代二", "old2")).unwrap();
    assert_eq!(s.list_messages(folder, 0, 10).unwrap().len(), 2);

    let (n, threads) = s.mark_orphaned_generation(folder, 42).unwrap();
    assert_eq!(n, 2, "旧代两封置 orphaned");
    assert_eq!(s.list_messages(folder, 0, 10).unwrap().len(), 0, "orphaned 不再出现在列表");
    for t in threads {
        let th = s.list_threads(acc, None, 0, 10).unwrap().into_iter().find(|x| x.thread_id == t);
        if let Some(th) = th {
            assert_eq!(th.message_count, 0, "thread 计数归零");
        }
    }
    // 新 generation（新 uidvalidity）邮件正常入库
    let mut m = msg(acc, folder, 3, "新代", "new");
    m.uidvalidity = 99;
    s.insert_message(&m).unwrap();
    assert_eq!(s.list_messages(folder, 0, 10).unwrap().len(), 1);
}

#[test]
fn outbox_state_machine_and_due_queue() {
    let s = test_store();
    let acc = new_account(&s, "o@example.test");
    let oid = s
        .enqueue_outbox(acc, None, "blobs/9/x/y", r#"[{"email":"to@x.com"}]"#, OutboxState::Queued, None)
        .unwrap();

    let now = now_epoch_ms();
    assert_eq!(s.due_outbox(now, 10).unwrap().len(), 1, "queued 立即到期");
    s.update_outbox_state(oid, OutboxState::Sending, 1, None, None, None).unwrap();
    assert_eq!(s.due_outbox(now, 10).unwrap().len(), 0, "sending 不在队列");

    // 失败 → retrying + 退避时间未到 → 不出队
    s.update_outbox_state(oid, OutboxState::Retrying, 1, Some("connection refused"), Some(now + 60_000), None).unwrap();
    assert_eq!(s.due_outbox(now, 10).unwrap().len(), 0, "退避期内不出队");
    assert_eq!(s.due_outbox(now + 120_000, 10).unwrap().len(), 1, "退避到期出队");

    // 成功终态
    s.update_outbox_state(oid, OutboxState::Sent, 1, None, None, Some(123)).unwrap();
    let item = s.get_outbox(oid).unwrap().unwrap();
    assert_eq!(item.state, OutboxState::Sent);
    assert_eq!(item.sent_message_id, Some(123));
    assert_eq!(item.attempts, 1);
}

#[test]
fn draft_and_sync_op_and_meta() {
    let s = test_store();
    let acc = new_account(&s, "w@example.test");
    let did = s.save_draft(acc, None, Some("草稿主题"), Some("blobs/draft/1"), Some(r#"["a@b"]"#)).unwrap();
    let drafts = s.list_drafts(acc).unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].id, did);
    assert_eq!(drafts[0].subject.as_deref(), Some("草稿主题"));
    assert_eq!(s.delete_draft(did).unwrap(), 1);
    assert!(s.list_drafts(acc).unwrap().is_empty());

    let op = s.push_sync_op(acc, None, None, SyncOpType::Flags, r#"{"uid":5,"flags":1}"#).unwrap();
    let ops = s.pending_sync_ops(acc, 10).unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].id, op);
    assert_eq!(ops[0].op_type, SyncOpType::Flags);
    s.update_sync_op_state(op, OpState::Done, 1, Some(now_epoch_ms())).unwrap();
    assert!(s.pending_sync_ops(acc, 10).unwrap().is_empty());

    s.meta_set("last_backup_at", "999").unwrap();
    assert_eq!(s.meta_get("last_backup_at").unwrap().as_deref(), Some("999"));
}

#[test]
fn attachments_and_snippet_derivation() {
    let s = test_store();
    let acc = new_account(&s, "at@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mut m = msg(acc, folder, 1, "带附件", "见附件");
    m.has_attachments = true;
    let o = s.insert_message(&m).unwrap();
    let id = match o { InsertOutcome::Inserted(i) => i, _ => 0 };
    s.insert_attachment(id, "invoice.exe", "application/octet-stream", 1024, None, false, "2", "base64").unwrap();
    s.insert_attachment(id, "logo.png", "image/png", 2048, Some("cid:logo"), true, "3", "base64").unwrap();
    let atts = s.list_attachments(id).unwrap();
    assert_eq!(atts.len(), 2);
    assert!(atts[0].filename.ends_with(".exe") && !atts[0].is_inline);
    assert!(atts[1].is_inline);
    // R-20261203-018：part_path 往返 + 单行读取 + blob 回填
    assert_eq!(atts[0].part_path, "2");
    assert_eq!(atts[0].cte, "base64");
    let one = s.get_attachment(atts[0].id).unwrap().unwrap();
    assert_eq!(one.part_path, "2");
    assert_eq!(one.cte, "base64");
    assert_eq!(one.blob_ref, "", "新管道附件正文不落 blob（按需下载）");
    s.update_attachment_blob_ref(atts[0].id, "blobs/1/aa/bb/att-b64").unwrap();
    assert_eq!(s.get_attachment(atts[0].id).unwrap().unwrap().blob_ref, "blobs/1/aa/bb/att-b64");

    // R-20261203-018：存量懒式补提取幂等（replace_attachments 先清后插；
    // 单附件部件 disposition attachment 形态源文）
    let src = "Content-Type: application/pdf; name=\"doc.pdf\"\r\n\
               Content-Disposition: attachment; filename=\"doc.pdf\"\r\n\r\nPDFBYTES\r\n";
    let extracted = jmail_mail::extract_attachments(src.as_bytes());
    assert_eq!(extracted.len(), 1);
    let n = s.replace_attachments(id, &extracted).unwrap();
    assert_eq!(n, 1);
    let after = s.list_attachments(id).unwrap();
    assert_eq!(after.len(), 1, "replace 幂等：旧 2 行清除 → 1 行");
    assert_eq!(after[0].filename, "doc.pdf");

    // snippet 派生：空白折叠 + 截断
    let mut long_body = String::new();
    for i in 0..50 {
        long_body.push_str(&format!("第{i}行 这是一段较长的正文内容用来验证截断。 "));
    }
    let mut m2 = msg(acc, folder, 2, "长文", &long_body);
    m2.body_text = long_body.clone();
    let o2 = s.insert_message(&m2).unwrap();
    let m2row = s.get_message(match o2 { InsertOutcome::Inserted(i) => i, _ => 0 }).unwrap().unwrap();
    assert!(m2row.snippet_text.chars().count() <= 181, "摘要 ≤180+省略号");
    assert!(m2row.snippet_text.starts_with("第0行"));
}

// ── M1-W3：软删/级联删/会话内列表/发件队列分页/HTML ref ──────────────────────────

// ── R-20261203-018：迁移 v2 ──────────────────────────────────────────────────

/// R-20261203-018：迁移 v2 给 attachment 表补 part_path 列（v1 库升级路径）。
#[test]
fn r018w8_migration_v2_adds_attachment_part_path() {
    // 以 v1 形态建库（直接跑 V1_SQL），再 run_migrations 推到 v2
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA key = \"x'00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff'\";").unwrap();
    conn.execute_batch(format!("BEGIN; {} COMMIT;", jmail_store::V1_SQL).as_str()).unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    // 本测试只验证 ALTER 列升级链：关 FK 约束直接插孤儿 attachment 行
    //（免 thread→message 全链造数）。
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    // v1 形态插入附件行
    conn.execute(
        "INSERT INTO attachment(message_id, filename, mime_type, size, content_id, is_inline, blob_ref) \
         VALUES (1, 'old.bin', 'application/octet-stream', 5, NULL, 0, '')",
        [],
    ).unwrap();
    let applied = jmail_store::run_migrations(&conn).unwrap();
    // W12 R-20261204-011：迁移链 v1 → v3（v3 = folder.parent_id/is_protected，
    // 不影响 attachment 列升级验证）；W25 R-052：链延长至 v6（v4 = pgp_key，
    // v5 = device，v6 = contact + pgp_key.secret_armored——纯建表/加列迁移，
    // 不影响 attachment 列升级验证）；core-cap：v7 = thread.snoozed_until（同样
    // 是纯加列迁移，attachment 列升级链不受影响）；P1-14：v8 = draft.cc_json/
    // bcc_json/scheduled_at/encrypt（草稿覆盖更新，同样不碰 attachment）。
    assert_eq!(applied, vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11], "v1 → v11 连跳");
    // 存量行 part_path/cte 默认 ''
    let p: String = conn.query_row("SELECT part_path FROM attachment WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(p, "");
    let c: String = conn.query_row("SELECT cte FROM attachment WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(c, "");
    // 新列可写
    conn.execute("UPDATE attachment SET part_path = '2', cte = 'base64' WHERE id = 1", []).unwrap();
    let p2: String = conn.query_row("SELECT part_path FROM attachment WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(p2, "2");
}

#[test]
fn soft_delete_hides_account_but_keeps_data() {
    let s = test_store();
    let acc = new_account(&s, "soft@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    s.insert_message(&msg(acc, folder, 1, "主题", "正文")).unwrap();

    assert_eq!(s.count_enabled_accounts().unwrap(), 1);
    assert!(s.soft_delete_account(acc).unwrap());
    assert_eq!(s.count_enabled_accounts().unwrap(), 0);
    assert_eq!(s.list_enabled_accounts().unwrap().len(), 0);
    // 软删 = 数据保留可恢复
    let kept = s.get_account(acc).unwrap().unwrap();
    assert!(!kept.is_enabled);
    assert!(kept.extra.contains("deleted_at"), "extra 记 deleted_at: {}", kept.extra);
    assert_eq!(s.list_folders(acc).unwrap().len(), 1, "文件夹保留");
    assert_eq!(s.list_messages(folder, 0, 10).unwrap().len(), 1, "邮件保留");
    // 不存在账户软删 → NotFound
    assert!(s.soft_delete_account(999_999).is_err());
}

#[test]
fn purge_cascades_all_rows_and_collects_blob_refs() {
    let s = test_store();
    let acc = new_account(&s, "purge@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mut m = msg(acc, folder, 1, "带附件", "正文");
    m.raw_ref = Some("blobs/1/aa/bb/raw1".into());
    m.body_html_ref = Some("blobs/1/aa/bb/html1".into());
    let mid = match s.insert_message(&m).unwrap() { InsertOutcome::Inserted(i) => i, _ => 0 };
    s.insert_attachment(mid, "f.bin", "application/octet-stream", 10, None, false, "", "base64").unwrap();
    s.save_draft(acc, None, Some("草稿"), Some("blobs/1/aa/bb/draft1"), None).unwrap();
    s.enqueue_outbox(acc, None, "blobs/1/aa/bb/out1", "[]", OutboxState::Queued, None).unwrap();
    s.push_sync_op(acc, None, None, SyncOpType::Flags, "{}").unwrap();

    let refs = s.delete_account_cascade(acc).unwrap();
    // R-20261203-018 后附件行 blob_ref=''（按需下载未回填）→ 被 `!= ''` 过滤，
    // 收集 raw/html/draft/outbox 四个；回填后的附件 blob 仍会正确收集。
    assert_eq!(refs.len(), 4, "raw/html/draft/outbox 四个 blob_ref 去重收集: {refs:?}");
    assert!(refs.contains(&"blobs/1/aa/bb/raw1".to_string()));

    // 全部级联清空（无残留行）
    assert!(s.get_account(acc).unwrap().is_none());
    assert!(s.list_folders(acc).unwrap().is_empty());
    assert!(s.list_messages(folder, 0, 10).unwrap().is_empty());
    assert!(s.list_drafts(acc).unwrap().is_empty());
    assert!(s.list_outbox(acc, 0, 10).unwrap().is_empty());
    assert!(s.pending_sync_ops(acc, 10).unwrap().is_empty());
    let leftover: i64 = s.conn.query_row("SELECT count(*) FROM identity WHERE account_id = ?1", [acc], |r| r.get(0)).unwrap();
    assert_eq!(leftover, 0, "identity 级联删除");
    // 不存在的账户 purge → 空 refs，不报错
    assert!(s.delete_account_cascade(999_999).unwrap().is_empty());
}

#[test]
fn list_thread_messages_orders_and_pagination() {
    let s = test_store();
    let acc = new_account(&s, "th@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mut m1 = msg(acc, folder, 1, "会话主题", "第一封");
    m1.received_at = 1000;
    let mut m2 = msg(acc, folder, 2, "Re: 会话主题", "第二封");
    m2.in_reply_to = Some(m1.message_id.clone());
    m2.received_at = 2000;
    let id1 = match s.insert_message(&m1).unwrap() { InsertOutcome::Inserted(i) => i, _ => 0 };
    let id2 = match s.insert_message(&m2).unwrap() { InsertOutcome::Inserted(i) => i, _ => 0 };
    assert_ne!(id1, id2);
    // References 归并同会话
    let tid = s.get_message(id1).unwrap().unwrap().thread_id;
    assert_eq!(s.get_message(id2).unwrap().unwrap().thread_id, tid);

    let in_thread = s.list_thread_messages(tid, 0, 10).unwrap();
    assert_eq!(in_thread.len(), 2, "会话内两封");
    assert!(in_thread[0].received_at <= in_thread[1].received_at, "时间正序");
    let page = s.list_thread_messages(tid, 1, 1).unwrap();
    assert_eq!(page.len(), 1, "分页第二页");
    assert_eq!(page[0].id, id2);
}

#[test]
fn list_outbox_pagination_and_html_ref_update() {
    let s = test_store();
    let acc = new_account(&s, "ob@example.test");
    let o1 = s.enqueue_outbox(acc, None, "blobs/o/1", "[]", OutboxState::Queued, None).unwrap();
    let _ = o1;
    let o2 = s.enqueue_outbox(acc, None, "blobs/o/2", "[]", OutboxState::Queued, None).unwrap();
    let all = s.list_outbox(acc, 0, 10).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].id, o2, "新条目在前（id DESC）");
    let page = s.list_outbox(acc, 0, 1).unwrap();
    assert_eq!(page[0].id, o2);

    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let mid = match s.insert_message(&msg(acc, folder, 1, "富文本", "正文")).unwrap() {
        InsertOutcome::Inserted(i) => i, _ => 0 };
    assert_eq!(s.update_message_html_ref(mid, Some("blobs/h/x")).unwrap(), 1);
    assert_eq!(s.get_message(mid).unwrap().unwrap().body_html_ref.as_deref(), Some("blobs/h/x"));
    let refs = s.message_blob_refs(mid).unwrap();
    assert_eq!(refs, vec!["blobs/h/x".to_string()]);
}

// ── W10 R-20261204-002：total_size 与附件行实时联动（YG 复测 219B 缺陷回归）────

/// total_size 投影必须随 attachment 行实时重算：存量懒式形态（has_attachments=1、
/// 行未提取）→ 投影 = 正文字节；replace_attachments 落行后 → 下次读取 =
/// 正文 + 附件解码字节和（list_threads SQL 内联 LENGTH(CAST(body_text AS BLOB))
/// + SUM(attachment.size)，无缓存、无旧值）。
#[test]
fn r002w10_total_size_recalculates_after_attachment_rows() {
    let s = test_store();
    let acc = new_account(&s, "size2@example.test");
    let folder = s.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    let body = "退役军人优待证邮件正文（真实库同构形态：曲别针标记在、行未提取）";
    let mut m = msg(acc, folder, 1, "优待证材料", body);
    m.has_attachments = true; // 结构检测真值（W7 口径），附件行未落
    let mid = match s.insert_message(&m).unwrap() {
        InsertOutcome::Inserted(i) => i,
        InsertOutcome::DedupFlagsUpdated(_) => panic!("首插必 Inserted"),
    };

    // 提取前：total = 正文字节（无附件行，SUM 空 → 0）
    let before = s.list_threads(acc, None, 0, 10).unwrap();
    let row_before = before.iter().find(|t| t.last_message_id == mid).expect("会话行");
    assert_eq!(row_before.total_size, body.len() as i64, "提取前 = 纯正文（219B 形态）");
    assert!(row_before.has_attachments, "曲别针标记在");

    // 懒式补提取落行（3 附件，合计 3.23MB 级：1MiB + 2MiB + 210KiB）
    let atts = vec![
        jmail_mail::ExtractedAttachment {
            filename: "a.pdf".into(),
            mime_type: "application/pdf".into(),
            size: 1_048_576,
            content_id: None,
            is_inline: false,
            part_path: "2".into(),
            cte: "base64".into(),
        },
        jmail_mail::ExtractedAttachment {
            filename: "b.zip".into(),
            mime_type: "application/zip".into(),
            size: 2_097_152,
            content_id: None,
            is_inline: false,
            part_path: "3".into(),
            cte: "base64".into(),
        },
        jmail_mail::ExtractedAttachment {
            filename: "c.jpg".into(),
            mime_type: "image/jpeg".into(),
            size: 215_040,
            content_id: None,
            is_inline: false,
            part_path: "4".into(),
            cte: "base64".into(),
        },
    ];
    assert_eq!(s.replace_attachments(mid, &atts).unwrap(), 3);

    // 提取后：同一投影路径即时正确（递增 = 附件解码字节和）
    let after = s.list_threads(acc, None, 0, 10).unwrap();
    let row_after = after.iter().find(|t| t.last_message_id == mid).expect("会话行");
    let want = body.len() as i64 + 1_048_576 + 2_097_152 + 215_040;
    assert_eq!(row_after.total_size, want, "提取后 = 正文 + 3 附件解码字节和");
    assert!(
        row_after.total_size > row_before.total_size,
        "两次读取值递增：{} -> {}",
        row_before.total_size,
        row_after.total_size
    );

    // 明细级一致性：attachment.size 之和与投影增量吻合
    let rows = s.list_attachments(mid).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().map(|a| a.size).sum::<i64>(), 3_360_768);
}
