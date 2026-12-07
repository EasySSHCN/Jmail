//! W35④：红色 HTML 真实样本 APPEND 工具（LB 副本测试账户）。
//! 流程：data_dir 快照取 account cred_ref → DPAPI 解凭据 → 真 QQ IMAP
//! APPEND multipart/alternative HTML 邮件（font 标签红 + style 红 + 粗斜体）。
//! 本地库零写入（快照只读）；远端 = LB 测试账户（W31/W32 既定口径）。
//! 用法：w35_html_seed <data_dir> [folder=INBOX]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: w35_html_seed <data_dir> [folder=INBOX]");
        std::process::exit(2);
    };
    let folder = args.get(2).cloned().unwrap_or_else(|| "INBOX".into());
    let rt = tokio::runtime::Runtime::new().expect("rt");
    let code = rt.block_on(run(data_dir.clone(), folder));
    std::process::exit(code);
}

async fn run(data_dir: String, folder: String) -> i32 {
    use jmail_crypto::keystore::DpapiStore;
    use jmail_crypto::CredentialStore;
    use jmail_platform::dpapi::DpapiProvider;
    use jmail_protocol::MailProvider;
    use std::path::PathBuf;

    let dir = PathBuf::from(&data_dir);

    // 1) 快照（运行中实例的只读视图）
    let snap_dir = PathBuf::from("C:/jmail-selftest/evidence-w35/db-snap");
    let _ = std::fs::remove_dir_all(&snap_dir);
    std::fs::create_dir_all(&snap_dir).expect("snapdir");
    for name in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(name);
        if src.exists() {
            let _ = std::fs::copy(&src, snap_dir.join(name));
        }
    }
    // 2) DPAPI 解 db_key → 打开快照 Store 读账户
    let f = jmail_crypto::SecretsFile::load(&dir.join("secrets.enc")).expect("secrets");
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = provider.unprotect(&f.wrapped_db_key).expect("dpapi key");
    let key_hex = hex::encode(&key);
    let store = jmail_store::Store::open(&snap_dir.join("jmail.db"), &key_hex).expect("store");
    let acc = store.get_account(1).expect("get_account").expect("account 1");
    println!("ACC email={} cred_ref={} imap={:?}:{}:{:?} sec={:?}",
        acc.email, acc.cred_ref, acc.imap_host, acc.imap_port.unwrap_or(0), acc.imap_security, acc.imap_security);

    // 3) DPAPI 解凭据（.dpapi 文件直读，零 DB 依赖）
    let ks = DpapiStore::new(&dir);
    let secret = ks.get(&acc.cred_ref).await.expect("cred");
    let secret = String::from_utf8(secret.as_bytes().to_vec()).expect("utf8");

    // 4) 组 MIME（multipart/alternative；HTML 双形态红色）
    let mime = build_mime(&acc.email);
    // 5) 真 QQ APPEND（不带 \Seen → 保持未读供 ① 徽章验证）
    let host = acc.imap_host.clone().expect("imap_host");
    let port = acc.imap_port.expect("imap_port") as u16;
    let security = acc.imap_security.expect("imap_security");
    let mut c = jmail_protocol::imap::ImapClient::new(jmail_protocol::imap::ImapConfig::new(host, port, security));
    c.connect().await.expect("connect");
    c.login(&acc.email, &secret).await.expect("login");
    let uid = c.append(&folder, &mime, "").await.expect("append");
    let _ = c.logout().await;
    println!("APPEND_OK {folder} uid={uid} bytes={}", mime.len());
    0
}

fn build_mime(from_addr: &str) -> Vec<u8> {
    let now = chrono_like_date();
    let msg_id = format!("<w35-red-{}@jmail-selftest.local>", std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
    let text_part = "W35红色测试邮件（纯文本形态）\r\n本行验证默认纯文本视图。";
    let html_part = "\u{feff}<html><body style=\"font-family: 'Segoe UI', sans-serif;\">\
<p>普通黑字段落。</p>\
<p><b>这是粗体</b> 与 <i>这是斜体</i> 与 <b><i>粗斜体</i></b>。</p>\
<p><font color=\"red\">font 标签红字（&lt;font color=red&gt;）</font></p>\
<p><span style=\"color: #dc2626;\">style 内联红字（span color）</span></p>\
<p><font color=\"#c0392b\">font hex 红字（&lt;font color=#c0392b&gt;）</font></p>\
<p><font style=\"color: #e74c3c\">font style 红字（font style 载体）</font></p>\
<p><font size=\"4\" face=\"Arial\">font size+face 灰字正常文本</font></p>\
</body></html>";
    let boundary = "=_w35redboundary42";
    let raw = format!(
        "From: {from_addr}\r\nTo: {from_addr}\r\nSubject: W35红色测试邮件\r\nDate: {now}\r\nMessage-ID: {msg_id}\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"{boundary}\"\r\n\r\n--{boundary}\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{text_part}\r\n--{boundary}\r\nContent-Type: text/html; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{html_part}\r\n--{boundary}--\r\n"
    );
    raw.into_bytes()
}

fn chrono_like_date() -> String {
    // RFC5322 Date 头（UTC；零外部依赖，civil-from-days 算法）
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d_day = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let wd = ((days.rem_euclid(7)) + 4) % 7; // 1970-01-01 = 周四(4)
    let wds = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} +0000",
        wds[wd as usize], d_day, months[(m - 1) as usize], y, h, mi, s
    )
}
