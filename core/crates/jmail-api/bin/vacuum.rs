//! R-20261204-008：VACUUM 瘦身维护工具（vacuum.ps1 调用，Windows 专用）。
//!
//! 真实库 = SQLCipher 加密（D-04a）——better-sqlite3 等外部工具打不开，
//! 本 bin 经 jmail-platform DPAPI 解同目录 secrets.enc 的 db_key 后
//! Store::open 执行 wal_checkpoint(TRUNCATE) → VACUUM → wal_checkpoint(TRUNCATE)，
//! 输出 JSON 统计（前后 page_count/freelist_count/page_size；零正文输出）。
//!
//! 用法：vacuum <jmail.db 路径>（secrets.enc 必须同目录——即 Jmail data 根）。
//! 非 Windows 平台（ohos 交叉 check 编译本 bin）：直接报错退出（DPAPI 仅 Windows）。

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    let args: Vec<String> = std::env::args().collect();
    let Some(db_path) = args.get(1) else {
        eprintln!("usage: vacuum <jmail.db>");
        return 2;
    };
    let db = std::path::Path::new(db_path);
    if !db.exists() {
        eprintln!("db 不存在: {db_path}");
        return 2;
    }
    let dir = db.parent().expect("db parent");
    let secrets_path = dir.join("secrets.enc");
    if !secrets_path.exists() {
        eprintln!(
            "secrets.enc 不存在于同目录（须在 Jmail data 根执行）: {}",
            dir.display()
        );
        return 2;
    }
    // DPAPI 解 db_key（与 w7_real_snapshot_test 同口径；仅本机同一 Windows 用户）
    let f = match jmail_crypto::SecretsFile::load(&secrets_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("secrets.enc 读取失败: {e}");
            return 2;
        }
    };
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = match provider.unprotect(&f.wrapped_db_key) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("DPAPI 解 db_key 失败（须在创建该库的 Windows 用户上下文执行）: {e}");
            return 2;
        }
    };
    let key_hex = hex::encode(&key);

    let store = match jmail_store::Store::open(db, &key_hex) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("打开库失败: {e}");
            return 2;
        }
    };
    let stat = |conn: &rusqlite::Connection| -> (i64, i64, i64) {
        let page_size =
            conn.query_row("PRAGMA page_size;", [], |r| r.get::<_, i64>(0)).unwrap_or(4096);
        let page_count =
            conn.query_row("PRAGMA page_count;", [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        let freelist = conn
            .query_row("PRAGMA freelist_count;", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0);
        (page_size, page_count, freelist)
    };
    let before = stat(&store.conn);
    let _ = store.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    if let Err(e) = store.conn.execute_batch("VACUUM;") {
        eprintln!("VACUUM 失败: {e}");
        return 2;
    }
    let _ = store.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    let after = stat(&store.conn);
    drop(store);
    println!(
        "{}",
        serde_json::json!({
            "before": { "page_size": before.0, "page_count": before.1, "freelist_count": before.2 },
            "after": { "page_size": after.0, "page_count": after.1, "freelist_count": after.2 },
        })
    );
    0
}

#[cfg(not(windows))]
fn run() -> i32 {
    eprintln!("vacuum 工具仅 Windows（DPAPI 解 db_key）；请在 Windows 主机运行 vacuum.ps1");
    2
}

fn main() {
    std::process::exit(run());
}
