//! R-20261204-099④：删夹 FOREIGN KEY 离线取证（W31 波专用，只读真库 + 快照上实跑）。
//!
//! 流程：copy jmail.db(+wal/shm) → 快照 → DPAPI 解 db_key → rusqlite 直连快照
//! （PRAGMA key）dump 完整 schema + 逐表 foreign_key_list + doomed 集引用行计数
//! → Store::open 快照 → plan_folder_delete → execute_folder_delete → 结果/错误
//! 输出。真库零写入（快照是复制品）。
//! 用法：w31_fk_probe <data_dir> <folder_id>（实例必须处于关闭状态）。

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    use std::path::PathBuf;

    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: w31_fk_probe <data_dir> <folder_id>");
        return 2;
    };
    let Some(fid) = args.get(2).and_then(|s| s.parse::<i64>().ok()) else {
        eprintln!("usage: w31_fk_probe <data_dir> <folder_id>");
        return 2;
    };
    let dir = std::path::Path::new(data_dir);
    let snap_dir = PathBuf::from("C:/jmail-selftest/evidence-w31/fk-snap");
    let _ = std::fs::remove_dir_all(&snap_dir);
    std::fs::create_dir_all(&snap_dir).expect("snapdir");
    for name in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(name);
        if src.exists() {
            let dst = snap_dir.join(name);
            std::fs::copy(&src, &dst).unwrap_or_else(|e| panic!("copy {name}: {e}"));
            println!("COPIED {name} -> {}", dst.display());
        }
    }
    let snap_db = snap_dir.join("jmail.db");

    // DPAPI 解 db_key
    let f = jmail_crypto::SecretsFile::load(&dir.join("secrets.enc")).expect("secrets");
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = provider.unprotect(&f.wrapped_db_key).expect("dpapi");
    let key_hex = hex::encode(&key);

    // ── 段1：rusqlite 直连 dump schema/FK 链/doomed 引用计数 ──
    {
        let conn = rusqlite::Connection::open(&snap_db).expect("open snap");
        conn.execute_batch(&format!(
            "PRAGMA key = \"x'{key_hex}'\"; PRAGMA cipher_page_size = 4096;"
        ))
        .expect("pragma key");
        let ok: String = conn
            .query_row("SELECT 'DECRYPT_OK'", [], |r| r.get(0))
            .unwrap_or_else(|e| format!("DECRYPT_FAIL {e}"));
        println!("DECRYPT: {ok}");
        if ok != "DECRYPT_OK" {
            return 3;
        }
        println!("== SQLITE_MASTER (tables/triggers/views) ==");
        let mut st = conn
            .prepare("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type, name")
            .unwrap();
        let rows: Vec<(String, String, String)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for (ty, name, sql) in &rows {
            let one = sql.replace('\n', " ");
            println!("{} {} :: {}", ty, name, &one.chars().take(400).collect::<String>());
        }
        println!("== FOREIGN_KEY_LIST per table ==");
        let tables: Vec<String> = rows
            .iter()
            .filter(|(ty, _, _)| ty == "table")
            .map(|(_, n, _)| n.clone())
            .collect();
        for t in &tables {
            let mut st = match conn.prepare(&format!("PRAGMA foreign_key_list(\"{t}\")")) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let mut hit = false;
            let map = |r: &rusqlite::Row| -> rusqlite::Result<(i64, String, String, String, String)> {
                Ok((
                    r.get::<_, i64>(1)?,   // seq
                    r.get::<_, String>(2)?, // table
                    r.get::<_, String>(3)?, // from
                    r.get::<_, String>(4)?, // to
                    r.get::<_, String>(6)?, // on_delete
                ))
            };
            let fks = st
                .query_map([], map)
                .map(|it| it.collect::<rusqlite::Result<Vec<_>>>().unwrap_or_default())
                .unwrap_or_default();
            for (seq, ptab, from, to, ondel) in &fks {
                hit = true;
                println!("FK {t}[{seq}] -> {ptab}({to}) from={from} on_delete={ondel}");
            }
            let _ = hit;
        }
        println!("== DOOMED REFERENCE COUNTS (folder_id={fid}) ==");
        // doomed 子树
        let mut doomed: Vec<i64> = vec![fid];
        {
            let mut i = 0usize;
            while i < doomed.len() {
                let mut st = conn
                    .prepare("SELECT id FROM folder WHERE parent_id = ?1")
                    .unwrap();
                let kids: Vec<i64> = st
                    .query_map(rusqlite::params![doomed[i]], |r| r.get(0))
                    .unwrap()
                    .collect::<rusqlite::Result<_>>()
                    .unwrap_or_default();
                doomed.extend(kids);
                i += 1;
            }
        }
        println!("DOOMED folder ids: {:?}", doomed);
        let ph = doomed.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let q = |label: &str, sql: String| {
            let n: i64 = conn
                .query_row(&sql, rusqlite::params_from_iter(doomed.iter()), |r| r.get(0))
                .unwrap_or(-1);
            println!("{label} = {n}");
        };
        q(
            "MSG_ROWS",
            format!("SELECT COUNT(*) FROM message WHERE folder_id IN ({ph})"),
        );
        q(
            "SYNCOP_BY_FOLDER",
            format!("SELECT COUNT(*) FROM sync_op WHERE folder_id IN ({ph})"),
        );
        q(
            "ATT_ROWS",
            format!(
                "SELECT COUNT(*) FROM attachment WHERE message_id IN (SELECT id FROM message WHERE folder_id IN ({ph}))"
            ),
        );
        q(
            "MLABEL_ROWS",
            format!(
                "SELECT COUNT(*) FROM message_label WHERE message_id IN (SELECT id FROM message WHERE folder_id IN ({ph}))"
            ),
        );
        q(
            "THREADS_TOUCHED",
            format!(
                "SELECT COUNT(DISTINCT thread_id) FROM message WHERE folder_id IN ({ph})"
            ),
        );
        q(
            "CHILD_PT_REFS",
            format!("SELECT COUNT(*) FROM folder WHERE parent_id IN ({ph})"),
        );
        // 悬挂引用探测（历史残留形态）
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM folder WHERE parent_id IS NOT NULL AND parent_id NOT IN (SELECT id FROM folder)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        println!("DANGLING parent_id rows = {n}");
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM message_label WHERE message_id NOT IN (SELECT id FROM message)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        println!("ORPHAN message_label rows = {n}");
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM attachment WHERE message_id NOT IN (SELECT id FROM message)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        println!("ORPHAN attachment rows = {n}");
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_op WHERE message_id IS NOT NULL AND message_id NOT IN (SELECT id FROM message)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        println!("ORPHAN sync_op.message_id rows = {n}");
        drop(st);
        drop(conn);
    }

    // ── 段2：Store::open 实跑 plan + execute ──
    println!("== STORE PLAN/EXECUTE ==");
    match jmail_store::Store::open(&snap_db, &key_hex) {
        Ok(store) => {
            match store.plan_folder_delete(fid) {
                Ok(plan) => {
                    println!(
                        "PLAN folder_ids={:?} remote_names={:?}",
                        plan.folder_ids, plan.remote_names
                    );
                    match store.execute_folder_delete(&plan.folder_ids) {
                        Ok(refs) => println!("EXEC_OK blob_refs={}", refs.len()),
                        Err(e) => println!("EXEC_ERR: {e}"),
                    }
                }
                Err(e) => println!("PLAN_ERR: {e}"),
            }
        }
        Err(e) => println!("STORE_OPEN_ERR: {e}"),
    }
    0
}

#[cfg(not(windows))]
fn main() {
    eprintln!("windows only");
}

#[cfg(windows)]
fn main() {
    std::process::exit(run());
}
