//! W21 五缺陷实证诊断（R-20261204-061/062/063/066/068）——快照库只读诊断。
//!
//! fixture：`core/tests/fixtures/real-snapshot/`（YG 真实库快照三件套，机密级：
//! 零正文粘贴，全部断言/输出使用计数与模式匹配；文件夹名为元数据可原样输出）。
//! fixture 不存在时（CI / 其他环境）打印 SKIP 后静默通过。
//!
//! 诊断三组：
//! ① R-061/R-068：folder 表归档重复行 + display_name 覆盖形态（原编码/空/重复）
//! ② R-062：「&d+1P4ZAad+U-」形态行 display_name/remote_name 原值（modified UTF-7 漏网实证）
//! ③ R-063：fts_tokens 空行统计 + 现有 MATCH "name" 零命中 vs 前缀 "name"* 命中对比

use std::path::{Path, PathBuf};

fn fixture_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("real-snapshot");
    let db = dir.join("jmail.db");
    let secrets = dir.join("secrets.enc");
    if db.exists() && secrets.exists() {
        Some(dir)
    } else {
        None
    }
}

#[cfg(windows)]
fn unwrap_db_key(dir: &Path) -> String {
    use jmail_crypto::SecretsFile;
    use jmail_platform::dpapi::{DpapiProvider, WindowsDpapiProvider};
    let f = SecretsFile::load(&dir.join("secrets.enc")).expect("secrets.enc load");
    let provider = WindowsDpapiProvider::new();
    let key = provider.unprotect(&f.wrapped_db_key).expect("dpapi unprotect");
    hex::encode(&key)
}

/// 快照三件套 → 一次性临时目录（原快照只读保留）。
fn stage_copy(dir: &Path, tag: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!(
        "jmail-w21-{tag}-{}-{}",
        std::process::id(),
        jmail_model::new_ulid()
    ));
    std::fs::create_dir_all(&tmp).expect("tmp dir");
    for name in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(name);
        if src.exists() {
            std::fs::copy(&src, tmp.join(name)).expect("copy snapshot file");
        }
    }
    std::fs::copy(dir.join("secrets.enc"), tmp.join("secrets.enc")).expect("copy secrets");
    tmp
}

