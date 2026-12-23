
///! # jmail-store
///!
///! 本地库层（D-04 / D-04a）：SQLCipher 加密打开序列（07 §10.2）、WAL、迁移框架
///! （`PRAGMA user_version` + 按序脚本）、12 表 DDL、FTS5 外部内容表（`message_fts`，
///! content_rowid=message.rowid，第 5 列按 ADR 改名 `snippet_text`）、`jmail` 预分词器、
///! DAO/查询层（会话归并、搜索、分页）、加密 blob 存取。
///!
///! 打开序列（07 §10.2，任何业务语句前）：
///! `PRAGMA key = "x'<64hex>'"` → `PRAGMA cipher_page_size = 4096` → `sqlite_master` 探测。
///! `db_key` 为 32B 随机（`jmail-crypto` 生成/包装，本层只消费 hex）。
pub mod blobstore;
pub mod dao;
pub mod migrate;
pub mod tokenize;
use rand::Rng;
use rusqlite::Connection;
use std::path::Path;
pub use blobstore::BlobStore;
pub use dao::{InsertOutcome, NewAccountInput, NewMessage, SnoozedThread, Store, ThreadSummary};
pub use migrate::{
    column_exists, current_version, migration_target_version, run_migrations, MIGRATIONS,
    MESSAGE_FTS_DDL, V1_SQL,
};
pub use tokenize::{
    build_fts_tokens, compile_match_query, compile_search_query, tokenize_index, tokenize_query,
    CompiledSearch, SearchQueryError,
};
/// 本地库层错误。
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sql: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("io: {0}")]
    Io(String),
    #[error("crypto: {0}")]
    Crypto(#[from] jmail_crypto::CryptoError),
    #[error("not found: {0}")]
    NotFound(String),
    
// W12 R-011/010：业务配置拒绝（保护夹删除/跨账号 parent 等业务校验）。
    #[error("config: {0}")]
    Config(String),
}
/// schema 版本表（D-23）。
pub const META_DDL: &str = "CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL)";
/// 随机生成 32B `db_key` 的 hex（64 字符；PRAGMA key 用 `x'...'` 注入）。
pub fn generate_db_key_hex() -> String {
    let mut key = [0u8; 32];
    rand::thread_rng().fill(&mut key);
    key.iter().map(|b| format!("{:02x}", b)).collect()}
/// 以 SQLCipher 打开库并执行 07 §10.2 打开序列。



/// `db_key_hex` 必须是 64 个 hex 字符（32B）。最后一步 `sqlite_master` 探测会触发
/// 首次解密校验：密钥错误在这里报错（"库损坏/密钥错误"口径，07 §10.2）。
pub fn open_encrypted(path: &Path, db_key_hex: &str) -> rusqlite::Result<Connection> {
    debug_assert_eq!(db_key_hex.len(), 64, "db_key 必须为 32B hex");
    let conn = Connection::open(path)?;
    apply_encryption(&conn, db_key_hex)?;
    Ok(conn)}
/// 对已打开连接应用加密打开序列（内存库/已有连接复用）。
pub fn apply_encryption(conn: &Connection, db_key_hex: &str) -> rusqlite::Result<()> {
    
// 注意：SQLCipher PRAGMA key 的 hex 形式为 x'<hex>'，外层引号由 SQL 字符串承担。
    // R-20261211-028（M2 硬指标「搜索 ≤200ms」性能收口）：
    //   · `cipher_memory_security = OFF`：SQLCipher 4.x 默认 ON，每次分配/释放都
    //     mlock + 清零，代价随查询量线性放大（实测 debug 下搜索 p50≈190ms）。
    //     权衡：关闭后密钥材料可能被换出到 swap/转储。移动端已有 OS 级保护
    //     （Android Keystore 包裹 + 应用沙箱 + 无 swap 分区为主），且本机库文件本身
    //     是加密的——按「可用性优先」取舍，并在 docs/07 §10.2 记录该配置。
    //   · `temp_store = MEMORY` + `cache_size = -8192`（8MiB）：FTS5 段扫描与排序
    //     走内存临时表，避免磁盘临时文件；缓存足以覆盖 1 万封级库的热页。
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{db_key_hex}'\";\n\
         PRAGMA cipher_page_size = 4096;\n\
         PRAGMA cipher_memory_security = OFF;\n\
         PRAGMA temp_store = MEMORY;\n\
         PRAGMA cache_size = -8192;"
    ))?;
    
// 探测触发解密校验；失败此处即 Err（密钥错误/库损坏）。
    let _ = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    Ok(())}
/// SQLCipher 是否可用（PRAGMA cipher_version 非空即 codec 生效）。
pub fn cipher_version(conn: &Connection) -> Option<String> {
    conn.query_row("PRAGMA cipher_version", [], |r| r.get::<_, String>(0)).ok()}
/// raw MIME 内容寻址相对路径（R-20261203-013 ①修正口径：**相对 BlobStore 根**
/// 的 `<account>/<aa>/<bb>/<sha256>.zst`，不再带 `blobs/` 前缀——旧口径把根
/// 已是 `data\blobs` 又拼 `blobs/` 子段，落盘成双层 `data\blobs\blobs\…`）。
/// 库内存量 blob_ref 仍为旧 `blobs/…` 形态：BlobStore 读取层剥前缀兼容。
pub fn blob_rel_path(account_id: i64, sha256_hex: &str) -> String {
    let h = sha256_hex.to_lowercase();
    let (aa, bb) = (&h[0..2], &h[2..4]);
    format!("{account_id}/{aa}/{bb}/{h}.zst")}
/// WAL 体积阈值（R-20261203-013 ②）：超 32MB 触发 TRUNCATE checkpoint。
pub const WAL_CHECKPOINT_THRESHOLD: u64 = 32 * 1024 * 1024;
#[cfg(test)]mod tests {
    use super::*;
    use jmail_model::new_ulid;
    #[test]
    fn db_key_is_64_hex() {
        let k = generate_db_key_hex();
        assert_eq!(k.len(), 64);
        assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(k, generate_db_key_hex());
    }
    #[test]
    fn blob_path_is_content_addressed() {
        let sha = "ab".to_string() + &"cd".repeat(30); 
// 64 hex
        assert_eq!(
            blob_rel_path(7, &sha),
            format!("7/ab/cd/{sha}.zst"),
            "R-20261203-013 ①：相对 BlobStore 根，无 blobs/ 前缀"
        );
    }
    #[test]
    fn encrypted_memory_db_accepts_key() {
        let conn = Connection::open_in_memory().unwrap();
        apply_encryption(&conn, &generate_db_key_hex()).unwrap();
        assert!(cipher_version(&conn).is_some(), "内存库也应报告 cipher_version");
    }
    #[test]
    fn memory_store_migrates_cleanly() {
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        assert_eq!(store.meta_get("schema_version").unwrap().as_deref(), Some("1"));
        assert!(store.list_accounts().unwrap().is_empty());
        assert_eq!(new_ulid().len(), 26);
    }
    #[test]
    fn r006w6_migrate_legacy_bodies_reparses_and_recomputes_snippet() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store.upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();
        
