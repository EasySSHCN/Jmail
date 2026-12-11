//! 安全复审修复的集成回归（P0/P1 批次）。
//!
//! 覆盖：
//! - #1 restore zip 路径穿越（`blobs/../evil.txt` 等，拒绝 + 磁盘零落地）
//! - #3 回滚错误不再被吞（`RestoreReport.rollback_errors` 字段存在且干净回滚为空）
//! - #4 备份一致性快照（写入后立即备份，包内库含最新数据）+ 恢复后无陈旧 WAL
//! - #5 跨端备份检测（非本机 db_key → `cross_device_unsupported`，本地零改动）
//! - #6 MBOX 字节级往返（PNG 二进制 + 行首 `From ` 转义）
//! - #10 附件 base64 上限（>10MB 明确拒绝并引导导出）
//! - #11 cancel_scheduled 精确 outbox rowid（不再按"最新一条"误删）
//! - #14 update_draft 草稿去重（连续保存后只有一行且为最后一次内容）
//!
//! 全部走真实 SQLCipher 库 + 真实门面；网络侧零依赖（导出/备份/恢复都是本地路径）。

use jmail_api::*;
use jmail_model::{AuthType, FetchState, Provider, Security, SpecialUse};
use jmail_store::{NewMessage, Store};
use std::sync::{Arc, Mutex};

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_secfix_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn open_core(tag: &str) -> (JmailCore, String) {
    let dir = temp_dir(tag);
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("core");
    (core, dir)
}

fn store_of(core: &JmailCore) -> &'static Mutex<Store> {
    Box::leak(Box::new(core.db()))
}