/// ①② folder 表诊断：归档重复 + UTF-7 乱码行 + display_name 覆盖形态。
#[test]
#[cfg(windows)]
fn w21_snapshot_folder_diag() {
    let Some(dir) = fixture_dir() else {
        println!("SKIP: real-snapshot fixture 不存在（CI/非本机环境）");
        return;
    };
    let key_hex = unwrap_db_key(&dir);
    let tmp = stage_copy(&dir, "folder");
    let store = jmail_store::Store::open(&tmp.join("jmail.db"), &key_hex).expect("open staged snapshot");
    let conn = &store.conn;

    // 归档相关行全景（元数据行，可原样输出）
    println!("[061] ── folder 归档相关行 ──");
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, remote_name, COALESCE(special_use,''), display_name, uidvalidity, last_uid, is_synced \
                 FROM folder \
                 WHERE COALESCE(special_use,'') LIKE '%Archive%' \
                    OR display_name LIKE '%归档%' \
                    OR remote_name LIKE '%rchive%' \
                    OR remote_name LIKE '%&d+1P4ZAad+U-%' \
                 ORDER BY id",
            )
            .expect("061 prepare");
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .expect("061 q");
        let mut n = 0usize;
        for (id, rn, su, dn, uv, lu, synced) in rows.flatten() {
            n += 1;
            println!("[061] id={id} remote_name={rn:?} special_use={su:?} display={dn:?} uv={uv} last_uid={lu} synced={synced}");
        }
        println!("[061] 归档相关行总数={n}");
    }

    // 全 folder 行 special_use 分布与「同 special_use 多行」检查（R-068/061 重复面）
    {
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(special_use,'∅'), COUNT(*) FROM folder GROUP BY special_use ORDER BY 1",
            )
            .expect("su prepare");
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .expect("su q");
        println!("[061] ── special_use 分布 ──");
        for (su, n) in rows.flatten() {
            println!("[061] special_use={su:?} 行数={n}");
        }
    }

    // R-062：「&d+1P4ZAad+U-」形态行原值实证
    println!("[062] ── UTF-7 乱码行 ──");
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, remote_name, display_name FROM folder \
                 WHERE remote_name LIKE '%&%' OR display_name LIKE '%&%' \
                 ORDER BY id",
            )
            .expect("062 prepare");
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .expect("062 q");
        let mut n = 0usize;
        for (id, rn, dn) in rows.flatten() {
            let decoded_rn = jmail_mail::decode_modified_utf7(&rn);
            let decoded_dn = jmail_mail::decode_modified_utf7(&dn);
            n += 1;
            println!(
                "[062] id={id} remote_name={rn:?} display={dn:?} 解码(remote)={decoded_rn:?} 解码(display)={decoded_dn:?}"
            );
        }
        println!("[062] 含 & 行总数={n}");
    }

    // R-068：display_name == remote_name 且未解码形态统计（覆盖丢失面）
    {
        let (same_raw, empty_dn, total): (i64, i64, i64) = conn
            .query_row(
                "SELECT \
                 COALESCE(sum(display_name = remote_name AND remote_name LIKE '%&%'),0), \
                 COALESCE(sum(TRIM(display_name) = ''),0), \
                 COUNT(*) FROM folder",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .expect("068 stats");
        println!("[068] display==remote 且含&（未解码覆盖面）={same_raw} display空白={empty_dn} folder总行={total}");
    }

    drop(store);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// ③ 搜索诊断：fts_tokens 空行 + "name" 精确 vs "name"* 前缀命中对比。
#[test]
#[cfg(windows)]
fn w21_snapshot_search_diag() {
    let Some(dir) = fixture_dir() else {
        println!("SKIP: real-snapshot fixture 不存在（CI/非本机环境）");
        return;
    };
    let key_hex = unwrap_db_key(&dir);
    let tmp = stage_copy(&dir, "search");
    let store = jmail_store::Store::open(&tmp.join("jmail.db"), &key_hex).expect("open staged snapshot");
    let conn = &store.conn;

    // fts_tokens 空但有内容的存量行（R-063 ②存量索引缺口实证）
    let (empty_fts, empty_but_body, total): (i64, i64, i64) = conn
        .query_row(
            "SELECT \
             COALESCE(sum(fts_tokens = ''),0), \
             COALESCE(sum(fts_tokens = '' AND body_text != ''),0), \
             COUNT(*) FROM message WHERE orphaned = 0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("fts stats");
    println!("[063] fts_tokens空={empty_fts} 空且有正文={empty_but_body} 非orphaned总行={total}");

    // 现有查询（精确短语）vs 前缀查询命中对比（模式断言，零正文）
    let exact: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message_fts JOIN message m ON m.id = message_fts.rowid \
             WHERE message_fts MATCH ?1 AND m.orphaned = 0",
            ["\"name\""],
            |r| r.get(0),
        )
        .unwrap_or(-1);
    let prefix: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message_fts JOIN message m ON m.id = message_fts.rowid \
             WHERE message_fts MATCH ?1 AND m.orphaned = 0",
            ["\"name\"*"],
            |r| r.get(0),
        )
        .unwrap_or(-1);
    let like_body: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message WHERE orphaned = 0 AND body_text LIKE '%name%'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1);
    println!("[063] MATCH \"name\"精确={exact}  \"name\"*前缀={prefix}  body LIKE %name%={like_body}");

    // namepool token 形态确认（token 层面证据，非正文）
    let namepool_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM message WHERE orphaned = 0 AND fts_tokens LIKE '%namepool%'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1);
    println!("[063] 索引含 namepool token 的行={namepool_rows}");

    drop(store);
    let _ = std::fs::remove_dir_all(&tmp);
}