// 模拟 W4 存量：body_text/snippet 都是 TEXT 段源文
        let source = "--Np_X1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\n\
                      Content-Transfer-Encoding: base64\r\n\r\naGVsbG8g5L2g5aW9\r\n--Np_X1--\r\n";
        let legacy_snippet: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
        let m = NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: 1,
            uidvalidity: 42,
            message_id: "<legacy@x>".into(),
            subject: Some("存量邮件".into()),
            from_text: "a@b.c".into(),
            recipients: String::new(),
            snippet_text: legacy_snippet.clone(),
            body_text: source.to_string(),
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        let id = match store.insert_message(&m).unwrap() {
            crate::InsertOutcome::Inserted(id) => id,
            _ => panic!("首插必为 Inserted"),
        };
        
// 迁移执行
        let n = store.migrate_legacy_bodies().unwrap();
        assert_eq!(n, 1, "一封源文被迁移");
        let got = store.get_message(id).unwrap().unwrap();
        assert!(
            got.body_text.contains("你好") && !got.body_text.contains("Np_X1"),
            "正文已二次解析（base64 解码）: {:?}",
            got.body_text
        );
        assert!(!got.snippet_text.contains("Np_X1"), "snippet 已重算: {}", got.snippet_text);
        assert!(got.snippet_text.contains("你好"), "snippet 来自正文: {}", got.snippet_text);
        
// meta 幂等：二次调用 0 行
        assert_eq!(store.migrate_legacy_bodies().unwrap(), 0);
        
// 干净邮件不受影响
        let clean = NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: 2,
            uidvalidity: 42,
            message_id: "<clean@x>".into(),
            subject: Some("干净邮件".into()),
            from_text: "a@b.c".into(),
            body_text: "普通正文，绝不动它".into(),
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        match store.insert_message(&clean).unwrap() {
            crate::InsertOutcome::Inserted(cid) => {
                let got = store.get_message(cid).unwrap().unwrap();
                assert_eq!(got.body_text, "普通正文，绝不动它", "干净正文零变形");
            }
            _ => panic!("clean insert"),
        }
    }
    /// R-20261219（项目负责人 0.8.17 现场）：存量裸 base64 正文启动离线自愈。
    /// 复现 项目负责人 现场两封同款形态：长中文简报 base64（76 列 CRLF 折行、无 BOM/尾随）
    /// + 自寄件 48 字符单行 base64。旧启动链路（migrate_legacy_bodies）0 行、正文
    /// 仍 base64（FAIL）；新迁移后正文/snippet 正确（PASS）。GBK/二进制/普通正文不动。
    #[test]
    fn r20261219_migrate_legacy_base64_bodies_offline_lb_fixture() {
        use crate::{NewAccountInput, NewMessage};
        use base64::Engine as _;
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "cto@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:cto".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let inbox = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        // ① 项目负责人 现场形态：长中文正文 base64，76 列 CRLF 折行
        let mut raw = String::new();
        for i in 0..40 {
            raw.push_str(&format!("【每日简报 {i}】会话数 51 个，计费口径合计 7,407 tokens。\n"));
        }
        let one = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
        let wrapped: String = one
            .as_bytes()
            .chunks(76)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\r\n");
        // ② 项目负责人 现场同款自寄件正文（48 字符单行）
        let selfsend = "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=".to_string();
        // ③ 普通正文
        let clean = "这是一封普通中文邮件正文，绝不动它。".to_string();
        // ④ GBK 字节 base64（非法 UTF-8 → 本地不解，留给远端 CTE 核验）
        let gbk_bytes = [0xB2u8, 0xE2, 0xCA, 0xC7].repeat(12);
        let gbk_b64 = base64::engine::general_purpose::STANDARD.encode(&gbk_bytes);
        let mut ids = Vec::new();
        for (i, body) in [wrapped.clone(), selfsend.clone(), clean.clone(), gbk_b64.clone()].iter().enumerate() {
            let m = NewMessage {
                uuid: new_ulid(),
                account_id: acc,
                folder_id: inbox,
                uid: 626 + i as i64,
                uidvalidity: 1,
                message_id: format!("<b64-{i}@local.test>"),
                subject: Some(format!("离线自愈夹具 {i}")),
                from_text: "ad@local.test".into(),
                body_text: body.clone(),
                fetch_state: FetchState::Full,
                ..Default::default()
            };
            match store.insert_message(&m).unwrap() {
                crate::InsertOutcome::Inserted(id) => ids.push(id),
                other => panic!("期望新插入，得到 {other:?}"),
            }
        }
        // 旧启动迁移链（0.8.17 core 打开时只跑这两个）对裸 base64 行 0 行 → FAIL
        assert_eq!(store.migrate_legacy_bodies().unwrap(), 0);
        assert_eq!(store.migrate_css_residue().unwrap(), 0);
        assert_eq!(
            store.get_message(ids[0]).unwrap().unwrap().body_text, wrapped,
            "旧链路后仍 base64 原文（项目负责人 0.8.17 现场现象）"
        );
        // PASS：新离线迁移
        let n = store.migrate_legacy_base64_bodies().unwrap();
        assert_eq!(n, 2, "两封 项目负责人 同款形态修复；GBK/普通正文不动");
        let got = store.get_message(ids[0]).unwrap().unwrap();
        assert_eq!(got.body_text, raw, "长中文简报恢复为解码正文");
        assert!(got.snippet_text.contains("每日简报"), "snippet 重算: {}", got.snippet_text);
        assert_eq!(got.fetch_state, FetchState::Full);
        let got2 = store.get_message(ids[1]).unwrap().unwrap();
        assert_eq!(got2.body_text, "worker6 self-send verification body");
        assert!(got2.snippet_text.contains("worker6 self-send"));
        assert_eq!(store.get_message(ids[2]).unwrap().unwrap().body_text, clean, "普通正文零变形");
        assert_eq!(store.get_message(ids[3]).unwrap().unwrap().body_text, gbk_b64, "GBK 候选不本地猜");
        // 旧远端核验候选查询：两封已修复行退出候选，仅剩 GBK 一行
        let cand = store.list_legacy_base64_body_candidates(acc).unwrap();
        assert_eq!(cand.len(), 1);
        assert_eq!(cand[0].0, ids[3]);
        // 幂等：meta legacy_base64_local_decode=v1
        assert_eq!(store.migrate_legacy_base64_bodies().unwrap(), 0);
        assert_eq!(store.meta_get("legacy_base64_local_decode").unwrap().as_deref(), Some("v1"));
    }

    #[test]
    fn r006w6_list_threads_repairs_legacy_source_snippet() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store.upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();
        