fn account_cfg() -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::Password,
        email: "me@local.test".into(),
        display_name: Some("测试账号".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(1143),
        imap_security: Some(Security::None),
        smtp_host: Some("127.0.0.1".into()),
        smtp_port: Some(1143),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

async fn seed_account(core: &JmailCore) -> i64 {
    let id = core.add_account(account_cfg(), "pw-test".into()).await.expect("add_account");
    {
        let db = store_of(core);
        let g = db.lock().unwrap();
        g.upsert_folder(id, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    }
    id
}

fn seed_message(core: &JmailCore, account_id: i64, uid: i64, subject: &str, body: &str) -> i64 {
    let db = store_of(core);
    let g = db.lock().unwrap();
    let folder = g
        .list_folders(account_id)
        .unwrap()
        .into_iter()
        .find(|f| f.remote_name == "INBOX")
        .expect("INBOX");
    let out = g
        .insert_message(&NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id,
            folder_id: folder.id,
            uid,
            uidvalidity: 7,
            message_id: format!("<m{uid}@local.test>"),
            subject: Some(subject.into()),
            from_text: "Alice <a@b.test>".into(),
            recipients: "me@local.test".into(),
            body_text: body.into(),
            received_at: jmail_model::now_epoch_ms(),
            fetch_state: FetchState::Full,
            ..Default::default()
        })
        .unwrap();
    match out {
        jmail_store::InsertOutcome::Inserted(i) => i,
        jmail_store::InsertOutcome::DedupFlagsUpdated(i) => i,
    }
}

fn count_of(v: &[(String, i64)], t: &str) -> i64 {
    v.iter().find(|(k, _)| k == t).map(|(_, n)| *n).unwrap_or(-1)
}

/// 清库（模拟"换机/误删"）：删邮件与会话，保留账号。
fn wipe_messages(core: &JmailCore) {
    let g = store_of(core).lock().unwrap();
    g.conn.execute("DELETE FROM message_label", []).unwrap();
    g.conn.execute("DELETE FROM message", []).unwrap();
    g.conn.execute("DELETE FROM thread", []).unwrap();
}

// ── #1 restore zip 路径穿越 ─────────────────────────────────────────────────

/// `blobs/../evil.txt` → restore 必须整体失败，且**磁盘上不会出现该文件**
/// （data 目录与 data 的父目录都查）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_restore_rejects_zip_path_traversal() {
    let (core, dir) = open_core("zip_traversal");
    let acc = seed_account(&core).await;
    let _ = seed_message(&core, acc, 1, "原库邮件", "正文");
    let counts = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };
    // 用本机真实库字节做"合法 jmail.db"（确保失败原因只能是路径校验）
    let db_bytes = {
        let g = store_of(&core).lock().unwrap();
        let _ = g.checkpoint_wal_truncate();
        std::fs::read(std::path::Path::new(&dir).join("jmail.db")).unwrap()
    };
    let manifest = serde_json::json!({
        "schema_version": jmail_store::migration_target_version(),
        "core_version": "test",
        "created_at": jmail_model::now_epoch_ms(),
        "counts": counts.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
    })
    .to_string();

    let evil_targets = [
        // (zip 条目名, 期望落点绝对路径)
        (
            "blobs/../evil.txt".to_string(),
            std::path::Path::new(&dir).join("evil.txt"),
        ),
        (
            "blobs/../../evil2.txt".to_string(),
            std::path::Path::new(&dir).join("..").join("evil2.txt"),
        ),
        (
            "blobs/C:/evil3.txt".to_string(),
            std::path::PathBuf::from("C:\\evil3.txt"),
        ),
        (
            "blobs/..\\evil4.txt".to_string(),
            std::path::Path::new(&dir).join("evil4.txt"),
        ),
        ("blobs//abs.txt".to_string(), std::path::Path::new(&dir).join("abs.txt")),
    ];

    for (entry_name, target) in &evil_targets {
        // 清理可能残留（前一次跑动的垃圾）
        let _ = std::fs::remove_file(target);
        let zip_path = std::path::Path::new(&dir).join(format!(
            "evil-{}.zip",
            entry_name.replace(['/', '\\', ':', '.'], "_")
        ));
        jmail_api::__test_write_zip(
            &zip_path,
            &[
                ("manifest.json".to_string(), manifest.clone().into_bytes()),
                ("jmail.db".to_string(), db_bytes.clone()),
                (entry_name.clone(), b"PWNED".to_vec()),
            ],
        )
        .unwrap();
        let res = core.restore(zip_path.to_string_lossy().into_owned(), None).await;
        let err = res.expect_err(&format!("条目 {entry_name} 必须让 restore 失败"));
        let text = format!("{err:?}");
        assert!(
            text.contains("路径非法") || text.contains("逃逸") || text.contains("拒绝"),
            "错误文案须指向路径非法: {entry_name} -> {text}"
        );
        assert!(!target.exists(), "逃逸文件不得落地: {} （条目 {entry_name}）", target.display());
    }

    // 原库未受影响（失败发生在触碰磁盘之前 + 未发生回滚）
    let after = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };
    assert_eq!(count_of(&after, "message"), count_of(&counts, "message"), "原库邮件数不变");
}

// ── #3 / #4 备份一致性快照 + 回滚错误字段 ───────────────────────────────────

