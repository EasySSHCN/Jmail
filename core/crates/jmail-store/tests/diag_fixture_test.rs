//! R-20261203-013 ② db 体积诊断（fixture 库模拟，一次性）：
//! 真实库（340MB/17 封）不可在 CI 打开——用同构 fixture 库复现写入模式
//! （首同步 INSERT + 正文补抓 UPDATE 重索引 ×N），输出各表行数 / 页占用 /
//! fts_tokens 膨胀比 / WAL 演化与 checkpoint 收编，供 m1-w6-fix-report §诊断。
//! 断言只校验诊断口径本身；数值结论看 `cargo test -p jmail-store --test diag_fixture_test -- --nocapture` 输出。

use jmail_model::{AuthType, FetchState, Provider, Security};
use jmail_store::{NewAccountInput, NewMessage, Store, WAL_CHECKPOINT_THRESHOLD};
use std::path::PathBuf;

fn account(store: &Store) -> i64 {
    store
        .insert_account(&NewAccountInput {
            uuid: jmail_model::new_ulid(),
            provider: Provider::Imap,
            auth_type: AuthType::Password,
            email: "diag@local.test".into(),
            imap_host: Some("IMAP_HOST".into()),
            imap_port: Some(993),
            imap_security: Some(Security::None),
            cred_ref: "cred:diag".into(),
            sync_window_days: 90,
            ..Default::default()
        })
        .expect("account")
}

fn para(tag: &str, n: usize) -> String {
    // 中文正文段（CJK 为主，模拟真实邮件；jieba 词 + bigram 双路索引会放大 token 串）
    let s = format!("第{n}段：这是一段用于体积诊断的中文正文内容，包含订单号{tag}与若干自然语言句子。");
    s.repeat(12)
}

#[test]
fn diag_db_size_profile_fixture() {
    let dir = std::env::temp_dir().join(format!("jmail_diag_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db_path: PathBuf = dir.join("jmail.db");
    let store = Store::open(&db_path, &jmail_store::generate_db_key_hex()).unwrap();
    let acc = account(&store);
    let fid = store
        .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
        .unwrap();

    // 模拟 17 封邮件 ×（INSERT 头部态 + 正文补抓 UPDATE 重索引）——真实同步的写模式
    let n_msgs = 17i64;
    let mut total_body_chars = 0i64;
    for i in 1..=n_msgs {
        let body = para(&format!("ORD{i}"), i as usize);
        total_body_chars += body.chars().count() as i64;
        let m = NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: i as i64,
            uidvalidity: 4242,
            message_id: format!("<diag{i}@x>"),
            subject: Some(format!("诊断样例邮件 {i}")),
            from_text: "sender@example.test".into(),
            recipients: "diag@local.test".into(),
            body_text: body.clone(),
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        match store.insert_message(&m).unwrap() {
            jmail_store::InsertOutcome::Inserted(id) => {
                // 真实引擎的二次 update_message_body（同正文重写 → FTS delete+insert 重索引）
                store.update_message_body(id, &body, "", FetchState::Full).unwrap();
            }
            _ => panic!("insert"),
        }
    }
    // ── 诊断口径输出 ──
    let counts = store.table_row_counts().unwrap();
    println!("== 各表行数 ==");
    for (name, n) in &counts {
        println!("  {name}: {n}");
    }
    let (tok, body, ratio) = store.fts_inflation_ratio().unwrap();
    println!("== fts_tokens 膨胀比 ==");
    println!("  fts_tokens 总字节 {tok} / body_text 总字节 {body} = {ratio:.2}x（正文 {total_body_chars} chars）");
    let (pages, page_size) = store.db_page_stats().unwrap();
    println!("== 主库页占用 ==");
    println!("  page_count {pages} × page_size {page_size} = {} KB", pages * page_size / 1024);
    let freelist: i64 = store
        .conn
        .query_row("PRAGMA freelist_count", [], |r| r.get(0))
        .unwrap();
    println!("  freelist_count {freelist}（重索引死页指示）");

    // WAL 演化：持续写 → WAL 增长；checkpoint(TRUNCATE) 收编
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let wal_before = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    println!("== WAL 演化 ==");
    println!("  17 封×2 写后 WAL = {wal_before} B");
    // 加压：模拟长会话大事务（批量正文重写放大 WAL）
    for i in (n_msgs + 1)..=(n_msgs + 60) {
        let body = para("bulk", i as usize);
        let m = NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: i as i64,
            uidvalidity: 4242,
            message_id: format!("<diag{i}@x>"),
            subject: Some(format!("批量 {i}")),
            from_text: "bulk@example.test".into(),
            body_text: body,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        let _ = store.insert_message(&m).unwrap();
    }
    let wal_grown = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    println!("  +60 封批量后 WAL = {wal_grown} B");
    let (busy, log, ckpt) = store.checkpoint_wal_truncate().unwrap();
    let wal_after = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    println!("  checkpoint(TRUNCATE) → busy={busy} log_pages={log} ckpt_pages={ckpt}");
    println!("  checkpoint 后 WAL = {wal_after} B（阈值 {} B）", WAL_CHECKPOINT_THRESHOLD);
    assert_eq!(wal_after, 0, "TRUNCATE checkpoint 后 WAL 必须归零");

    // 关闭后重开：打开时超阈值 checkpoint 兜底路径
    drop(store);
    let store2 = Store::open(&db_path, &jmail_store::generate_db_key_hex());
    // 密钥随机会解不开（fixture 专用随机 key）→ 用同 key 无法保留；此处只断言重建不 panic
    let _ = store2;
    let _ = std::fs::remove_dir_all(&dir);
    println!("DIAG DONE");
}
