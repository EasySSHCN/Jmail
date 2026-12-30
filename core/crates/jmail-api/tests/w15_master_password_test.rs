//! 开发阶段 开发阶段#2：便携主密码三选一门面流（设置/解锁/改密/切回/错误密码拒绝）。
//! Windows 真机 DPAPI 段 cfg(windows)（安装模式仅 Windows）；portable/ephemeral
//! 段全平台可跑。数据目录全部测试临时目录（真实库快照纪律：零生产数据触碰）。

use jmail_api::{AccountConfig, JmailCore};
use jmail_model::{AuthType, Provider, Security};

fn cfg() -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "w15@jmail.test".into(),
        display_name: Some("开发阶段 测试".into()),
        color: Some("#c0392b".into()),
        imap_host: Some("imap.jmail.test".into()),
        imap_port: Some(993),
        imap_security: Some(Security::Tls),
        smtp_host: Some("smtp.jmail.test".into()),
        smtp_port: Some(465),
        smtp_security: Some(Security::Tls),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

fn fresh_dir(tag: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("jmail_w15_mp_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("jmail.db").to_string_lossy().into_owned();
    let data = dir.to_string_lossy().into_owned();
    (db, data)
}

/// 全平台：portable 创建 → 错误密码拒绝（解锁失败，库不开）。
#[tokio::test]
async fn w15_portable_wrong_password_rejected_at_open() {
    let (db, data) = fresh_dir("wrongpw");
    {
        let core = JmailCore::new(db.clone(), data.clone(), Some("正确主密码开发阶段".into()))
            .expect("首建 portable");
        assert_eq!(
            core.master_password_mode().await,
            "portable-master-password",
            "显式主密码构造 → portable 模式"
        );
    }
    let wrong = JmailCore::new(db.clone(), data.clone(), Some("错的密码".into()));
    assert!(wrong.is_err(), "错误主密码必须拒绝开库");
    let right = JmailCore::new(db, data, Some("正确主密码开发阶段".into()));
    assert!(right.is_ok(), "正确主密码可开库");
}

/// 全平台：ephemeral 档（不保存凭据）——内存库，重启即弃。
#[tokio::test]
async fn w15_ephemeral_memory_store_lifecycle() {
    let (_db, data) = fresh_dir("ephemeral");
    let core = JmailCore::new_ephemeral(data.clone()).expect("ephemeral 构造");
    assert_eq!(core.master_password_mode().await, "ephemeral");
    let id = core.add_account(cfg(), "s3cret-eph".into()).await.expect("入账");
    assert!(id > 0);
    assert_eq!(core.list_accounts().await.unwrap().len(), 1);
    drop(core);
    // 重启 = 全新内存库（账户清零；凭据零落地）
    let core2 = JmailCore::new_ephemeral(data).expect("重启 ephemeral");
    assert_eq!(
        core2.list_accounts().await.unwrap().len(),
        0,
        "内存库重启即弃"
    );
}

/// Windows：DPAPI → portable → 改密 → 切回安装模式 全链（同一 db_key，
/// jmail.db 数据跨模式迁移完好）。
#[cfg(windows)]
#[tokio::test]
async fn w15_master_password_set_change_remove_flow() {
    let (db, data) = fresh_dir("flow");
    // ① 安装模式建档 + 入账
    let core = JmailCore::new(db.clone(), data.clone(), None).expect("DPAPI 首建");
    assert_eq!(core.master_password_mode().await, "windows-dpapi");
    core.add_account(cfg(), "s3cret-w15".into()).await.expect("入账");
    // ② 设置便携主密码（就地重包装）
    core.set_master_password("主密码开发阶段".into()).await.expect("设置主密码");
    assert_eq!(core.master_password_mode().await, "portable-master-password");
    drop(core);
    // ③ 主密码解锁（数据完好：同 db_key）
    let core = JmailCore::new(db.clone(), data.clone(), Some("主密码开发阶段".into()))
        .expect("主密码解锁");
    assert_eq!(core.list_accounts().await.unwrap().len(), 1, "数据跨模式完好");
    // ④ 改密：旧密码错误 → 拒绝（零写盘）
    let err = core
        .change_master_password("错误旧密码".into(), "新主密码XX".into())
        .await
        .expect_err("旧密码错误必须拒绝");
    assert!(err.to_string().contains("主密码错误"), "错误文案: {err}");
    // ⑤ 改密成功 → 新旧验证（新密码 ≥6 字符）
    core.change_master_password("主密码开发阶段".into(), "主密码V2xy".into())
        .await
        .expect("改密");
    drop(core);
    assert!(
        JmailCore::new(db.clone(), data.clone(), Some("主密码开发阶段".into())).is_err(),
        "旧密码已失效"
    );
    let core = JmailCore::new(db.clone(), data.clone(), Some("主密码V2xy".into()))
        .expect("新密码解锁");
    assert_eq!(core.list_accounts().await.unwrap().len(), 1);
    // ⑥ 切回安装模式（DPAPI 重包装）→ None 可开
    core.remove_master_password("主密码V2xy".into()).await.expect("切回安装模式");
    assert_eq!(core.master_password_mode().await, "windows-dpapi");
    drop(core);
    let core = JmailCore::new(db, data, None).expect("DPAPI 重开");
    assert_eq!(core.list_accounts().await.unwrap().len(), 1, "切回后数据完好");
}

/// Windows：非 portable 态调改密/切回 → 明确 Config 错误（口径护栏）。
#[cfg(windows)]
#[tokio::test]
async fn w15_mode_guard_errors() {
    let (db, data) = fresh_dir("guard");
    let core = JmailCore::new(db.clone(), data.clone(), None).expect("DPAPI 首建");
    let err = core
        .change_master_password("a".into(), "b".into())
        .await
        .expect_err("DPAPI 态改密必须拒绝");
    assert!(err.to_string().contains("便携主密码模式"), "文案: {err}");
    let err = core
        .remove_master_password("a".into())
        .await
        .expect_err("DPAPI 态切回必须拒绝");
    assert!(err.to_string().contains("便携主密码模式"), "文案: {err}");
    let err = core
        .set_master_password("abc".into())
        .await
        .expect_err("过短主密码必须拒绝");
    assert!(err.to_string().contains("6 个字符"), "文案: {err}");
}