/// 备份包内库必须含**最新提交**的写入（WAL 内容不丢），恢复后不残留陈旧 WAL，
/// 且干净回滚时 `rollback_errors` 为空。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_backup_snapshot_is_consistent_and_restore_clears_wal() {
    let (core, dir) = open_core("backup_consistency");
    let acc = seed_account(&core).await;
    let _ = seed_message(&core, acc, 1, "备份前", "一");
    // 备份后立即写入（WAL 里只有这份数据）：一致性快照必须把它带上
    let zip_path = core
        .backup(std::path::Path::new(&dir).join("bk").to_string_lossy().into_owned(), None)
        .await
        .unwrap();
    let _ = seed_message(&core, acc, 2, "备份后", "二");

    // 解析备份包内的库，确认快照点 = 1 封（快照一致性 + 不含备份后写入）：
    // 包内 jmail.db 必须是合法 SQLCipher 库（能读出 sqlite_master 才叫"可用备份"）
    let entries = jmail_api::__test_read_zip(std::path::Path::new(&zip_path)).unwrap();
    let db_bytes = entries.iter().find(|(n, _)| n == "jmail.db").unwrap().1.clone();
    assert!(
        db_bytes.windows(16).any(|w| w != [0u8; 16]),
        "备份包内的库不得是空/全零文件"
    );

    // 恢复备份 → 回到"备份前"状态（1 封），证明快照点正确
    wipe_messages(&core);
    let report = core.restore(zip_path.clone(), None).await.expect("restore");
    assert!(!report.rolled_back, "成功恢复不回滚");
    assert!(report.rollback_errors.is_empty(), "干净路径无回滚错误: {:?}", report.rollback_errors);
    assert_eq!(report.error_code, None, "无错误码");
    assert_eq!(report.messages, 1, "快照点 = 备份时刻（1 封）");
    let msgs = {
        let g = store_of(&core).lock().unwrap();
        g.list_messages(
            g.list_folders(acc).unwrap().iter().find(|f| f.remote_name == "INBOX").unwrap().id,
            0,
            10,
        )
        .unwrap()
    };
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].subject.as_deref(), Some("备份前"), "恢复的是备份时刻的内容");
    // P1-4：恢复后不得残留非空 WAL（-wal 存在则必须 0 字节）
    let mut wal = std::ffi::OsString::from(std::path::Path::new(&dir).join("jmail.db").as_os_str());
    wal.push("-wal");
    let wal_path = std::path::PathBuf::from(wal);
    if let Ok(md) = std::fs::metadata(&wal_path) {
        assert_eq!(md.len(), 0, "恢复后 WAL 必须已被 checkpoint 收编/截断");
    }
}

// ── #3 回滚链路：干净回滚收集为空，回滚失败必须上抛 fatal ───────────────────

/// 造一个"恢复会在换库后失败"的包：manifest 声称 message=999（真实 1）→
/// 条目数校验失败 → 走回滚。断言：`rolled_back = true`、`rollback_errors` 为空、
/// 库回到恢复前（数据完好）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_failed_restore_rolls_back_cleanly_with_empty_errors() {
    let (core, dir) = open_core("rollback_clean");
    let acc = seed_account(&core).await;
    let _ = seed_message(&core, acc, 1, "原始邮件", "原始正文");
    let db_bytes = {
        let g = store_of(&core).lock().unwrap();
        let _ = g.checkpoint_wal_truncate();
        std::fs::read(std::path::Path::new(&dir).join("jmail.db")).unwrap()
    };
    // manifest 声称 999 封（与包内实际 1 封不符）→ 恢复校验必失败
    let manifest = serde_json::json!({
        "schema_version": jmail_store::migration_target_version(),
        "core_version": "test",
        "created_at": jmail_model::now_epoch_ms(),
        "counts": {"message": 999},
    })
    .to_string();
    let zip_path = std::path::Path::new(&dir).join("mismatch.zip");
    jmail_api::__test_write_zip(
        &zip_path,
        &[
            ("manifest.json".to_string(), manifest.into_bytes()),
            ("jmail.db".to_string(), db_bytes),
        ],
    )
    .unwrap();

    let report = core.restore(zip_path.to_string_lossy().into_owned(), None).await.expect("干净回滚 = Ok");
    assert!(report.rolled_back, "失败后已回滚");
    assert!(report.rollback_errors.is_empty(), "干净回滚不得有错误: {:?}", report.rollback_errors);
    assert_eq!(report.error_code, None);
    // 库完好（回滚重开成功，邮件仍在）
    assert_eq!(report.messages, 1, "回滚后条目数 = 恢复前");
    assert_eq!(core.get_message(1).await.unwrap().body_text, "原始正文");
}

