//! 验证①：SQLCipher 与 FTS5 共存（M0-2 建立并保留，开发阶段 对齐新 DDL：第 5 列 `snippet_text`
//! （ADR 改名）+ 第 6 列 `fts_tokens`（预分词 token 列））。
//!
//! 断言链：
//! 1. `PRAGMA cipher_version` 非空 → bundled-sqlcipher 编译链的 codec 生效；
//! 2. FTS5 虚拟表可在加密库中创建并查询（外部内容表 + 触发器同步，02 §5.1）；
//! 3. 落盘文件头 **不是** SQLite 明文魔数 `SQLite format 3\0` → 页面确实被加密；
//! 4. 正确密钥重开可读；错误密钥重开在 `sqlite_master` 探测处失败（07 §10.2 打开序列）；
//! 5. WAL 模式在 SQLCipher 下可用（07 §10.2：`jmail.db-wal` 同密）；
//! 6. `snippet()` aux 函数在 `snippet_text` 改名后正常输出（M0 FINDING 闭环）。

use jmail_store::{apply_encryption, cipher_version, generate_db_key_hex, MESSAGE_FTS_DDL};
use rusqlite::Connection;

/// SQLCipher 页大小口径（07 §10.2）。
const CIPHER_PAGE_SIZE: u32 = 4096;

#[test]
fn cipher_version_present_in_bundled_sqlcipher_build() {
    let conn = Connection::open_in_memory().expect("内存库打开");
    apply_encryption(&conn, &generate_db_key_hex()).expect("加密打开序列");
    let ver = cipher_version(&conn);
    println!("SQLCipher version = {:?}", ver);
    assert!(ver.is_some(), "bundled-sqlcipher 构建必须报告 PRAGMA cipher_version");
}

#[test]
fn fts5_virtual_table_works_inside_encrypted_db() {
    let conn = Connection::open_in_memory().expect("内存库打开");
    let key = generate_db_key_hex();
    apply_encryption(&conn, &key).expect("加密打开序列");

    // 1) 业务表（message；rowid 为 FTS 外部内容表 content_rowid。
    //    外部内容表按列名匹配，须覆盖 FTS 全部列：subject/from_text/recipients/body_text/
    //    snippet_text/fts_tokens）
    conn.execute_batch(
        "CREATE TABLE message(
           id INTEGER PRIMARY KEY,
           subject TEXT NOT NULL,
           from_text TEXT NOT NULL,
           recipients TEXT NOT NULL DEFAULT '',
           body_text TEXT NOT NULL,
           snippet_text TEXT NOT NULL DEFAULT '',
           fts_tokens TEXT NOT NULL DEFAULT ''
         );",
    )
    .expect("建表");

    // 2) FTS5 外部内容表（开发阶段 形状：第 5 列 snippet_text + 第 6 列 fts_tokens）
    conn.execute_batch(MESSAGE_FTS_DDL).expect("FTS5 虚拟表必须可在 SQLCipher 构建中创建");
    conn.execute_batch(
        "CREATE TRIGGER message_ai AFTER INSERT ON message BEGIN
           INSERT INTO message_fts(rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
           VALUES (new.id, new.subject, new.from_text, new.recipients, new.body_text, new.snippet_text, new.fts_tokens);
         END;
         CREATE TRIGGER message_ad AFTER DELETE ON message BEGIN
           INSERT INTO message_fts(message_fts, rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
           VALUES ('delete', old.id, old.subject, old.from_text, old.recipients, old.body_text, old.snippet_text, old.fts_tokens);
         END;",
    )
    .expect("同步触发器");

    // 3) 插入 + MATCH 查询（ASCII 词走 unicode61 词法）
    conn.execute(
        "INSERT INTO message(subject, from_text, recipients, body_text, snippet_text, fts_tokens) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            "Password reset confirm",
            "no-reply@example.test",
            "",
            "Your verification code is 482913. Welcome to Jmail.",
            "verification code 482913",
            "password reset confirm no-reply example test verification code 482913 welcome jmail"
        ],
    )
    .expect("插入");
    let hits: i64 = conn
        .query_row(
            "SELECT count(*) FROM message_fts WHERE message_fts MATCH ?1",
            rusqlite::params!["code"],
            |r| r.get(0),
        )
        .expect("FTS5 MATCH 查询");
    assert!(hits >= 1, "FTS5 MATCH 必须命中插入内容");

    // 4) snippet() aux 函数（第 4 列 = snippet_text；M0 FINDING 改名后闭环）
    let snip: String = conn
        .query_row(
            "SELECT snippet(message_fts, 4, '[', ']', '...', 8) FROM message_fts WHERE message_fts MATCH ?1 LIMIT 1",
            rusqlite::params!["verification"],
            |r| r.get::<_, String>(0),
        )
        .expect("snippet_text 改名后 snippet() aux 函数必须可用（02 §5.1 原列名冲突已闭环）");
    assert!(snip.contains("482913"), "snippet 应含命中词上下文，实际: {snip}");
    println!("snippet() OK: {snip}");

    // 5) FTS5 插入/删除触发器往返（外部内容表一致性）
    let fts_rows: i64 = conn
        .query_row("SELECT count(*) FROM message_fts", [], |r| r.get(0))
        .expect("fts 行数");
    assert_eq!(fts_rows, 1);
    conn.execute("DELETE FROM message WHERE id = 1", []).expect("删除");
    let fts_rows_after: i64 = conn
        .query_row("SELECT count(*) FROM message_fts", [], |r| r.get(0))
        .expect("fts 行数 after delete");
    assert_eq!(fts_rows_after, 0, "DELETE 触发器必须同步外部内容表");
}

