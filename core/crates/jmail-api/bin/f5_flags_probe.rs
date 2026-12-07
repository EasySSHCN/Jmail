//! W35-F5：R-103① 未读徽章双 bug 只读取证（data-w35 冻结快照）。
//! 段1：id=45（uid=3371 W35红色测试邮件）flags/flags_changed_at/created_at 时间戳
//!       —— flags_changed_at 非 NULL ⇒ SEEN 由 set_message_flags（openThread）写入，
//!          入库链忠实；NULL 且 flags=1 ⇒ 入库即已读。
//! 段2：全夹 flags 分布 + folder_unread_counts 口径复算。
//! 段3：thread 投影错位取证（垃圾夹行 vs 账号级 last message）。
//! 段4：sync_op 队列残留。
//! 真库零写入（只读快照）。用法：f5_flags_probe <data_dir>
//! 输出目录：C:/jmail-selftest/evidence-w35/f5-snap

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    use std::path::PathBuf;

    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: f5_flags_probe <data_dir>");
        return 2;
    };
    let dir = std::path::Path::new(data_dir);
    let snap_dir = PathBuf::from("C:/jmail-selftest/evidence-w35/f5-snap");
    let _ = std::fs::remove_dir_all(&snap_dir);
    std::fs::create_dir_all(&snap_dir).expect("snapdir");
    for name in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(name);
        if src.exists() {
            let dst = snap_dir.join(name);
            std::fs::copy(&src, &dst).unwrap_or_else(|e| panic!("copy {name}: {e}"));
            println!("COPIED {name} -> {} ({} bytes)", dst.display(), std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0));
        }
    }
    let snap_db = snap_dir.join("jmail.db");

    let f = jmail_crypto::SecretsFile::load(&dir.join("secrets.enc")).expect("secrets");
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = provider.unprotect(&f.wrapped_db_key).expect("dpapi");
    let key_hex = hex::encode(&key);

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

    println!("== 段1：id=45 / uid=3371 取证 ==");
    let mut st = conn
        .prepare(
            "SELECT id, folder_id, uid, flags, flags_changed_at, created_at, updated_at, \
                    COALESCE(subject,''), orphaned FROM message WHERE id >= 43 ORDER BY id",
        )
        .unwrap();
    let rows: Vec<(i64, i64, i64, i64, Option<i64>, i64, i64, String, i64)> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                r.get(7)?, r.get(8)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (id, fid, uid, flags, fca, ca, ua, subj, orphaned) in &rows {
        println!(
            "MSG id={id} folder={fid} uid={uid} flags={flags} flags_changed_at={fca:?} \
             created_at={ca} updated_at={ua} orphaned={orphaned} subj={subj}",
        );
        if let Some(t) = fca {
            println!("   → SEEN写入延迟 = {} ms（created→flags_changed）", t - ca);
        }
    }

    println!("== 段2：全夹 flags 分布 ==");
    let mut st = conn
        .prepare(
            "SELECT f.id, f.display_name, COUNT(m.id), \
                    SUM(CASE WHEN (m.flags & 1) = 0 THEN 1 ELSE 0 END), \
                    SUM(CASE WHEN m.flags = 0 THEN 1 ELSE 0 END), \
                    SUM(CASE WHEN m.flags_changed_at IS NOT NULL THEN 1 ELSE 0 END) \
             FROM folder f LEFT JOIN message m ON m.folder_id = f.id AND m.orphaned = 0 \
             WHERE f.account_id = 1 GROUP BY f.id ORDER BY f.id",
        )
        .unwrap();
    let rows: Vec<(i64, String, i64, i64, i64, i64)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (fid, name, total, unread, f0, changed) in &rows {
        println!(
            "FOLDER id={fid} {name}: total={total} unread(SEEN清零)={unread} flags=0行={f0} flags_changed非空={changed}"
        );
    }

    println!("== 段2b：inbox(id=2) 全量行 flags/时间戳 ==");
    let mut st = conn
        .prepare(
            "SELECT id, uid, flags, flags_changed_at, created_at, COALESCE(subject,'') \
             FROM message WHERE folder_id = 2 AND orphaned = 0 ORDER BY uid DESC LIMIT 30",
        )
        .unwrap();
    let rows: Vec<(i64, i64, i64, Option<i64>, i64, String)> = st
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (id, uid, flags, fca, ca, subj) in &rows {
        println!(
            "INBOX id={id} uid={uid} flags={flags} flags_changed_at={fca:?} created_at={ca} subj={subj}"
        );
    }

    println!("== 段3：thread 投影错位取证 ==");
    let mut st = conn
        .prepare(
            "SELECT t.id, t.norm_subject, t.unread_count, \
                    (SELECT id FROM message WHERE thread_id = t.id AND orphaned = 0 \
                     ORDER BY received_at DESC, id DESC LIMIT 1) AS acct_last_mid, \
                    (SELECT flags FROM message WHERE thread_id = t.id AND orphaned = 0 \
                     ORDER BY received_at DESC, id DESC LIMIT 1) AS acct_last_flags, \
                    (SELECT id FROM message WHERE thread_id = t.id AND orphaned = 0 \
                       AND folder_id = 6 ORDER BY received_at DESC, id DESC LIMIT 1) AS junk_last_mid, \
                    (SELECT flags FROM message WHERE thread_id = t.id AND orphaned = 0 \
                       AND folder_id = 6 ORDER BY received_at DESC, id DESC LIMIT 1) AS junk_last_flags \
             FROM thread t \
             WHERE EXISTS(SELECT 1 FROM message m WHERE m.thread_id = t.id AND m.folder_id = 6 AND m.orphaned = 0) \
             ORDER BY t.id",
        )
        .unwrap();
    let rows: Vec<(i64, String, i64, Option<i64>, Option<i64>, Option<i64>, Option<i64>)> = st
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (tid, subj, unread, amid, aflags, jmid, jflags) in &rows {
        println!(
            "THREAD id={tid} unread={unread} 账号级last_mid={amid:?}(flags={aflags:?}) 垃圾夹内last_mid={jmid:?}(flags={jflags:?}) subj={subj}",
        );
    }

    println!("== 段4：sync_op 残留 ==");
    let mut st = conn
        .prepare(
            "SELECT id, account_id, folder_id, message_id, op_type, state, attempts, \
                    COALESCE(payload_json,''), created_at FROM sync_op ORDER BY id DESC LIMIT 20",
        )
        .unwrap();
    let rows: Vec<(i64, i64, Option<i64>, Option<i64>, String, String, i64, String, i64)> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                r.get(7)?, r.get(8)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (id, acc, fid, mid, op, state, att, payload, ca) in &rows {
        println!("OP id={id} acc={acc} folder={fid:?} msg={mid:?} {op} {state} attempts={att} at={ca} payload={payload}");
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