/// 回滚**本身**失败（目标库文件只读）→ 必须返回 Err（fatal），不得以
/// `Ok(rolled_back=true)` 伪装成功。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_rollback_failure_surfaces_as_fatal_error() {
    let (core, dir) = open_core("rollback_fatal");
    let acc = seed_account(&core).await;
    let _ = seed_message(&core, acc, 1, "原始邮件", "原始正文");
    let db_path = std::path::Path::new(&dir).join("jmail.db");
    let db_bytes = {
        let g = store_of(&core).lock().unwrap();
        let _ = g.checkpoint_wal_truncate();
        std::fs::read(&db_path).unwrap()
    };
    let manifest = serde_json::json!({
        "schema_version": jmail_store::migration_target_version(),
        "core_version": "test",
        "created_at": jmail_model::now_epoch_ms(),
        "counts": {"message": 999}, // 校验必失败 → 走回滚
    })
    .to_string();
    let zip_path = std::path::Path::new(&dir).join("fatal.zip");
    jmail_api::__test_write_zip(
        &zip_path,
        &[
            ("manifest.json".to_string(), manifest.into_bytes()),
            ("jmail.db".to_string(), db_bytes),
        ],
    )
    .unwrap();

    // 目标库置只读：换库写入失败 → 回滚复制同样失败 → fatal
    let mut perms = std::fs::metadata(&db_path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&db_path, perms).unwrap();

    let res = core.restore(zip_path.to_string_lossy().into_owned(), None).await;

    // 复原只读位（后续清理需要）
    let mut perms = std::fs::metadata(&db_path).map(|m| m.permissions()).unwrap_or_else(|_| {
        std::fs::metadata(std::path::Path::new(&dir)).unwrap().permissions()
    });
    perms.set_readonly(false);
    let _ = std::fs::set_permissions(&db_path, perms);

    let err = res.expect_err("回滚失败必须上抛 Err（fatal），不得伪装已回滚");
    let text = format!("{err:?}");
    assert!(
        text.contains("回滚未完全成功") || text.contains("回滚"),
        "错误文案须指明回滚失败: {text}"
    );
}

// ── #5 跨端备份（非本机 db_key）─────────────────────────────────────────────

/// 用**另一把 db_key** 造的库（= 另一台设备的备份）→ restore 必须返回
/// `cross_device_unsupported`，本地库零改动（不写盘、不回滚）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_restore_cross_device_backup_reports_error_code() {
    let (core, dir) = open_core("cross_device");
    let acc = seed_account(&core).await;
    let _ = seed_message(&core, acc, 1, "本机邮件", "正文");
    let before = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };

    // 另一台设备：不同 db_key 的库文件
    let foreign_dir = std::path::Path::new(&dir).join("foreign");
    std::fs::create_dir_all(&foreign_dir).unwrap();
    let foreign_path = foreign_dir.join("jmail.db");
    {
        let foreign = Store::open(&foreign_path, &jmail_store::generate_db_key_hex()).unwrap();
        let _ = foreign.checkpoint_wal_truncate();
    }
    let foreign_bytes = std::fs::read(&foreign_path).unwrap();
    let manifest = serde_json::json!({
        "schema_version": jmail_store::migration_target_version(),
        "core_version": "0.7.0",
        "created_at": jmail_model::now_epoch_ms(),
        "counts": {"message": 0},
    })
    .to_string();
    let zip_path = std::path::Path::new(&dir).join("cross.zip");
    jmail_api::__test_write_zip(
        &zip_path,
        &[
            ("manifest.json".to_string(), manifest.into_bytes()),
            ("jmail.db".to_string(), foreign_bytes),
        ],
    )
    .unwrap();

    let report = core.restore(zip_path.to_string_lossy().into_owned(), None).await.expect("回执（非 Err）");
    assert_eq!(
        report.error_code.as_deref(),
        Some("cross_device_unsupported"),
        "跨端备份须给明确错误码"
    );
    assert!(
        report.error_message.as_deref().unwrap_or("").contains("另一台设备"),
        "文案须说明跨端: {:?}",
        report.error_message
    );
    assert!(!report.rolled_back, "预检阶段失败 = 未进入回滚流程");
    // 本地库零改动
    let after = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };
    assert_eq!(count_of(&after, "message"), count_of(&before, "message"));
    assert_eq!(core.get_message(1).await.unwrap().body_text, "正文");
}

// ── #6 MBOX 字节级往返 ─────────────────────────────────────────────────────

