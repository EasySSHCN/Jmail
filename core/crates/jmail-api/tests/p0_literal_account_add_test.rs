//! P0（0.8.21）端到端回归：添加账号时 Sent / Drafts 夹 28.9MB 大邮件慢速 literal
//! 不再让整个添加账号失败。
//!
//! 复现的线上事故（项目负责人 截图）：cto@example.test（IMAP/SMTP 登录成功）添加账号后，
//! `sync_account` 报「协议层: 协议响应异常: 2 个文件夹同步失败：Sent/Drafts：
//! 字面量读取超时：声明 28962727 字节，3000ms 内未收齐」→ UI 显示添加账号失败。
//!
//! 本用例用 mock IMAP（明文、无真实凭据、MACP 主密码测试库 `pw123`）：
//! - Sent Items 1 封 28,962,727 字节正文（分块 2MiB / 250ms，单封 >3s）；
//! - Drafts 1 封 2MiB 正文（分块 256KiB / 500ms，同样 >3s，模拟第二失败夹；
//!   用 2MiB 控制 debug 构建下解码/入库的测试耗时）；
//! - `add_account` 成功 → `sync_account` 必须返回 Ok、无「文件夹同步失败」事件、
//!   三夹全部 is_synced=true、大邮件正文完整入库。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{
    spawn_mini_imap, LiteralFault, MiniImapConfig, MockMessage,
};
use std::time::Duration;

const BIG_LITERAL: usize = 28_962_727;
/// Drafts 的第二封大邮件（慢速 >3s，但比 28.9MB 小，控制 debug 测试耗时）。
const DRAFTS_LITERAL: usize = 2 * 1024 * 1024;
/// mock 分块：2MiB/块，块间 250ms → 28.9MB 约 3.25s（> 旧实现 3s 整段超时）。
const CHUNK: usize = 2 * 1024 * 1024;
const CHUNK_DELAY: Duration = Duration::from_millis(250);
/// Drafts 分块：256KiB/块，块间 500ms → 2MiB 约 3.5s（> 3s）。
const DRAFTS_CHUNK: usize = 256 * 1024;
const DRAFTS_CHUNK_DELAY: Duration = Duration::from_millis(500);

struct CollectingCb(std::sync::Mutex<Vec<String>>);
impl SyncProgressCallback for CollectingCb {
    fn on_event(&self, ev: SyncEventRecord) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{} {} {}", ev.kind, ev.folder.unwrap_or_default(), ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_p0_literal_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(imap_port: u16) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("测试人".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(imap_port as i64),
        imap_security: Some(Security::None),
        smtp_host: Some("127.0.0.1".into()),
        smtp_port: Some(1),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

fn big_body(len: usize) -> String {
    let mut s = String::with_capacity(len + 16);
    while s.len() < len {
        s.push_str("0123456789abcdef");
    }
    s.truncate(len);
    s
}

#[tokio::test(flavor = "multi_thread")]
async fn add_account_succeeds_when_sent_and_drafts_have_slow_28mb_literals() {
    let big = big_body(BIG_LITERAL);
    let drafts_body = big_body(DRAFTS_LITERAL);
    let mut cfg = MiniImapConfig::new(
        "me@local.test",
        "pw123",
        vec![MockMessage::new(1, "收件箱", "a@x.test", "me@local.test", "收件箱正文")],
    )
    .with_folder_messages(
        "Sent Items",
        vec![MockMessage::new(1, "大附件已发送", "a@x.test", "me@local.test", &big)],
    )
    .with_folder_messages(
        "Drafts",
        vec![MockMessage::new(1, "大附件草稿", "a@x.test", "me@local.test", &drafts_body)],
    )
    .with_literal_fault("Sent Items", 1, LiteralFault::slow(CHUNK, CHUNK_DELAY))
    .with_literal_fault("Drafts", 1, LiteralFault::slow(DRAFTS_CHUNK, DRAFTS_CHUNK_DELAY));
    cfg.list_lines = Some(vec![
        r#"* LIST (\HasNoChildren) "/" "INBOX""#.into(),
        r#"* LIST (\Sent) "/" "Sent Items""#.into(),
        r#"* LIST (\Drafts) "/" "Drafts""#.into(),
    ]);
    let imap = spawn_mini_imap(cfg).await;
    let dir = temp_dir("acct");
    let db_path = std::path::Path::new(&dir)
        .join("jmail.db")
        .to_string_lossy()
        .into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");

    // 1) 添加账号（凭据进 keystore，账户建立）
    let account_id = core
        .add_account(account_cfg(imap.addr.port()), "pw123".into())
        .await
        .expect("add_account 成功");

    // 2) 首同步：旧实现此处 Err（2 个文件夹同步失败：Sent/Drafts：字面量读取超时…）
    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    let started = std::time::Instant::now();
    let report = core
        .sync_account(account_id, cb)
        .await
        .expect("大 literal 慢速传输不得再让添加账号失败：sync_account 必须 Ok");
    let elapsed = started.elapsed();
    assert!(
        elapsed > Duration::from_secs(3),
        "用例必须跨过旧 3s 整段超时窗口（单封 28.9MB 传输 >3s）: {elapsed:?}"
    );
    assert_eq!(report.pulled_new, 3, "INBOX + Sent Items + Drafts 各 1 封");

    let folders = core.list_folders(account_id).await.expect("list_folders");
    assert_eq!(folders.len(), 3, "三夹全部落库: {folders:?}");
    for f in &folders {
        assert!(f.is_synced, "文件夹 {} 应同步完成: {f:?}", f.remote_name);
    }
    let sent = folders
        .iter()
        .find(|f| f.special_use == Some(jmail_model::SpecialUse::Sent))
        .expect("Sent Items 可见");
    assert_eq!(sent.remote_name, "Sent Items");
    let drafts = folders
        .iter()
        .find(|f| f.special_use == Some(jmail_model::SpecialUse::Drafts))
        .expect("Drafts 可见");
    assert_eq!(drafts.remote_name, "Drafts");

    // 大邮件正文完整入库（Sent 28,962,727 字节；Drafts 2MiB）
    for (f, expect_len) in [(sent, BIG_LITERAL), (drafts, DRAFTS_LITERAL)] {
        let msgs = core.list_messages(f.id, 0, 10).await.expect("list_messages");
        assert_eq!(msgs.len(), 1, "{} 应 1 封", f.remote_name);
        let detail = core.get_message(msgs[0].id).await.expect("get_message");
        assert_eq!(
            detail.body_text.len(),
            expect_len,
            "{} 的慢速大 literal 正文必须完整（不再被 3s 超时截断）",
            f.remote_name
        );
    }
}