// 存量形态：body_text 与 snippet 都是源文（W4 入库派生）
        
// base64("重点段落正文，无乱码") = 6YeN54K55q616JC95q2j5paH77yM5peg5Lmx56CB
        let source = "--B7x\r\nContent-Type: text/plain; charset=\"utf-8\"\r\n\
                      Content-Transfer-Encoding: base64\r\n\r\n6YeN54K55q616JC95q2j5paH77yM5peg5Lmx56CB\r\n--B7x--\r\n";
        let legacy_snippet: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
        let m = NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: 5,
            uidvalidity: 42,
            message_id: "<legacy-snippet@x>".into(),
            subject: Some("会话投影邮件".into()),
            from_text: "a@b.c".into(),
            body_text: source.to_string(),
            snippet_text: legacy_snippet,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        store.insert_message(&m).unwrap();
        
// 不跑 migrate_legacy_bodies（模拟迁移前读取兜底路径）
        let rows = store.list_threads(acc, None, 0, 10).unwrap();
        assert_eq!(rows.len(), 1);
        let t = &rows[0];
        assert!(
            !t.snippet.contains("B7x") && !t.snippet.contains("Content-Transfer-Encoding"),
            "列表 snippet 已修复（无 boundary/CTE）: {}",
            t.snippet
        );
        assert!(t.snippet.contains("重点段落正文"), "snippet 来自解析正文: {}", t.snippet);
    }
    #[test]
    fn r013_diag_helpers_return_shapes() {
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let counts = store.table_row_counts().unwrap();
        assert!(counts.iter().any(|(n, _)| n == "message"), "诊断覆盖 message 表");
        assert!(counts.iter().any(|(n, _)| n == "meta"));
        let (tok, body, ratio) = store.fts_inflation_ratio().unwrap();
        assert_eq!((tok, body), (0, 0));
        assert!(ratio >= 0.0);
        let (pages, size) = store.db_page_stats().unwrap();
        assert!(pages > 0 && size > 0);
        
// 内存库（非 WAL 文件态）checkpoint 调用不 panic（文件库行为由
        
// tests/diag_fixture_test.rs 锁定 TRUNCATE 归零）
        let _ = store.checkpoint_wal_truncate();
    }
    
// W7（R-20261203-015 真实库实证）：v2 幂等锁死解除 + 嵌套 multipart 迁移落地
    
// + has_attachments 回填（R-016 存量）。v2 版迁移因一层拆分不递归对嵌套形态
    
// 0 行重写即锁死（用户 真实库 12 封永久未迁移的根因）；v3 重跑必须落地。
    #[test]
    fn r007w7_migrate_v2_lock_released_and_nested_fixture_migrates() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store.upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();
        
// 用户 真实库同构嵌套源文（mixed〔alternative(plain base64) + octet-stream〕）
        let outer = "----=_NP_OUT";
        let inner = "----=_NP_IN";
        let nested = format!(
            "--{outer}\r\nContent-Type: multipart/alternative;\r\n \tboundary=\"{inner}\"\r\n\r\n\
             --{inner}\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n\
             {0}\r\n--{inner}--\r\n\
             --{outer}\r\nContent-Type: application/octet-stream; name=\"app.apk\"\r\n\
             Content-Disposition: attachment; filename=\"app.apk\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             {1}\r\n--{outer}--\r\n",
            {
                use base64::Engine as _;
                base64::engine::general_purpose::STANDARD.encode("嵌套正文中文内容确认".as_bytes())
            },
            {
                use base64::Engine as _;
                base64::engine::general_purpose::STANDARD.encode([7u8; 256])
            },
        );
        let m = NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid: 9,
            uidvalidity: 42,
            message_id: "<nested@x>".into(),
            subject: Some("嵌套存量".into()),
            from_text: "a@b.c".into(),
            body_text: nested,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        let id = match store.insert_message(&m).unwrap() {
            crate::InsertOutcome::Inserted(id) => id,
            _ => panic!("insert"),
        };
        
// 预置 v2 锁（真实库实证状态）：v2 版迁移对该形态 0 行 + 锁死；
        
// v3 检查不等 v2 → 必须重跑并落地
        store.meta_set("legacy_body_reparse", "v2").unwrap();
        let n = store.migrate_legacy_bodies().unwrap();
        assert_eq!(n, 1, "v2 锁解除：嵌套源文必须落地迁移");
        let got = store.get_message(id).unwrap().unwrap();
        assert!(got.body_text.contains("嵌套正文中文内容确认"), "递归展平正文: {:?}", got.body_text);
        assert!(
            !got.body_text.contains("NP_") && !got.body_text.contains("Content-Type"),
            "无源文残留: {:?}",
            got.body_text
        );
        assert!(got.body_text.len() < 200, "附件二进制未拼入正文: len={}", got.body_text.len());
        assert!(got.has_attachments, "R-016 存量回填：附件邮件 has_attachments=true");
        assert_eq!(store.meta_get("legacy_body_reparse").unwrap().as_deref(), Some("v3"), "幂等键升级 v3");
        assert_eq!(store.migrate_legacy_bodies().unwrap(), 0, "v3 幂等：二次 0 行");
    }
    
// W11 R-20261204-013：会话/搜索计数（分页条「共 Z 条」数据面）——
    
// list_threads 同口径账号 count；W14 R-036：folder 过滤同步（Some = 仅含
    
