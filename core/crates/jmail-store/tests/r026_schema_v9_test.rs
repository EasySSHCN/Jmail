//! R-20261211-026：schema v9 —— `account` 表新增 `pop3_host/pop3_port/pop3_security`。
//!
//! 方案依据：docs/01 §2.1「账户 IMAP/POP3/SMTP 多账户」在 M2/M3 列均为 ✅；
//! v0.8.0 因缺这三列只能把 POP3 档隐藏（R-025 收窄）。本迁移把接收侧协议配置
//! 独立成列，使 POP3 账户可真实落库并被 `Pop3SyncEngine` 使用。

use jmail_model::{AuthType, Provider, Security};
use jmail_store::dao::NewAccountInput;
use jmail_store::{current_version, migration_target_version, Store};
use rusqlite::params;

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "jmail-r026-{tag}-{}-{}",
        std::process::id(),
        jmail_model::now_epoch_ms()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn open_store(dir: &std::path::Path) -> Store {
    let db = dir.join("jmail.db");
    let key = jmail_store::generate_db_key_hex();
    Store::open(&db, &key).expect("open store")
}

#[test]
fn schema_v9_target_and_columns_exist() {
    let dir = tmp_dir("v9");
    let store = open_store(&dir);

    assert_eq!(current_version(&store.conn).expect("user_version"), 11, "迁移目标应为 v11（v9=POP3 三列，v10=HTML 草稿，v11=文件夹层级列）");
    assert_eq!(migration_target_version(), 11, "迁移链最终版本应为 11");

    // 三列必须真实存在（用 PRAGMA table_info 而不是凭猜测）
    let mut stmt = store.conn.prepare("PRAGMA table_info(account)").unwrap();
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for c in ["pop3_host", "pop3_port", "pop3_security"] {
        assert!(cols.iter().any(|x| x == c), "account 表缺列 {c}；实际列: {cols:?}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pop3_columns_roundtrip_through_dao() {
    let dir = tmp_dir("pop3rt");
    let store = open_store(&dir);

    let input = NewAccountInput {
        uuid: jmail_model::new_ulid(),
        provider: Provider::Pop3,
        auth_type: AuthType::Password,
        email: "pop3@example.com".into(),
        display_name: Some("POP3 账户".into()),
        color: None,
        oauth_provider: None,
        oauth_subject: None,
        imap_host: None,
        imap_port: None,
        imap_security: None,
        smtp_host: Some("smtp.example.com".into()),
        smtp_port: Some(465),
        smtp_security: Some(Security::Tls),
        pop3_host: Some("pop3.example.com".into()),
        pop3_port: Some(995),
        pop3_security: Some(Security::Tls),
        cred_ref: "cred:test".into(),
        sync_window_days: 90,
        last_sync_at: None,
    };
    let id = store.insert_account(&input).expect("insert pop3 account");
    let acc = store.get_account(id).expect("get").expect("exists");

    assert_eq!(acc.provider, Provider::Pop3);
    assert_eq!(acc.pop3_host.as_deref(), Some("pop3.example.com"), "pop3_host 未落库");
    assert_eq!(acc.pop3_port, Some(995), "pop3_port 未落库");
    assert_eq!(acc.pop3_security, Some(Security::Tls), "pop3_security 未落库");
    // 非 POP3 列保持 NULL（不复用 imap_*）
    assert_eq!(acc.imap_host, None, "POP3 账户不应把服务器写进 imap_host");

    // 明文 POP3 也应能存（security=none 是合法组合，由门面 plaintext_allowed 把关）
    let id2 = store
        .insert_account(&NewAccountInput {
            uuid: jmail_model::new_ulid(),
            provider: Provider::Pop3,
            auth_type: AuthType::Password,
            email: "pop3-plain@example.com".into(),
            display_name: None,
            color: None,
            oauth_provider: None,
            oauth_subject: None,
            imap_host: None,
            imap_port: None,
            imap_security: None,
            smtp_host: None,
            smtp_port: None,
            smtp_security: None,
            pop3_host: Some("pop3.local".into()),
            pop3_port: Some(110),
            pop3_security: Some(Security::Starttls),
            cred_ref: "cred:test2".into(),
            sync_window_days: 30,
            last_sync_at: None,
        })
        .expect("insert second");
    let acc2 = store.get_account(id2).unwrap().unwrap();
    assert_eq!(acc2.pop3_security, Some(Security::Starttls));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rekey_switches_db_key() {
    let dir = tmp_dir("rekey");
    let db = dir.join("jmail.db");
    let key1 = jmail_store::generate_db_key_hex();
    let key2 = jmail_store::generate_db_key_hex();
    assert_ne!(key1, key2);

    {
        let store = Store::open(&db, &key1).expect("open with key1");
        store
            .conn
            .execute("INSERT INTO meta(key, value) VALUES (?1, ?2)", params!["rk", "v"])
            .expect("insert meta");
    }
    // 换钥
    {
        let store = Store::open(&db, &key1).expect("reopen key1");
        store.rekey(&key2).expect("rekey to key2");
    }
    // 旧钥必须打不开，新钥必须能读回数据
    assert!(Store::open(&db, &key1).is_err(), "rekey 后旧钥不应还能打开");
    let store2 = Store::open(&db, &key2).expect("open with key2");
    let v: String = store2
        .conn
        .query_row("SELECT value FROM meta WHERE key = 'rk'", [], |r| r.get(0))
        .expect("read meta after rekey");
    assert_eq!(v, "v");

    let _ = std::fs::remove_dir_all(&dir);
}
