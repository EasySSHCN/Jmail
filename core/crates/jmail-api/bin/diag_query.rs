//! 只读诊断：打印 DB 里 thread / message / folder 的实际分布。
//!
//! 为什么需要它：`jmail.db` 是 SQLCipher 加密的，Python/sqlite3 打不开
//! （`file is not a database`）。要判断"同步说拉到 6 封但列表是空"这类问题，
//! 必须看真实行数与 folder_id 归属。
//!
//! **只读**：不 INSERT/UPDATE/DELETE，只在最后关连接。
//!
//! 用法：diag_query <data_dir>
//!   <data_dir> 下需有 jmail.db 与 secrets.enc，且 Jmail 实例已关闭。

use jmail_platform::dpapi::DpapiProvider;
use rusqlite::params;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: diag_query <data_dir>");
        std::process::exit(2);
    };
    let dir = std::path::Path::new(data_dir);
    let db_path = dir.join("jmail.db");
    let secrets_path = dir.join("secrets.enc");
    if !db_path.exists() || !secrets_path.exists() {
        eprintln!(
            "jmail.db / secrets.enc 缺失（须在首启生成后的 Jmail data 根执行，实例须已关闭）: {}",
            dir.display()
        );
        std::process::exit(2);
    }

    // DPAPI 解 db_key（仅本机同一 Windows 用户上下文有效）
    let f = match jmail_crypto::SecretsFile::load(&secrets_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("secrets.enc 读取失败: {e}");
            std::process::exit(3);
        }
    };
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = match provider.unprotect(&f.wrapped_db_key) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("DPAPI 解 db_key 失败: {e}");
            std::process::exit(4);
        }
    };
    let key_hex = key.iter().map(|b| format!("{b:02x}")).collect::<String>();

    let store = match jmail_store::Store::open(&db_path, &key_hex) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Store::open 失败: {e}");
            std::process::exit(5);
        }
    };

    println!("=== counts ===");
    for (label, sql) in [
        ("account", "SELECT COUNT(*) FROM account"),
        ("folder", "SELECT COUNT(*) FROM folder"),
        ("thread", "SELECT COUNT(*) FROM thread"),
        ("message", "SELECT COUNT(*) FROM message"),
        ("message_orphaned", "SELECT COUNT(*) FROM message WHERE orphaned = 1"),
        ("thread_with_zero_msg", "SELECT COUNT(*) FROM thread t WHERE NOT EXISTS(SELECT 1 FROM message m WHERE m.thread_id=t.id AND m.orphaned=0)"),
    ] {
        match store.conn.query_row(sql, [], |r| r.get::<_, i64>(0)) {
            Ok(n) => println!("  {label:22} = {n}"),
            Err(e) => println!("  {label:22} = ERR {e}"),
        }
    }

    println!("=== accounts ===");
    let mut st = store.conn.prepare("SELECT id, email, provider, auth_type FROM account ORDER BY id").unwrap();
    if let Ok(rows) = st.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1).unwrap_or_default(),
            r.get::<_, i64>(2).unwrap_or(-1), r.get::<_, i64>(3).unwrap_or(-1)))
    }) {
        for r in rows.flatten() {
            println!("  id={} email={} provider={} auth_type={}", r.0, r.1, r.2, r.3);
        }
    }
    drop(st);

    println!("=== folders ===");
    // 先看 folder 表有哪些列（不同版本 schema 不同，不硬编码）
    {
        let mut st = store.conn.prepare("PRAGMA table_info(folder)").unwrap();
        let cols: Vec<String> = st.query_map([], |r| r.get::<_, String>(1)).unwrap().flatten().collect();
        println!("  folder columns: {}", cols.join(", "));
    }
    let mut st = store.conn.prepare(
        "SELECT id, account_id, remote_name, COALESCE(special_use,'') FROM folder ORDER BY account_id, id",
    ).unwrap();
    if let Ok(rows) = st.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2).unwrap_or_default(),
            r.get::<_, String>(3).unwrap_or_default()))
    }) {
        for r in rows.flatten() {
            println!("  folder_id={} account={} remote_name='{}' special='{}'", r.0, r.1, r.2, r.3);
        }
    }
    drop(st);

    println!("=== messages by folder ===");
    let mut st = store.conn.prepare(
        "SELECT folder_id, COUNT(*), SUM(orphaned) FROM message GROUP BY folder_id ORDER BY COUNT(*) DESC",
    ).unwrap();
    if let Ok(rows) = st.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0)))
    }) {
        for r in rows.flatten() {
            println!("  folder_id={} msgs={} orphaned={}", r.0, r.1, r.2);
        }
    }
    drop(st);

    println!("=== sample threads (top 10) ===");
    let mut st = store.conn.prepare(
        "SELECT t.id, t.account_id, t.message_count, t.unread_count, t.last_at, COALESCE(t.norm_subject,'') FROM thread t ORDER BY t.last_at DESC LIMIT 10",
    ).unwrap();
    if let Ok(rows) = st.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5).unwrap_or_default()))
    }) {
        for r in rows.flatten() {
            println!("  thread={} account={} msgs={} unread={} last_at={} subject='{}'", r.0, r.1, r.2, r.3, r.4, r.5);
        }
    }
    drop(st);

    println!("=== list_threads(account=?, folder=NULL) 冒烟 ===");
    // 直接跑真实 SQL，看每个账号能返回多少行
    let mut st = store.conn.prepare("SELECT id FROM account ORDER BY id").unwrap();
    let accts: Vec<i64> = st.query_map([], |r| r.get::<_, i64>(0)).unwrap().flatten().collect();
    drop(st);
    for aid in accts {
        match store.conn.query_row(
            "SELECT COUNT(*) FROM ( \
               SELECT t.id FROM thread t \
               WHERE t.account_id = ?1 \
                 AND (t.snoozed_until IS NULL OR t.snoozed_until <= CAST(strftime('%s','now') AS INTEGER) * 1000) \
             )",
            params![aid],
            |r| r.get::<_, i64>(0),
        ) {
            Ok(n) => println!("  account={aid} 可见 thread 数 = {n}"),
            Err(e) => println!("  account={aid} ERR {e}"),
        }
    }


    println!("=== 按 folder 过滤的 list_threads 冒烟 ===");
    {
        let mut st = store.conn.prepare("SELECT id, remote_name FROM folder ORDER BY id").unwrap();
        let folders: Vec<(i64, String)> = st.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1).unwrap_or_default()))
        }).unwrap().flatten().collect();
        drop(st);
        for (fid, name) in folders {
            let sql = "SELECT COUNT(*) FROM thread t WHERE t.account_id = ?1 \
                       AND EXISTS(SELECT 1 FROM message mm WHERE mm.thread_id = t.id AND mm.folder_id = ?2 AND mm.orphaned = 0) \
                       AND (t.snoozed_until IS NULL OR t.snoozed_until <= CAST(strftime('%s','now') AS INTEGER) * 1000)";
            match store.conn.query_row(sql, params![1i64, fid], |r| r.get::<_, i64>(0)) {
                Ok(n) => println!("  folder_id={fid:<3} '{name}' -> thread 数 = {n}"),
                Err(e) => println!("  folder_id={fid} ERR {e}"),
            }
        }
    }
    println!("=== snoozed_until 分布 ===");
    match store.conn.query_row(
        "SELECT COUNT(*), SUM(CASE WHEN snoozed_until IS NOT NULL THEN 1 ELSE 0 END) FROM thread",
        [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0)))) {
        Ok((total, snoozed)) => println!("  thread 总数={total} 其中 snoozed 非空={snoozed}"),
        Err(e) => println!("  ERR {e}"),
    }
    println!("=== message.thread_id 是否都非空 ===");
    match store.conn.query_row("SELECT COUNT(*) FROM message WHERE thread_id IS NULL OR thread_id = 0", [], |r| r.get::<_, i64>(0)) {
        Ok(n) => println!("  thread_id 缺失的 message 数 = {n}"),
        Err(e) => println!("  ERR {e}"),
    }


    println!("=== message.flags 分布（bit3 = DELETED = 8）===");
    match store.conn.query_row(
        "SELECT COUNT(*), SUM(CASE WHEN (flags & 8) != 0 THEN 1 ELSE 0 END), \
                SUM(CASE WHEN (flags & 1) = 0 THEN 1 ELSE 0 END) FROM message",
        [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0), r.get::<_, Option<i64>>(2)?.unwrap_or(0)))) {
        Ok((total, del, unread)) => println!("  message 总数={total} 带DELETED位={del} 未读={unread}"),
        Err(e) => println!("  ERR {e}"),
    }
    println!("=== 每个 folder 里带 DELETED 位的 message 数 ===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT folder_id, COUNT(*), SUM(CASE WHEN (flags & 8) != 0 THEN 1 ELSE 0 END) FROM message GROUP BY folder_id ORDER BY folder_id") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0)))) {
            for r in rows.flatten() {
                println!("  folder_id={} msgs={} 带DELETED={}", r.0, r.1, r.2);
            }
        }
    }
    println!("=== flags 原始值分布 ===");
    if let Ok(mut st) = store.conn.prepare("SELECT flags, COUNT(*) FROM message GROUP BY flags ORDER BY COUNT(*) DESC LIMIT 10") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() {
                println!("  flags={} (0b{:07b}) count={}", r.0, r.0, r.1);
            }
        }
    }
    println!("=== 前端实际会看到的 thread（list_threads 结果 + DELETED 过滤）===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT t.id, COALESCE(m.flags,0) FROM thread t \
         LEFT JOIN message m ON m.id = (SELECT id FROM message WHERE thread_id=t.id AND orphaned=0 ORDER BY received_at DESC, id DESC LIMIT 1) \
         WHERE t.account_id=1 ORDER BY t.last_at DESC LIMIT 30") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
            let mut with_del = 0;
            let mut total = 0;
            for r in rows.flatten() {
                total += 1;
                if (r.1 & 8) != 0 { with_del += 1; }
            }
            println!("  thread 总数={total} 其中最新消息带 DELETED 位的={with_del} → 前端会显示 {} 条", total - with_del);
        }
    }


    println!("=== 直接调 store.list_threads（真实路径，会暴露解析错误）===");
    for (label, fid) in [("INBOX(2)", Some(2i64)), ("Sent(3)", Some(3i64)), ("全量(None)", None)] {
        match store.list_threads(1, fid, 0, 20) {
            Ok(rows) => println!("  {label:12} -> Ok, {} 条", rows.len()),
            Err(e) => println!("  {label:12} -> **ERR**: {e}"),
        }
    }
    println!("=== thread_summary 逐行解析（找出哪一行失败）===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT t.id, t.account_id, t.unread_count, t.message_count, t.is_pinned, t.is_muted, t.last_at, \
                COALESCE(m.id, 0), m.subject, m.from_text, m.snippet_text, COALESCE(m.flags, 0), \
                COALESCE(m.has_attachments, 0), \
                COALESCE(LENGTH(CAST(m.body_text AS BLOB)), 0) \
                  + COALESCE((SELECT SUM(size) FROM attachment WHERE message_id = m.id), 0) \
         FROM thread t \
         LEFT JOIN message m ON m.id = ( \
           SELECT id FROM message WHERE thread_id = t.id AND orphaned = 0 ORDER BY received_at DESC, id DESC LIMIT 1) \
         WHERE t.account_id = 1 ORDER BY t.is_pinned DESC, t.last_at DESC, t.id DESC LIMIT 30") {
        if let Ok(rows) = st.query_map([], |r| {
            // 逐列取，任一处失败就报出列名与类型
            let id: i64 = r.get(0)?;
            let aid: i64 = r.get(1)?;
            let unread: i64 = r.get(2)?;
            let mcount: i64 = r.get(3)?;
            let pinned: i64 = r.get(4)?;
            let muted: i64 = r.get(5)?;
            let last_at: i64 = r.get(6)?;
            let mid: i64 = r.get(7)?;
            let subj: Option<String> = r.get(8)?;
            let from: Option<String> = r.get(9)?;
            let snip: Option<String> = r.get(10)?;
            let flags: i64 = r.get(11)?;
            let att: i64 = r.get(12)?;
            let size: i64 = r.get(13)?;
            Ok((id, aid, unread, mcount, pinned, muted, last_at, mid, subj.is_some(), from.is_some(), snip.is_some(), flags, att, size))
        }) {
            let mut n = 0;
            for r in rows {
                match r {
                    Ok(v) => { n += 1; if n <= 3 { println!("    row ok: thread={} mid={} subj_present={} flags={} size={}", v.0, v.7, v.8, v.11, v.13); } }
                    Err(e) => println!("    **row ERR**: {e}"),
                }
            }
            println!("  成功解析 {n} 行");
        }
    }


    println!("=== list_accounts / get_account（账号列表空的根因）===");
    match store.list_accounts() {
        Ok(v) => {
            println!("  list_accounts -> Ok, {} 个", v.len());
            for a in &v { println!("    id={} email={:?} enabled={}", a.id, a.email, a.is_enabled); }
        }
        Err(e) => println!("  list_accounts -> **ERR**: {e}"),
    }
    match store.get_account(1) {
        Ok(Some(a)) => println!("  get_account(1) -> Some(email={:?}, enabled={})", a.email, a.is_enabled),
        Ok(None) => println!("  get_account(1) -> **None**（这就是账号列表空的直接原因）"),
        Err(e) => println!("  get_account(1) -> **ERR**: {e}"),
    }
    println!("=== account 表逐列取（找出哪列解析失败）===");
    if let Ok(mut st) = store.conn.prepare("PRAGMA table_info(account)") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?))) {
            for r in rows.flatten() { println!("    col {} {}", r.0, r.1); }
        }
    }
    if let Ok(mut st) = store.conn.prepare("SELECT * FROM account WHERE id = 1") {
        if let Ok(mut rows) = st.query([]) {
            if let Ok(Some(row)) = rows.next() {
                let n = row.as_ref().column_count();
                for i in 0..n {
                    let name = row.as_ref().column_name(i).unwrap_or("?").to_string();
                    let v = row.get_ref(i);
                    println!("    {name} = {:?}", v.map(|x| format!("{x:?}")).unwrap_or_else(|e| format!("ERR {e}")));
                }
            }
        }
    }


    println!("=== 未读邮件在哪（flags & 1 == 0）===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT m.id, m.folder_id, m.thread_id, m.flags, COALESCE(m.subject,''), COALESCE(m.from_text,'') \
         FROM message m WHERE (m.flags & 1) = 0 AND m.orphaned = 0 ORDER BY m.id") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?, r.get::<_, String>(4).unwrap_or_default(), r.get::<_, String>(5).unwrap_or_default()))) {
            let mut n = 0;
            for r in rows.flatten() {
                n += 1;
                println!("  msg_id={} folder_id={} thread_id={} flags={} subj='{}' from='{}'", r.0, r.1, r.2, r.3, r.4, r.5);
            }
            println!("  未读邮件共 {n} 封");
        }
    }
    println!("=== Sent(3) 里 thread 的 unread_count ===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT t.id, t.unread_count, t.message_count, COALESCE(t.norm_subject,'') FROM thread t \
         WHERE EXISTS(SELECT 1 FROM message mm WHERE mm.thread_id=t.id AND mm.folder_id=3 AND mm.orphaned=0)") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3).unwrap_or_default()))) {
            for r in rows.flatten() {
                if r.1 != 0 { println!("  thread={} unread_count={} msg_count={} subj='{}'", r.0, r.1, r.2, r.3); }
            }
            println!("  （只列出 unread_count != 0 的）");
        }
    }
    println!("=== folder_unread_counts 的实际口径 ===");
    if let Ok(mut st) = store.conn.prepare(
        "SELECT folder_id, COUNT(*) FROM message WHERE (flags & 1) = 0 AND orphaned = 0 GROUP BY folder_id ORDER BY folder_id") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() { println!("  folder_id={} 未读 message 数={}", r.0, r.1); }
        }
    }


    println!("=== list_threads(1, Sent=3) 的完整清单（看 thread 9 在不在）===");
    match store.list_threads(1, Some(3), 0, 50) {
        Ok(rows) => {
            println!("  返回 {} 条", rows.len());
            for (i, t) in rows.iter().enumerate() {
                if t.thread_id == 9 || t.unread_count > 0 {
                    println!("  [{}] thread={} unread={} msgs={} last_at={} subject={:?}", i, t.thread_id, t.unread_count, t.message_count, t.last_at, t.subject);
                }
            }
            let has9 = rows.iter().any(|t| t.thread_id == 9);
            println!("  thread 9 在列表里 = {has9}");
        }
        Err(e) => println!("  ERR {e}"),
    }
    println!("=== thread 9 的原始字段 ===");
    if let Ok(mut st) = store.conn.prepare("SELECT id, account_id, unread_count, message_count, is_pinned, is_muted, last_at, snoozed_until, COALESCE(norm_subject,'') FROM thread WHERE id = 9") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get::<_, Option<i64>>(7)?, r.get::<_, String>(8).unwrap_or_default()))) {
            for r in rows.flatten() {
                println!("  id={} account={} unread={} msgs={} pinned={} muted={} last_at={} snoozed={:?} subj={:?}", r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8);
            }
        }
    }
    println!("=== thread 9 的 message（folder/flags/orphaned）===");
    if let Ok(mut st) = store.conn.prepare("SELECT id, folder_id, uid, flags, orphaned, COALESCE(subject,'') FROM message WHERE thread_id = 9") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5).unwrap_or_default()))) {
            for r in rows.flatten() {
                println!("  msg={} folder={} uid={} flags={} orphaned={} subj={:?}", r.0, r.1, r.2, r.3, r.4, r.5);
            }
        }
    }

    // 关连接（不写盘：没有未提交事务）
    drop(store);
    println!("done");
}