// 该文件夹邮件的会话）。搜索计数 = FTS 命中会话去重（上限 5000）。
    #[test]
    fn r013w11_count_threads_and_search() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let inbox = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        let arch = store
            .upsert_folder(acc, "Archive", "归档", Some(jmail_model::SpecialUse::Archive), 1)
            .unwrap();
        let mk_in = |uid: i64, mid: &str, subject: &str, body: &str| NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: inbox,
            uid,
            uidvalidity: 42,
            message_id: format!("<{mid}>"),
            subject: Some(subject.into()),
            from_text: "a@b.c".into(),
            body_text: body.into(),
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        store.insert_message(&mk_in(1, "c1@x", "域名到期通知", "您的域名即将到期")).unwrap();
        store.insert_message(&mk_in(2, "c2@x", "欢迎加入", "欢迎使用本服务")).unwrap();
        store.insert_message(&mk_in(3, "c3@x", "再次提醒域名续费", "域名续费链接如下")).unwrap();
        
// W14 R-036：归档文件夹一封（同会话语义不同 folder→独立 thread）
        let mk_arc = mk_in(1, "a1@x", "归档邮件", "已归档的域名相关邮件");
        let m_arc = NewMessage { folder_id: arch, ..mk_arc };
        store.insert_message(&m_arc).unwrap();
        assert_eq!(store.count_threads(acc, None).unwrap(), 4, "账号全量（folder=None）");
        assert_eq!(
            store.count_threads(acc, Some(inbox)).unwrap(),
            3,
            "INBOX 过滤计数（归档夹不计入）"
        );
        assert_eq!(store.count_threads(acc, Some(arch)).unwrap(), 1, "归档夹计数");
        
// list_threads folder 过滤同步断言
        assert_eq!(store.list_threads(acc, None, 0, 50).unwrap().len(), 4);
        assert_eq!(store.list_threads(acc, Some(inbox), 0, 50).unwrap().len(), 3);
        assert_eq!(store.list_threads(acc, Some(arch), 0, 50).unwrap().len(), 1);
        assert_eq!(store.count_threads(acc + 999, None).unwrap(), 0, "他账号为 0");
        
// 搜索计数：域名 → 两封命中（两个会话）；不命中词 → 0
        let expr = crate::compile_match_query("域名").expect("expr");
        assert_eq!(store.count_search_threads(&expr, Some(acc)).unwrap(), 3, "搜索去重计数（含归档）");
        let none = crate::compile_match_query("不存在词xyzq").expect("expr2");
        assert_eq!(store.count_search_threads(&none, Some(acc)).unwrap(), 0, "零命中");
    }
    
// W14 R-037：CSS 残留一次性清洗迁移（第三轮根治）——粘连形态 fixture
    
// （`:rootbody,a:link` 无大括号紧邻——旧检测漏报形态）→ migrate_css_residue
    
// 回写 body_text/snippet 零残留 + meta 幂等。
    #[test]
    fn r037w14_css_residue_migration() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        
// 用户 W13 终版同构粘连形态（无大括号紧邻 + 正文混排）
        let dirty = ":rootbody,a:link{padding:0}body{margin:0;background:#f1f1f1}\
                     a:link,a:visited{color:#2563eb;text-decoration:underline}\
                     尊敬的会员您好 您的域名即将到期";
        store
            .insert_message(&NewMessage {
                uuid: new_ulid(),
                account_id: acc,
                folder_id: fid,
                uid: 1,
                uidvalidity: 42,
                message_id: "<css1@x>".into(),
                subject: Some("域名通知".into()),
                from_text: "a@b.c".into(),
                snippet_text: crate::dao::derive_snippet(dirty),
                body_text: dirty.into(),
                fetch_state: FetchState::Full,
                ..Default::default()
            })
            .unwrap();
        let n = store.migrate_css_residue().unwrap();
        assert_eq!(n, 1, "一封 CSS 残留被清洗回写");
        let got = store
            .list_messages(fid, 0, 10)
            .unwrap()
            .into_iter()
            .next()
            .expect("message");
        assert!(
            !jmail_mail::has_denied_blocks(&got.body_text),
            "清洗后零 CSS 特征: {:?}",
            got.body_text
        );
        assert!(got.body_text.contains("域名"), "正文保留: {:?}", got.body_text);
        assert!(
            !got.snippet_text.contains(":root") && !got.snippet_text.contains("a:link"),
            "snippet 已重算干净: {:?}",
            got.snippet_text
        );
        assert_eq!(store.migrate_css_residue().unwrap(), 0, "v1 幂等：二次 0 行");
    }
    
