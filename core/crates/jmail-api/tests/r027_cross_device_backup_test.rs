//! R-20261211-027 跨端备份互导回归（docs/01 §2.2 M3 硬指标：
//! 「同一 schema 版本，Android/鸿蒙备份包可互导」）。
//!
//! 场景：设备 A 用 db_key_A 加密库；导出时给主密码 → manifest 内含 `cross_device`
//! （Argon2id 派生 KEK 包裹 db_key_A）。设备 B（db_key_B）用同一主密码恢复 →
//! 应通过 `PRAGMA rekey` 把备份库改成本机密钥后成功换库；密码错/未给密码则
//! 保持 v0.8.0 语义（`cross_device_unsupported`，本地零改动）。

use jmail_api::JmailCore;

/// 建一个带一条账户的 ephemeral=false 核心（目录隔离，模拟一台设备）。
fn open_device(dir: &std::path::Path, password: &str) -> JmailCore {
    std::fs::create_dir_all(dir).unwrap();
    let db = dir.join("jmail.db");
    JmailCore::new(db.to_string_lossy().into_owned(), dir.to_string_lossy().into_owned(), Some(password.to_string())).expect("open device core")
}

#[tokio::test]
async fn cross_device_backup_restore_with_master_password() {
    let root = std::env::temp_dir().join(format!(
        "jmail-r027-{}-{}",
        std::process::id(),
        jmail_model::now_epoch_ms()
    ));
    let dev_a = root.join("dev-a");
    let dev_b = root.join("dev-b");
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();

    // 设备 A：写入一条账户（POP3，顺带覆盖 schema v9 的 pop3_* 列）
    let a = open_device(&dev_a, "pw-a");
    let cfg = jmail_api::AccountConfig {
        provider: jmail_model::Provider::Pop3,
        auth_type: jmail_model::AuthType::Password,
        email: "a@example.com".into(),
        display_name: Some("A".into()),
        color: None,
        imap_host: None,
        imap_port: None,
        imap_security: None,
        smtp_host: Some("smtp.example.com".into()),
        smtp_port: Some(465),
        smtp_security: Some(jmail_model::Security::Tls),
        pop3_host: Some("pop3.example.com".into()),
        pop3_port: Some(995),
        pop3_security: Some(jmail_model::Security::Tls),
        sync_window_days: 90,
    };
    let _ = a.add_account(cfg, "secret".into()).await.expect("add pop3 account");

    // 导出：给主密码 → 清单含 cross_device
    let zip = a
        .backup(out.to_string_lossy().into_owned(), Some("transfer-pw".into()))
        .await
        .expect("backup with master password");
    assert!(std::path::Path::new(&zip).exists(), "备份包应落盘");
    drop(a);

    // 设备 B：不同 db_key，用同一主密码恢复 → 应成功
    let b = open_device(&dev_b, "pw-b");
    let report = b
        .restore(zip.clone(), Some("transfer-pw".into()))
        .await
        .expect("跨端 restore 应成功");
    assert_eq!(
        report.error_code, None,
        "跨端互导不应返回错误码（实际: {:?} / {:?}）",
        report.error_code, report.error_message
    );
    let accounts = b.list_accounts().await.expect("list accounts after restore");
    assert!(
        accounts.iter().any(|x| x.email == "a@example.com"),
        "恢复后应能读到设备 A 的账户（实际 {} 个）",
        accounts.len()
    );
    // provider 随包迁移（POP3 档数据面）；pop3_host/port/security 三列的写读
    // 由 jmail-store 的 r027_schema_v9_test 覆盖（那里不需要跨端解密即可断言列值）。
    let restored = accounts.iter().find(|x| x.email == "a@example.com").unwrap();
    assert_eq!(restored.provider, jmail_model::Provider::Pop3, "provider 未随包迁移");
    drop(b);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn cross_device_restore_without_password_stays_unsupported() {
    let root = std::env::temp_dir().join(format!(
        "jmail-r027b-{}-{}",
        std::process::id(),
        jmail_model::now_epoch_ms()
    ));
    let dev_a = root.join("dev-a");
    let dev_b = root.join("dev-b");
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();

    let a = open_device(&dev_a, "pw-a2");
    let zip = a
        .backup(out.to_string_lossy().into_owned(), Some("transfer-pw2".into()))
        .await
        .expect("backup");
    drop(a);

    // 设备 B 不给密码 → 必须保持「跨端不支持」语义，且本地库不受影响
    let b = open_device(&dev_b, "pw-b2");
    let report = b.restore(zip, None).await.expect("restore 返回报告（非 Err）");
    assert_eq!(
        report.error_code.as_deref(),
        Some("cross_device_unsupported"),
        "未给密码应返回 cross_device_unsupported（实际: {:?}）",
        report.error_code
    );
    assert_eq!(report.rolled_back, false, "预检阶段失败 → 无需回滚");
    drop(b);

    let _ = std::fs::remove_dir_all(&root);
}
