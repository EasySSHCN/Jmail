//! P1-13 迁移原子性 / 半态自愈回归锁。
//!
//! 缺陷：旧 `run_migrations` 把 `PRAGMA user_version` 的抬升放在 DDL 事务**之外**
//! （`execute_batch("BEGIN; <ddl> COMMIT;")` 后再 `pragma_update(user_version)`）。
//! 进程在两步之间退出 → 留下「列已加、version 仍旧」的半态，下次启动重跑同一条
//! `ALTER TABLE … ADD COLUMN` → `duplicate column name` → 启动直接失败。
//!
//! 修复：DDL 与 `user_version` 同一事务；并为列级语句加 `pragma_table_info` 守卫
//! （列在 → 跳过该语句，version 照抬），使存量半态可自愈。

use jmail_store::{column_exists, current_version, run_migrations, Store, MIGRATIONS};

fn enc_conn() -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{}'\";",
        jmail_store::generate_db_key_hex()
    ))
    .unwrap();
    conn
}

/// 半态 A（v7）：`thread.snoozed_until` 已加，但 `user_version` 仍是 6。
/// 重跑迁移必须成功、只补 v7/v8 并抬 version（不得 `duplicate column name`）。
#[test]
fn half_state_v7_column_without_version_is_self_healing() {
    let conn = enc_conn();
    let applied = run_migrations(&conn).unwrap();
    assert_eq!(applied.last().copied(), Some(11));
    // 造半态：删索引 + 抬回 version 6（列保留）
    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_thread_snooze;\nPRAGMA user_version = 6;",
    )
    .unwrap();
    assert!(column_exists(&conn, "thread", "snoozed_until").unwrap(), "半态前提：列仍在");
    assert_eq!(current_version(&conn).unwrap(), 6);

    // 重跑：不得报错，缺的索引补回，version 回到 8
    let again = run_migrations(&conn).expect("半态必须自愈，不得 duplicate column");
    assert_eq!(again, vec![7, 8, 9, 10, 11], "只应用缺失的 v7/v8/v9/v10/v11");
    assert_eq!(current_version(&conn).unwrap(), 11);
    let idx: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_thread_snooze'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(idx, 1, "v7 索引已补建");
}

/// 半态 B（v2）：`attachment.part_path` 已加、version 仍是 1 → 重跑跳过该列，
/// 只补 `cte` 并抬 version。
#[test]
fn half_state_v2_partial_columns_are_self_healing() {
    let conn = enc_conn();
    // 只跑到 v1
    let applied = run_migrations(&conn).unwrap();
    assert_eq!(applied, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    // 回退到 v1 语义的半态：
    //  ① 删掉 v2~v8 加的列/表/索引，但保留 part_path（模拟「只有 part_path 落地」）
    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_thread_snooze;\n\
         ALTER TABLE thread DROP COLUMN snoozed_until;\n\
         DROP TABLE IF EXISTS contact;\n\
         DROP INDEX IF EXISTS idx_contact_account;\n\
         ALTER TABLE pgp_key DROP COLUMN secret_armored;\n\
         DROP TABLE IF EXISTS device;\n\
         DROP TABLE IF EXISTS pgp_key;\n\
         DROP INDEX IF EXISTS idx_folder_account;\n\
         ALTER TABLE folder DROP COLUMN is_protected;\n\
         CREATE INDEX IF NOT EXISTS idx_folder_account ON folder(account_id, sort_order);\n\
         ALTER TABLE folder DROP COLUMN parent_id;\n\
         ALTER TABLE draft DROP COLUMN cc_json;\n\
         ALTER TABLE draft DROP COLUMN bcc_json;\n\
         ALTER TABLE draft DROP COLUMN scheduled_at;\n\
         ALTER TABLE draft DROP COLUMN encrypt;\n\
         DROP INDEX IF EXISTS idx_attachment_message;\n\
         ALTER TABLE attachment DROP COLUMN cte;\n\
         CREATE INDEX IF NOT EXISTS idx_attachment_message ON attachment(message_id);\n\
         PRAGMA user_version = 1;",
    )
    .unwrap();
    assert!(column_exists(&conn, "attachment", "part_path").unwrap());
    assert!(!column_exists(&conn, "attachment", "cte").unwrap());

    let again = run_migrations(&conn).unwrap();
    assert_eq!(again, vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11], "从 v1 续跑");
    assert_eq!(current_version(&conn).unwrap(), 11);
    assert!(column_exists(&conn, "attachment", "cte").unwrap(), "缺列已补");
    assert!(column_exists(&conn, "attachment", "part_path").unwrap());
    assert!(column_exists(&conn, "folder", "parent_id").unwrap());
    assert!(column_exists(&conn, "folder", "is_protected").unwrap());
    assert!(column_exists(&conn, "pgp_key", "secret_armored").unwrap());
    assert!(column_exists(&conn, "thread", "snoozed_until").unwrap());
    assert!(column_exists(&conn, "draft", "cc_json").unwrap());
    assert!(column_exists(&conn, "draft", "bcc_json").unwrap());
    assert!(column_exists(&conn, "draft", "scheduled_at").unwrap());
    assert!(column_exists(&conn, "draft", "encrypt").unwrap());
}

/// 完整半态矩阵：对每条带守卫的迁移，逐个回退 version 后重跑都应自愈。
#[test]
fn every_guarded_migration_is_idempotent_by_version_rollback() {
    for m in MIGRATIONS {
        if m.guarded.is_empty() {
            continue;
        }
        let dir = std::env::temp_dir().join(format!(
            "jmail-mig-half-{}-{}",
            m.version,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("jmail.db");
        let key = jmail_store::generate_db_key_hex();
        {
            let store = Store::open(&path, &key).unwrap();
            let v = current_version(&store.conn).unwrap();
            assert_eq!(v, 11);
            store.checkpoint_wal_truncate().unwrap();
        }
        // 直接把 version 拍回 m.version - 1（列全在 = 最恶劣半态）
        {
            let store = Store::open(&path, &key).unwrap();
            store
                .conn
                .execute_batch(&format!("PRAGMA user_version = {};", m.version - 1))
                .unwrap();
            store.checkpoint_wal_truncate().unwrap();
        }
        // 重开 + 迁移：不得因 duplicate column 失败
        let store = Store::open(&path, &key)
            .unwrap_or_else(|e| panic!("v{} 半态重开失败（duplicate column?）: {e}", m.version));
        let v = current_version(&store.conn).unwrap();
        assert_eq!(v, 11, "v{} 半态重跑后应回到目标版本", m.version);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