// W14 R-044：搜索全字段——附件名命中并入（纯附件名搜索场景）。
    #[test]
    fn r044w14_search_by_attachment_name() {
        use crate::{NewAccountInput, NewMessage};
        use jmail_model::{AuthType, FetchState, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        store
            .insert_message(&NewMessage {
                uuid: new_ulid(),
                account_id: acc,
                folder_id: fid,
                uid: 1,
                uidvalidity: 42,
                message_id: "<att1@x>".into(),
                subject: Some("季度报表".into()),
                from_text: "boss@corp.test".into(),
                body_text: "见附件".into(),
                fetch_state: FetchState::Full,
                ..Default::default()
            })
            .unwrap();
        let id = match store.list_messages(fid, 0, 1).unwrap().first() {
            Some(m) => m.id,
            None => panic!("message"),
        };
        let atts = jmail_mail::extract_attachments(
            b"Content-Type: application/pdf; name=\"report.pdf\"\r\n\
              Content-Disposition: attachment; filename=\"report.pdf\"\r\n\r\ndata",
        );
        store.replace_attachments(id, &atts).unwrap();
        
// 纯附件名搜索（正文/主题零命中该词）→ 附件名命中流兜底
        let expr = crate::compile_match_query("report").expect("expr");
        assert!(
            store.count_search_threads(&expr, Some(acc)).unwrap() >= 1,
            "附件名搜索命中"
        );
    }
    
// W14 R-053：EML 导入回归——insert_imported_eml 走 insert_message 统一入口
    
//（thread_for 会话归并 + snippet/fts 派生；修复前手写 INSERT 缺 thread_id
    
// 触发 NOT NULL 约束全量失败）。
    #[test]
    fn r053w14_eml_import_creates_thread_and_message() {
        use crate::NewAccountInput;
        use jmail_model::{AuthType, Provider, Security};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        
// 自制 RFC822 EML（含主题/正文/引用头）
        let eml = "Message-ID: <imp1@x>\r\n\
                   From: Sender <s@example.test>\r\n\
                   To: me@local.test\r\n\
                   Subject: 导入测试邮件\r\n\
                   Date: Fri, 4 Dec 2026 06:00:00 +0000\r\n\
                   \r\n\
                   这是导入的正文内容（域名相关）。";
        let id = store
            .insert_imported_eml(acc, fid, eml.as_bytes())
            .expect("import ok");
        
// 消息落库且已读（SEEN），thread_id 非空（R-053 修复核心断言）
        let m = store.get_message(id).unwrap().expect("message row");
        assert!(m.flags & 1 != 0, "导入即已读");
        assert!(m.thread_id > 0, "thread_id 必须由 insert_message 归并分配（R-053 核心断言）");
        
// 会话落库（thread_for 归并）且 list_threads 可见
        let threads = store.list_threads(acc, Some(fid), 0, 10).unwrap();
        assert_eq!(threads.len(), 1, "导入邮件会话可见");
        assert!(
            threads[0].snippet.contains("导入") || threads[0].snippet.contains("正文"),
            "snippet 派生: {:?}",
            threads[0].snippet
        );
        
// 重复导入（同 Message-ID + 同 folder/uid 序）→ 不崩溃（去重或新行均可）
        let id2 = store.insert_imported_eml(acc, fid, eml.as_bytes()).expect("import again");
        let _ = id2;
    }

    // ── W21（R-20261204-068 / 061 / 066）────────────────────────────────────

    /// 测试账户辅助（W21 共用）。
    fn test_account(store: &Store) -> i64 {
        use crate::NewAccountInput;
        use jmail_model::{AuthType, Provider, Security};
        store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account")
    }

    /// R-068 ①写权分离：同步 upsert 同名夹带新 display → 用户 display 保持。
    #[test]
    fn r068w21_upsert_never_overwrites_display_name() {
        use jmail_model::{SpecialUse};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let fid = store
            .upsert_folder(acc, "INBOX", "我的收件箱", Some(SpecialUse::Inbox), 0)
            .unwrap();
        // 模拟同步 LIST upsert：远端事实通道传解码名「收件箱」
        store
            .upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0)
            .unwrap();
        let f = store.get_folder(fid).unwrap().expect("folder");
        assert_eq!(f.display_name, "我的收件箱", "同步 upsert 永不覆盖用户映射名");
        // 非 special_use 夹同理
        let fid2 = store.upsert_folder(acc, "&UXZO1mWHTvZZOQ-", "其他文件夹", None, 1).unwrap();
        store.upsert_folder(acc, "&UXZO1mWHTvZZOQ-", "其他文件夹2", None, 1).unwrap();
        let f2 = store.get_folder(fid2).unwrap().expect("folder2");
        assert_eq!(f2.display_name, "其他文件夹");
    }

    /// R-068 ②③：映射保存后同步 upsert 不动；新夹 INSERT 兜底解码；
    /// 空白/原编码存量 repair 幂等修复。
    #[test]
    fn r068w21_mapping_kept_and_repair_backfills_decode() {
        use jmail_model::{SpecialUse};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0)
            .unwrap();
        // 用户映射显式写中文（set_folder_special_use 是用户显式写入通道）
        store
            .set_folder_special_use(fid, Some(SpecialUse::Inbox), Some("我的收件箱"))
            .unwrap();
        // 同步 upsert（远端事实）→ display 保持
        store.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
        let f = store.get_folder(fid).unwrap().expect("folder");
        assert_eq!(f.display_name, "我的收件箱", "映射保存后同步收取中文永不变英文");
        // 新夹 INSERT：display 由同步兜底解码（engine 传解码值，R-062 宽容形态）
        let fid3 = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "其他文件夹/短信通知", None, 2)
            .unwrap();
        let f3 = store.get_folder(fid3).unwrap().expect("folder3");
        assert_eq!(f3.display_name, "其他文件夹/短信通知", "新夹 INSERT 兜底");
        // 存量修复：空白 display + 原编码形态 → repair 解码兜底
        store
            .conn
            .execute("UPDATE folder SET display_name = '' WHERE id = ?1", [fid3])
            .unwrap();
        store
            .conn
            .execute("UPDATE folder SET display_name = remote_name WHERE id = ?1", [fid])
            .unwrap();
        let n = store.repair_folder_display_names().unwrap();
        assert!(n >= 1, "空白行需修复: {n}");
        let f3r = store.get_folder(fid3).unwrap().expect("f3");
        assert_eq!(f3r.display_name, "其他文件夹/短信通知", "空白行 repair 解码兜底");
        let fr = store.get_folder(fid).unwrap().expect("f");
        assert_eq!(fr.display_name, "INBOX", "display==remote_name（纯 ASCII）repair 不动");
        // 幂等：二次 0 行
        assert_eq!(store.repair_folder_display_names().unwrap(), 0, "repair 幂等");
    }

    /// R-061：同 special_use 双行（远端 Archive 行 + 历史重复行）→ 合并后
    /// 单行、消息全保留、不误伤 orphaned。
    #[test]
    fn r061w21_archive_duplicate_merge_keeps_all_messages() {
        use crate::{NewMessage};
        use jmail_model::{FetchState, SpecialUse};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        // 远端归档行（is_synced=1，uidvalidity=远端真值）
        let remote_fid = store
            .upsert_folder(acc, "Archive", "邮件归档", Some(SpecialUse::Archive), 5)
            .unwrap();
        store
            .conn
            .execute(
                "UPDATE folder SET uidvalidity = 1586917352, is_synced = 1 WHERE id = ?1",
                [remote_fid],
            )
            .unwrap();
        // 历史重复形态：另一 remote_name、uidvalidity=1 虚拟代
        let local_fid = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&kK5O9l9SaGM-", "归档", Some(SpecialUse::Archive), 6)
            .unwrap();
        let mk = |folder: i64, mid: &str| NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: folder,
            uid: 1,
            uidvalidity: if folder == remote_fid { 1586917352 } else { 1 },
            message_id: mid.into(),
            subject: Some("t".into()),
            from_text: "a@b.c".into(),
            body_text: "body".into(),
            received_at: 1,
            flags: 1,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        store.insert_message(&mk(remote_fid, "<a@x>")).unwrap();
        store.insert_message(&mk(local_fid, "<b@x>")).unwrap();
        // 合并（keep=远端行）
        let moved = store.merge_folders(remote_fid, local_fid).unwrap();
        assert_eq!(moved, 1, "重复行邮件并入保留行");
        assert!(store.get_folder(local_fid).unwrap().is_none(), "重复行已删");
        let msgs = store.list_messages(remote_fid, 0, 10).unwrap();
        assert_eq!(msgs.len(), 2, "两封邮件都在保留行（不误伤）");
        assert_eq!(
            store
                .conn
                .query_row::<i64, _, _>(
                    "SELECT COUNT(*) FROM folder WHERE account_id = ?1 AND special_use = 'archive'",
                    [acc],
                    |r| r.get(0),
                )
                .unwrap(),
            1,
            "归档仅剩单行"
        );
    }

    /// R-066：list_threads 投影 starred（列表场景 FLAGGED 位 → 布尔）。
    #[test]
    fn r066w21_list_threads_starred_projection() {
        use crate::{NewMessage};
        use jmail_model::{FetchState, msg_flags};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        let mk = |uid: i64, mid: &str, flags: i64| NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid,
            uidvalidity: 42,
            message_id: mid.into(),
            subject: Some("t".into()),
            from_text: "a@b.c".into(),
            body_text: "body".into(),
            received_at: uid,
            flags,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        store.insert_message(&mk(1, "<s1@x>", msg_flags::SEEN | msg_flags::FLAGGED)).unwrap();
        let mut m2 = mk(2, "<s2@x>", msg_flags::SEEN);
        m2.subject = Some("t2-不同会话".into());
        store.insert_message(&m2).unwrap();
        let threads = store.list_threads(acc, None, 0, 10).unwrap();
        assert_eq!(threads.len(), 2);
        let starred_row = threads.iter().find(|t| t.flags & msg_flags::FLAGGED != 0);
        assert!(starred_row.is_some(), "FLAGGED 行存在");
        assert!(starred_row.unwrap().starred, "starred 投影=true");
        let plain = threads.iter().find(|t| t.flags & msg_flags::FLAGGED == 0);
        assert!(!plain.unwrap().starred, "starred 投影=false");
    }

    /// R-063 端到端：正文含 namepool（整词 token）→ 搜「name」前缀命中、
    /// 多关键词 AND 保持、中文不受影响。
    #[test]
    fn r063w21_search_name_prefix_hits_namepool() {
        use crate::{NewMessage};
        use jmail_model::{FetchState, msg_flags};
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let fid = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        let mk = |uid: i64, mid: &str, subj: &str, body: &str| NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: fid,
            uid,
            uidvalidity: 42,
            message_id: mid.into(),
            subject: Some(subj.into()),
            from_text: "a@b.c".into(),
            body_text: body.into(),
            received_at: uid,
            flags: msg_flags::SEEN,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        // 用户 复测同构：正文多处 namepool/name，搜 name 零命中（缺陷）→ 前缀命中（修复）
        store.insert_message(&mk(1, "<n1@x>", "域名续费提醒", "您的 namepool 账户列表如下，name 字段请核对")).unwrap();
        store.insert_message(&mk(2, "<n2@x>", "验证码", "您的验证码是482913")).unwrap();
        let hits = store.search_threads(&crate::compile_match_query("name").unwrap(), Some(acc), 0, 10).unwrap();
        assert_eq!(hits.len(), 1, "搜 name → namepool 邮件命中");
        assert_eq!(hits[0].subject.as_deref(), Some("域名续费提醒"));
        // 多关键词 AND：name 验证码 → 两封各自命中其一词，无交集 → 0
        let hits_and = store.search_threads(&crate::compile_match_query("name 验证码").unwrap(), Some(acc), 0, 10).unwrap();
        assert_eq!(hits_and.len(), 0, "AND 语义保持（无同时含两词文档）");
        // 中文搜索正常（bigram 精确短语）
        let hits_cjk = store.search_threads(&crate::compile_match_query("验证码").unwrap(), Some(acc), 0, 10).unwrap();
        assert_eq!(hits_cjk.len(), 1, "中文搜索不受前缀改动影响");
    }

    /// R-20261204-069（P0）：五默认夹在归档去重全链路下必须存活。
    /// 复现 用户 真库形态：五默认夹（is_protected=1，QQ 形态 remote_name）+
    /// 历史双归档行 + NULL special_use 行 + 嵌套子夹 → dedupe + LIST 合并
    /// 分支跑满 → 五默认夹齐全、双归档归一、双向不误伤。
    #[test]
    fn r069w21_default_folders_survive_archive_dedupe() {
        use crate::NewMessage;
        use jmail_model::{FetchState, SpecialUse, msg_flags};
        use rusqlite::OptionalExtension;
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        // 五默认夹（is_protected=1；special_use 各异）
        let defaults = [
            ("INBOX", "收件箱", SpecialUse::Inbox),
            ("Drafts", "草稿箱", SpecialUse::Drafts),
            ("Sent Messages", "已发送", SpecialUse::Sent),
            ("Deleted Messages", "已删除", SpecialUse::Trash),
            ("Junk", "垃圾邮件", SpecialUse::Junk),
        ];
        for (i, (rn, dn, su)) in defaults.iter().enumerate() {
            let id = store.upsert_folder(acc, rn, dn, Some(*su), i as i64).unwrap();
            store
                .conn
                .execute("UPDATE folder SET is_protected = 1 WHERE id = ?1", [id])
                .unwrap();
        }
        // 历史双归档（远端行 + 本地映射行）+ 各一封邮件
        let arch_remote = store.upsert_folder(acc, "Archive", "邮件归档", Some(SpecialUse::Archive), 5).unwrap();
        let arch_local = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&kK5O9l9SaGM-", "归档", Some(SpecialUse::Archive), 6)
            .unwrap();
        store.conn.execute("UPDATE folder SET uidvalidity = 1586917352, is_synced = 1 WHERE id = ?1", [arch_remote]).unwrap();
        let mk = |folder: i64, uid: i64, uv: i64, mid: &str| NewMessage {
            uuid: new_ulid(),
            account_id: acc,
            folder_id: folder,
            uid,
            uidvalidity: uv,
            message_id: mid.into(),
            subject: Some("t".into()),
            from_text: "a@b.c".into(),
            body_text: "body".into(),
            received_at: 1,
            flags: msg_flags::SEEN,
            fetch_state: FetchState::Full,
            ..Default::default()
        };
        store.insert_message(&mk(arch_remote, 1, 1586917352, "<a1@x>")).unwrap();
        store.insert_message(&mk(arch_local, 1, 1, "<a2@x>")).unwrap();
        // 五默认夹各一封邮件（误合并则可见数变化）
        for (i, (rn, _, _)) in defaults.iter().enumerate() {
            let id: i64 = store
                .conn
                .query_row("SELECT id FROM folder WHERE account_id = ?1 AND remote_name = ?2", rusqlite::params![acc, rn], |r| r.get(0))
                .unwrap();
            store.insert_message(&mk(id, 100 + i as i64, 42, &format!("<m{i}@x>"))).unwrap();
        }
        // NULL special_use 行 + 嵌套子夹（挂默认夹之一）
        let other = store.upsert_folder(acc, "&UXZO1mWHTvZZOQ-", "其他文件夹", None, 7).unwrap();
        let kid = store.upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "其他文件夹/短信通知", None, 8).unwrap();
        store.conn.execute("UPDATE folder SET parent_id = ?2 WHERE id = ?1", rusqlite::params![kid, other]).unwrap();

        // ① full_sync 开头路径：dedupe
        let merged = store.dedupe_special_use_folders(acc).unwrap();
        assert_eq!(merged, 1, "仅归档行被合并");
        for (rn, dn, su) in &defaults {
            let f = store
                .conn
                .query_row(
                    "SELECT display_name, special_use, is_protected FROM folder \
                     WHERE account_id = ?1 AND remote_name = ?2",
                    rusqlite::params![acc, rn],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)),
                )
                .optional()
                .unwrap()
                .unwrap_or_else(|| panic!("默认夹 {rn} 被误删"));
            assert_eq!(f.0, *dn, "默认夹 {rn} display 不变");
            assert_eq!(f.1.as_deref(), Some(su.as_str()), "默认夹 {rn} special_use 不变");
            assert_eq!(f.2, 1, "默认夹 {rn} is_protected 保持");
            let n: i64 = store
                .conn
                .query_row("SELECT COUNT(*) FROM message WHERE folder_id = (SELECT id FROM folder WHERE remote_name = ?1 AND account_id = ?2) AND orphaned = 0", rusqlite::params![rn, acc], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "默认夹 {rn} 邮件保留");
        }
        // 双归档归一
        let arch_n: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM folder WHERE account_id = ?1 AND special_use = 'archive'", [acc], |r| r.get(0))
            .unwrap();
        assert_eq!(arch_n, 1, "归档仅剩单行");
        let arch_msgs: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM message WHERE folder_id = ?1 AND orphaned = 0", [arch_remote], |r| r.get(0))
            .unwrap();
        assert_eq!(arch_msgs, 2, "两封归档邮件并入保留行");

        // ② LIST 循环路径：逐夹 upsert + 同 special_use 合并（engine 同构）
        let list = [
            ("INBOX", Some(SpecialUse::Inbox)),
            ("Drafts", Some(SpecialUse::Drafts)),
            ("Sent Messages", Some(SpecialUse::Sent)),
            ("Deleted Messages", Some(SpecialUse::Trash)),
            ("Junk", Some(SpecialUse::Junk)),
            ("Archive", Some(SpecialUse::Archive)),
            ("&UXZO1mWHTvZZOQ-", None),
        ];
        for (i, (rn, su)) in list.iter().enumerate() {
            let fid = store.upsert_folder(acc, rn, "x", *su, i as i64).unwrap();
            if let Some(u) = su {
                let others = store
                    .list_other_folder_ids_by_special_use(acc, *u, fid)
                    .unwrap();
                for dup in others {
                    store.merge_folders(fid, dup).unwrap();
                }
            }
        }
        for (rn, dn, su) in &defaults {
            let f = store
                .conn
                .query_row(
                    "SELECT display_name, special_use, is_protected FROM folder \
                     WHERE account_id = ?1 AND remote_name = ?2",
                    rusqlite::params![acc, rn],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)),
                )
                .optional()
                .unwrap()
                .unwrap_or_else(|| panic!("LIST 合并后默认夹 {rn} 被误删"));
            assert_eq!(f.0, *dn, "LIST 合并后 {rn} display 不变");
            assert_eq!(f.1.as_deref(), Some(su.as_str()), "LIST 合并后 {rn} special_use 不变");
        }
        // 左栏投影完整：默认组 5 行可见
        let folders = store.list_folders(acc).unwrap();
        for (rn, dn, su) in &defaults {
            let hit = folders.iter().find(|f| &f.remote_name == rn).expect("默认夹在投影中");
            assert_eq!(&hit.display_name, dn);
            assert_eq!(hit.special_use.as_ref(), Some(su));
        }
    }

    /// R-20261204-069 保险丝：merge_folders 拒绝吞 is_protected 默认夹
    ///（白名单防御——即便上游误判也不允许删除默认夹）。
    #[test]
    fn r069w21_merge_rejects_protected_default_folder_as_drop() {
        use jmail_model::SpecialUse;
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let inbox = store.upsert_folder(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
        store.conn.execute("UPDATE folder SET is_protected = 1 WHERE id = ?1", [inbox]).unwrap();
        let arch = store.upsert_folder(acc, "Archive", "邮件归档", Some(SpecialUse::Archive), 1).unwrap();
        // 默认夹作为 drop（被吞方）→ 拒绝
        let err = store.merge_folders(arch, inbox).unwrap_err();
        assert!(matches!(err, crate::StoreError::Config(_)), "默认夹不可被合并删除: {err:?}");
        assert!(store.get_folder(inbox).unwrap().is_some(), "INBOX 仍在");
        // 默认夹作为 keep（吞方）→ 允许（正常归并语义不受影响）
        let dup = store.upsert_folder(acc, "INBOX-dup", "收件箱重复", Some(SpecialUse::Inbox), 2).unwrap();
        store.merge_folders(inbox, dup).unwrap();
        assert!(store.get_folder(dup).unwrap().is_none());
        assert!(store.get_folder(inbox).unwrap().is_some());
    }

    /// R-20261216 层级文件夹：upsert 写入 delimiter/parent_id/Noselect/Noinferiors，
    /// 自动全名 display 被叶名刷新，用户改名值保持不动。
    #[test]
    fn r20261216_upsert_folder_full_hierarchy_and_flags() {
        use jmail_model::SpecialUse;
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let inbox = store
            .upsert_folder_full(acc, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0, None, Some("."), true, false)
            .unwrap();
        // 模拟旧数据：普通夹 display 是整条 wire 全名
        let child = store
            .upsert_folder(acc, "INBOX.GitHub", "INBOX.GitHub", None, 1)
            .unwrap();
        // 新同步：叶名 + parent_id + delimiter + 可选的还原
        store
            .upsert_folder_full(
                acc,
                "INBOX.GitHub",
                "GitHub",
                None,
                1,
                Some(inbox),
                Some("."),
                true,
                false,
            )
            .unwrap();
        let f = store.get_folder(child).unwrap().unwrap();
        assert_eq!(f.display_name, "GitHub", "旧自动全名应刷新为叶名");
        assert_eq!(f.parent_id, Some(inbox));
        assert_eq!(f.delimiter.as_deref(), Some("."));
        assert!(f.is_selectable && !f.is_noinferiors);

        // 用户改名后同步不得覆盖
        store.rename_folder(child, "我的 GitHub", None).unwrap();
        store
            .upsert_folder_full(acc, "INBOX.GitHub", "GitHub", None, 1, Some(inbox), Some("."), true, false)
            .unwrap();
        assert_eq!(store.get_folder(child).unwrap().unwrap().display_name, "我的 GitHub");

        // Noselect 虚拟容器 + set_folder_parent + NIL 分隔符
        let virt = store
            .upsert_folder_full(acc, "Missing", "Missing", None, 2, None, Some("."), false, true)
            .unwrap();
        let leaf = store
            .upsert_folder_full(acc, "Missing.Deep", "Deep", None, 3, None, Some("."), true, false)
            .unwrap();
        store.set_folder_parent(leaf, Some(virt)).unwrap();
        let vf = store.get_folder(virt).unwrap().unwrap();
        assert!(!vf.is_selectable && vf.is_noinferiors);
        assert_eq!(store.get_folder(leaf).unwrap().unwrap().parent_id, Some(virt));

        let flat = store
            .upsert_folder_full(acc, "Flat", "Flat", None, 4, None, None, true, false)
            .unwrap();
        assert_eq!(store.get_folder(flat).unwrap().unwrap().delimiter, None);
        assert!(store.set_folder_parent(virt, Some(virt)).is_err(), "禁止自指父");
    }

    /// R-20261218：QQ 旧库全路径 display_name 归一化 + 根「其他文件夹」补父链。
    /// 旧库（0.8.13 前）行：display=解码全路径（其他文件夹/保留）、delimiter=NULL、
    /// parent_id=NULL —— 打开库即可修复，不等下一轮 sync。
    #[test]
    fn r20261218_repair_qq_fullpath_display_and_parent() {
        let store = Store::open_memory(&generate_db_key_hex()).unwrap();
        let acc = test_account(&store);
        let root = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-", "其他文件夹", None, 0)
            .unwrap();
        let keep = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&T911WQ-", "其他文件夹/保留", None, 1)
            .unwrap();
        let qqsub = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/QQ&kK5O9ouilgU-", "其他文件夹/QQ邮件订阅", None, 2)
            .unwrap();
        let sms = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "其他文件夹/短信通知", None, 3)
            .unwrap();
        let monitor = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/&dtFjpw-", "其他文件夹/监控", None, 4)
            .unwrap();
        let mail = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/oksmtp@yeah.net", "其他文件夹/oksmtp@yeah.net", None, 5)
            .unwrap();
        // 多级形态：其他文件夹/A（旧全名）→ 其他文件夹/A/B
        let a = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/A", "其他文件夹/A", None, 6)
            .unwrap();
        let b = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/A/B", "其他文件夹/A/B", None, 7)
            .unwrap();
        // 用户改名值：外层的 sync/修复都不得覆盖 display_name
        let custom = store
            .upsert_folder(acc, "&UXZO1mWHTvZZOQ-/Custom", "我的订阅", None, 8)
            .unwrap();
        // 无 "/" 前缀关系的夹保持平铺（NIL/普通名不误拆）
        let flat = store.upsert_folder(acc, "Flat", "Flat", None, 9).unwrap();
        let flat_child = store.upsert_folder(acc, "Flat.Child", "Flat.Child", None, 10).unwrap();
        let solo = store.upsert_folder(acc, "Solo/Name", "Solo/Name", None, 11).unwrap();

        let n = store.repair_folder_display_names().unwrap();
        assert!(n >= 15, "7 display + 8 parent 修复: {n}");
        let g = |id: i64| store.get_folder(id).unwrap().unwrap();

        assert_eq!(g(root).display_name, "其他文件夹");
        assert_eq!(g(root).parent_id, None);
        for (id, leaf) in [
            (keep, "保留"),
            (qqsub, "QQ邮件订阅"),
            (sms, "短信通知"),
            (monitor, "监控"),
            (mail, "oksmtp@yeah.net"),
            (a, "A"),
        ] {
            assert_eq!(g(id).display_name, leaf, "id={id} 叶名");
            assert_eq!(g(id).parent_id, Some(root), "id={id} 挂根「其他文件夹」");
        }
        // 多级：B 挂 A（不是拍平到根）
        assert_eq!(g(b).display_name, "B");
        assert_eq!(g(b).parent_id, Some(a));
        // 全路径协议名原样保留（SELECT/映射仍用 remote_name）
        assert_eq!(g(keep).remote_name, "&UXZO1mWHTvZZOQ-/&T911WQ-");
        assert_eq!(g(b).remote_name, "&UXZO1mWHTvZZOQ-/A/B");
        // 用户改名值不被 display 修复覆盖，但父链是远端事实可补
        assert_eq!(g(custom).display_name, "我的订阅");
        assert_eq!(g(custom).parent_id, Some(root));
        // 平铺夹不误拆
        assert_eq!(g(flat).display_name, "Flat");
        assert_eq!(g(flat).parent_id, None);
        assert_eq!(g(flat_child).display_name, "Flat.Child");
        assert_eq!(g(flat_child).parent_id, None);
        assert_eq!(g(solo).display_name, "Solo/Name");
        assert_eq!(g(solo).parent_id, None);
        // 幂等
        assert_eq!(store.repair_folder_display_names().unwrap(), 0, "repair 幂等");
    }
}
impl Store {
    /// 就地改库密钥（SQLCipher `PRAGMA rekey`）。
    ///
    /// R-20261211-027：跨端备份互导（docs/01 §2.2 M3 硬指标「同一 schema 版本，
    /// Android/鸿蒙备份包可互导」）。流程：用**源端** db_key 打开备份库 → rekey 成
    /// **接收端** db_key → 该库文件即可直接替换本机库（否则本机 key 打不开）。
    /// 失败语义：PRAGMA 报错即 Err，调用方须视为恢复失败并回滚。
    pub fn rekey(&self, new_db_key_hex: &str) -> Result<(), StoreError> {
        debug_assert_eq!(new_db_key_hex.len(), 64, "db_key 必须为 32B hex");
        self.conn
            .execute_batch(&format!("PRAGMA rekey = \"x'{new_db_key_hex}'\";"))?;
        Ok(())
    }
}