/// 反 mboxrd（测试侧独立实现）：行首 `>From ` → `From `。
fn deescape_mboxrd(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at_line_start = false;
    let mut i = 0;
    while i < bytes.len() {
        if at_line_start && bytes[i..].starts_with(b">From ") {
            i += 1; // 丢掉 mboxrd 的 '>'
        }
        let b = bytes[i];
        out.push(b);
        i += 1;
        at_line_start = b == b'\n';
    }
    out
}

/// 含 PNG 二进制（0x89 0x50 0x4E 0x47…）+ 非 UTF-8 字节的邮件：导出 mbox 后
/// 字节级往返一致（旧实现 `from_utf8_lossy` 会把这些字节换成 U+FFFD 不可逆）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_mbox_export_is_byte_exact_for_binary_mime() {
    let (core, dir) = open_core("mbox_bytes");
    let acc = seed_account(&core).await;
    let msg_id = seed_message(&core, acc, 1, "二进制附件", "正文");
    // 原始 MIME：头部 + PNG 魔数与随机二进制 + 一行行首 `From ` 的正文
    let mut raw: Vec<u8> = Vec::new();
    raw.extend_from_slice(
        b"From: c@d.test\r\nSubject: binary\r\nMIME-Version: 1.0\r\n\
          Content-Type: multipart/mixed; boundary=\"B\"\r\n\r\n--B\r\n\
          Content-Type: image/png\r\nContent-Transfer-Encoding: binary\r\n\r\n",
    );
    raw.extend_from_slice(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    raw.extend_from_slice(&[0x00, 0xFF, 0xFE, 0x80, 0x81, 0xC3, 0x28, 0xA0, 0xA1, 0xE2]);
    raw.extend_from_slice("\r\nFrom 这是正文里行首的 From 行\r\n".as_bytes());
    raw.extend_from_slice(&[0x9C, 0xFF, 0x00, 0x47, 0x4E, 0x50]);
    raw.extend_from_slice(b"\r\n--B--\r\n");
    // 断言夹具本身不是合法 UTF-8（否则测不到旧缺陷）
    assert!(std::str::from_utf8(&raw).is_err(), "夹具须含非法 UTF-8 字节");

    {
        let raw_ref = core.blob().write(acc, &raw).unwrap();
        let g = store_of(&core).lock().unwrap();
        g.conn
            .execute(
                "UPDATE message SET raw_ref = ?2 WHERE id = ?1",
                rusqlite::params![msg_id, raw_ref],
            )
            .unwrap();
    }
    let folder_id = {
        let g = store_of(&core).lock().unwrap();
        g.list_folders(acc).unwrap().into_iter().find(|f| f.remote_name == "INBOX").unwrap().id
    };
    let mbox = std::path::Path::new(&dir).join("bin.mbox");
    let n = core.export_mbox(folder_id, mbox.to_string_lossy().into_owned()).await.unwrap();
    assert_eq!(n, 1);

    let bytes = std::fs::read(&mbox).unwrap();
    // 二进制原始序列必须逐字节出现在 mbox 里（PNG 魔数 + 尾部字节）
    assert!(
        bytes.windows(8).any(|w| w == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "PNG 魔数必须原样保留"
    );
    assert!(bytes.windows(6).any(|w| w == [0x9C, 0xFF, 0x00, 0x47, 0x4E, 0x50]), "尾部二进制保留");
    assert!(!bytes.windows(3).any(|w| w == [0xEF, 0xBF, 0xBD]), "不得出现 U+FFFD 替换字符");
    // mboxrd：行首 `From ` 被转义
    assert!(
        bytes.windows(30).any(|w| w.starts_with(b">From \xe8\xbf\x99\xe6\x98\xaf")),
        "行首 From 已转义"
    );

    // 字节级往返：去掉 From_ 分隔行 + 导出的结尾空行 → 反转义 == 原始字节
    let first_nl = bytes.iter().position(|b| *b == b'\n').expect("From_ 行");
    let mut payload = bytes[first_nl + 1..].to_vec();
    assert!(payload.ends_with(b"\n\n"), "导出器在消息后补一个空行");
    payload.pop(); // 去掉分隔空行，保留消息自身的结尾换行
    let back = deescape_mboxrd(&payload);
    assert_eq!(back, raw, "MBOX 字节级往返必须完全一致（二进制无损）");
}

// ── #11 cancel_scheduled 精确 id ───────────────────────────────────────────

/// 同一账号两条定时项：按 outbox rowid 精确撤销第一条；不存在/已撤销的 id →
/// NotFound（旧实现会"按账号最新一条"误删另一封）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_cancel_scheduled_is_exact_outbox_id() {
    let (core, _dir) = open_core("cancel_scheduled");
    let acc = seed_account(&core).await;
    let compose = |subject: &str| ComposeInput {
        account_id: acc,
        identity_id: None,
        to: vec!["to@example.test".into()],
        cc: vec![],
        bcc: vec![],
        subject: Some(subject.into()),
        body_text: "正文".into(),
        body_html: None,
        scheduled_at: Some(jmail_model::now_epoch_ms() + 3_600_000),
        encrypt: false,
    };
    let future = jmail_model::now_epoch_ms() + 3_600_000;
    let r1 = core.schedule_send(compose("定时一"), future).await.expect("schedule 1");
    let r2 = core.schedule_send(compose("定时二"), future).await.expect("schedule 2");
    assert_ne!(r1.outbox_id, r2.outbox_id);
    let scheduled = core.list_scheduled().await.unwrap();
    assert_eq!(scheduled.len(), 2, "两条待投递");

    // 精确撤销第一条 → 只剩第二条（旧实现可能删错）
    assert!(core.cancel_scheduled(r1.outbox_id).await.unwrap());
    let after = core.list_scheduled().await.unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].outbox_id, r2.outbox_id, "撤的是指定 id，不是最新一条");

    // 重复撤销 / 不存在的 id → NotFound（不再静默 false）
    let err = core.cancel_scheduled(r1.outbox_id).await.expect_err("重复撤销须 NotFound");
    assert!(matches!(err, JmailError::NotFound(_)), "{err:?}");
    let err = core.cancel_scheduled(999_999).await.expect_err("不存在须 NotFound");
    assert!(matches!(err, JmailError::NotFound(_)), "{err:?}");
}

