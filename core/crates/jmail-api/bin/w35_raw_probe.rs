//! W35-F9 诊断：QQ IMAP 原始行为探针（快照库取凭据；真连打印服务器原话）。
//! 已取证（2026-12-07）：QQ 拒绝一切非「根/个人文件夹/系统夹」父夹的层级 CREATE，
//! 原文 `[CANNOT] Invalid top folder…`；留存供后续 ADR/复验复用。
//! 输出：账户连接参数、LIST 全量名（delimiter 佐证）、CREATE 平夹/斜杠名 tagged
//! 原话（试探单 F9RAWPROBE* 前缀，脚本内自清理）。真库零写入（只读快照）。
#[cfg(windows)]
fn run() -> i32 {
    use jmail_crypto::keystore::{CredentialStore, DpapiStore};
    use jmail_crypto::secrets::SecretsFile;
    use jmail_model::Security;
    use jmail_platform::dpapi::{DpapiProvider, WindowsDpapiProvider};
    use jmail_protocol::imap::{connect_and_login, ImapConfig};
    use jmail_protocol::MailProvider;
    use std::path::PathBuf;

    let dir = PathBuf::from("C:/jmail-selftest/data-lb");
    let f = match SecretsFile::load(&dir.join("secrets.enc")) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("secrets load fail: {e}");
            return 2;
        }
    };
    let provider = WindowsDpapiProvider::new();
    let key = match provider.unprotect(&f.wrapped_db_key) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("dpapi fail: {e}");
            return 2;
        }
    };
    let key_hex = hex::encode(&key);

    let snap_dir = PathBuf::from("C:/jmail-selftest/evidence-w35/retest2/f9raw-snap");
    let _ = std::fs::remove_dir_all(&snap_dir);
    std::fs::create_dir_all(&snap_dir).expect("snapdir");
    for n in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(n);
        if src.exists() {
            std::fs::copy(&src, snap_dir.join(n)).expect("copy");
        }
    }
    let conn = rusqlite::Connection::open(snap_dir.join("jmail.db")).expect("open snap");
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{key_hex}'\"; PRAGMA cipher_page_size = 4096;"
    ))
    .expect("pragma key");
    let (email, host, port_i, sec_s, cred_ref): (String, String, i64, String, String) = conn
        .query_row(
            "SELECT email, imap_host, imap_port, imap_security, cred_ref FROM account WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .expect("account row");
    println!("ACCOUNT email={email} host={host} port={port_i} security={sec_s} cred_ref={cred_ref}");

    let store = DpapiStore::new(dir.clone());
    let rt = tokio::runtime::Runtime::new().expect("rt");
    let out = rt.block_on(async move {
        let secret = match store.get(&cred_ref).await {
            Ok(s) => String::from_utf8(s.as_bytes().to_vec()).expect("utf8"),
            Err(e) => return format!("CRED_FAIL {e}"),
        };
        let port: u16 = port_i.clamp(1, 65535) as u16;
        let security = Security::from_db(&sec_s).unwrap_or(Security::Tls);
        let cfg = ImapConfig::new(host, port, security);
        let (mut c, caps) = match connect_and_login(cfg, &email, &secret).await {
            Ok(x) => x,
            Err(e) => return format!("LOGIN_FAIL {e}"),
        };
        let mut report = format!("LOGIN_OK caps={caps:?}\n");
        match c.list_folders().await {
            Ok(fs) => {
                report.push_str(&format!("LIST_COUNT {}\n", fs.len()));
                for folder in &fs {
                    report.push_str(&format!("LIST_MBOX {}\n", folder.name));
                }
            }
            Err(e) => report.push_str(&format!("LIST_FAIL {e}\n")),
        }
        for name in ["F9RAWPROBE-FLAT", "F9RAWPROBE/CHILD", "T1/RAWPROBE2", "T1.DOTCHILD", "T9NEW/CHILD"] {
            match MailProvider::create_folder(&mut c, name).await {
                Ok(()) => report.push_str(&format!("CREATE {name} → OK\n")),
                Err(e) => report.push_str(&format!("CREATE {name} → ERR {e}\n")),
            }
        }
        let _ = MailProvider::delete_folder(&mut c, "F9RAWPROBE-FLAT").await;
        let _ = MailProvider::delete_folder(&mut c, "T1.DOTCHILD").await;
        let _ = MailProvider::delete_folder(&mut c, "T9NEW").await;
        let _ = MailProvider::delete_folder(&mut c, "T9NEW/CHILD").await;
        report
    });
    println!("{out}");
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