#[test]
fn on_disk_file_is_actually_encrypted() {
    let dir = std::env::temp_dir().join("jmail_m0_sqlcipher_test");
    std::fs::create_dir_all(&dir).expect("临时目录");
    let db_path = dir.join("test_encrypted.db");
    let _ = std::fs::remove_file(&db_path);

    let key = generate_db_key_hex();
    {
        let conn = Connection::open(&db_path).expect("打开库文件");
        apply_encryption(&conn, &key).expect("加密打开序列");
        conn.execute_batch("PRAGMA journal_mode = WAL;").expect("WAL");
        conn.execute_batch("CREATE TABLE t(x TEXT);").expect("建表");
        conn.execute("INSERT INTO t(x) VALUES (?1)", rusqlite::params!["secret payload"])
            .expect("写入");
    } // drop 关闭

    // ① 明文魔数不得出现
    let header = std::fs::read(&db_path).expect("读库文件");
    assert!(header.len() > 16, "库文件过小");
    assert!(
        !header.starts_with(b"SQLite format 3\0"),
        "SQLCipher 未生效：文件头仍是明文 SQLite 魔数！"
    );
    // ② WAL 文件存在性（07 §10.2：SQLCipher 支持 WAL，-wal 同密）
    let wal_path = dir.join("test_encrypted.db-wal");
    println!("main db bytes = {}, wal exists = {}", header.len(), wal_path.exists());

    // ③ 正确密钥重开可读（WAL 回放后含数据）
    let conn = Connection::open(&db_path).expect("重开");
    apply_encryption(&conn, &key).expect("正确密钥通过");
    let v: String = conn
        .query_row("SELECT x FROM t LIMIT 1", [], |r| r.get(0))
        .expect("正确密钥下读取数据");
    assert_eq!(v, "secret payload");
    drop(conn);

    // ④ 错误密钥必须在打开序列探测处失败（07 §10.2"失败即报库损坏/密钥错误"）
    let conn_bad = Connection::open(&db_path).expect("文件可打开");
    let wrong_key = generate_db_key_hex();
    let probe = apply_encryption(&conn_bad, &wrong_key);
    assert!(probe.is_err(), "错误密钥必须被 sqlite_master 探测拒绝");
    let msg = probe.err().map(|e| e.to_string()).unwrap_or_default();
    println!("wrong-key probe error = {msg}");

    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(&wal_path);
    let _ = std::fs::remove_file(dir.join("test_encrypted.db-shm"));
}

#[test]
fn cipher_page_size_pragma_applies() {
    let conn = Connection::open_in_memory().expect("内存库");
    apply_encryption(&conn, &generate_db_key_hex()).expect("加密序列");
    // PRAGMA 返回 TEXT 形式（如 "4096"），需解析
    let page_text: String = conn
        .query_row("PRAGMA cipher_page_size", [], |r| r.get(0))
        .expect("cipher_page_size 可读");
    let page: i64 = page_text.parse().expect("cipher_page_size 为数字文本");
    assert_eq!(page, CIPHER_PAGE_SIZE as i64, "cipher_page_size 必须生效为 4096");
}