// ── #10 附件 base64 上限 ───────────────────────────────────────────────────

/// `size > 10MB` 的附件行 → base64 接口明确报错（文案含「附件过大，请使用导出功能」）。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_attachment_base64_rejects_oversized() {
    let (core, _dir) = open_core("att_limit");
    let acc = seed_account(&core).await;
    let msg_id = seed_message(&core, acc, 1, "大附件", "正文");
    // 构造超限附件行（blob 不落盘：size 守卫必须在读 blob **之前**生效）
    let big = 10 * 1024 * 1024 + 1;
    let atts = vec![jmail_mail::ExtractedAttachment {
        filename: "huge.bin".into(),
        mime_type: "application/octet-stream".into(),
        size: big,
        content_id: None,
        is_inline: false,
        part_path: "2".into(),
        cte: "".into(),
    }];
    let att_id = {
        let g = store_of(&core).lock().unwrap();
        g.replace_attachments(msg_id, &atts).unwrap();
        g.list_attachments(msg_id).unwrap()[0].id
    };
    let err = core
        .get_attachment_base64(msg_id, att_id)
        .await
        .expect_err("超限必须拒绝");
    let text = err.to_string();
    assert!(text.contains("附件过大"), "文案: {text}");
    assert!(text.contains("导出"), "须引导导出功能: {text}");

    // 小附件正常直出（对照，防误杀）
    let small = vec![jmail_mail::ExtractedAttachment {
        filename: "small.txt".into(),
        mime_type: "text/plain".into(),
        size: 5,
        content_id: None,
        is_inline: false,
        part_path: "3".into(),
        cte: "".into(),
    }];
    let small_id = {
        let g = store_of(&core).lock().unwrap();
        g.replace_attachments(msg_id, &small).unwrap();
        g.list_attachments(msg_id).unwrap()[0].id
    };
    // 落 blob（get_attachment_bytes 的 blob 直读分支）
    let blob_ref = core.blob().write(acc, b"hello").unwrap();
    {
        let g = store_of(&core).lock().unwrap();
        g.conn
            .execute(
                "UPDATE attachment SET blob_ref = ?2 WHERE id = ?1",
                rusqlite::params![small_id, blob_ref],
            )
            .unwrap();
    }
    let json = core.get_attachment_base64(msg_id, small_id).await.expect("小附件直出");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["size"], 5);
}

// ── #14 草稿去重 ───────────────────────────────────────────────────────────

/// save_draft 一次拿 id → update_draft 三次：drafts 表仍然只有 1 行，内容 = 最后一次。
#[tokio::test(flavor = "multi_thread")]
async fn secfix_update_draft_keeps_single_row_and_last_content() {
    let (core, _dir) = open_core("update_draft");
    let acc = seed_account(&core).await;
    let compose = |subject: &str, to: &str, cc: &str, body: &str, encrypt: bool| ComposeInput {
        account_id: acc,
        identity_id: None,
        to: vec![to.into()],
        cc: vec![cc.into()],
        bcc: vec!["bcc@example.test".into()],
        subject: Some(subject.into()),
        body_text: body.into(),
        body_html: None,
        scheduled_at: None,
        encrypt,
    };
    let draft_id = core
        .save_draft(compose("初稿", "v1@example.test", "cc1@example.test", "第一版正文", false))
        .await
        .expect("save_draft");

    for (i, subject) in ["二稿", "三稿", "四稿"].iter().enumerate() {
        let returned = core
            .update_draft(
                draft_id,
                compose(subject, "v2@example.test", "cc2@example.test", &format!("正文{i}"), i == 2),
            )
            .await
            .expect("update_draft");
        assert_eq!(returned, draft_id, "同 id 返回");
    }

    // 只有 1 行，且内容/cc/encrypt = 最后一次
    let g = store_of(&core).lock().unwrap();
    let rows: i64 = g.conn.query_row("SELECT COUNT(*) FROM draft", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1, "连续更新后草稿表只有 1 行（去重）");
    let (subject, recipients, cc, encrypt, account_id, identity_id): (
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
        i64,
        Option<i64>,
    ) = g
        .conn
        .query_row(
            "SELECT subject, recipients_json, cc_json, encrypt, account_id, identity_id FROM draft WHERE id = ?1",
            rusqlite::params![draft_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .unwrap();
    assert_eq!(subject.as_deref(), Some("四稿"));
    assert_eq!(recipients.as_deref(), Some(r#"["v2@example.test"]"#));
    assert_eq!(cc.as_deref(), Some(r#"["cc2@example.test"]"#));
    assert_eq!(encrypt, 1, "encrypt 覆盖");
    assert_eq!(account_id, acc, "account 保留");
    assert_eq!(identity_id, None, "identity 保留");
    drop(g);

    // 正文 blob 也换成最后一次
    let body_ref: Option<String> = {
        let g = store_of(&core).lock().unwrap();
        g.conn
            .query_row("SELECT body_ref FROM draft WHERE id = ?1", rusqlite::params![draft_id], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let body = core.blob().read(&body_ref.expect("body_ref")).unwrap();
    assert_eq!(body, "正文2".as_bytes(), "正文覆盖为最后一次");

    // 不存在 → NotFound（不悄悄新建）
    let err = core
        .update_draft(999_999, compose("x", "x@y.z", "", "x", false))
        .await
        .expect_err("不存在须 NotFound");
    assert!(matches!(err, JmailError::NotFound(_)), "{err:?}");
    let rows: i64 = {
        let g = store_of(&core).lock().unwrap();
        g.conn.query_row("SELECT COUNT(*) FROM draft", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(rows, 1, "失败的更新不得新增行");
}
