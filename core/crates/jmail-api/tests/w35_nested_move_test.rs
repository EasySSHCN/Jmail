//! W35 R-20261204-103⑪ 追加：目标夹未同步（本地先行夹）时 move/copy 的
//! ADR v0.2b 离线容错闭环门面测试——
//! ① move：本地先行零触网（mock 命令记录零增长）→ 收取回放自动 UID COPY 补偿；
//! ② copy：本地插副本零触网 → 回放远端 COPY；
//! ③ 已同步目标夹直连原语义不回归（命令记录增长 + 触网 COPY）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, spawn_mini_smtp, MiniImapConfig};
use std::sync::Mutex;

struct SilentCb(Mutex<Vec<String>>);
impl SyncProgressCallback for SilentCb {
    fn on_event(&self, ev: SyncEventRecord) {
        self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w35_nested_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(imap_port: u16, smtp_port: u16) -> AccountConfig {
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
        smtp_port: Some(smtp_port as i64),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

/// 公共装配：mock IMAP/SMTP + 核心实例 + 账户 + 首同步（INBOX 两封）。
/// 返回 (core, imap mock, account_id, INBOX folder_id)。
async fn setup(tag: &str) -> (JmailCore, jmail_protocol::testmock::MiniImap, jmail_protocol::testmock::MiniSmtp, i64, i64) {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir(tag);
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("首同步");
    let inbox = core
        .list_folders(account_id)
        .await
        .expect("folders")
        .into_iter()
        .find(|f| f.remote_name == "INBOX" && f.is_synced)
        .expect("INBOX 已同步");
    (core, imap, smtp, account_id, inbox.id)
}

/// ① 未同步目标夹 move：本地先行不触网（命令记录零增长）+ 本地立即可见 +
/// 收取回放自动远端 COPY 补偿（SELECT→UID COPY→\Deleted→CLOSE）。
#[tokio::test(flavor = "multi_thread")]
async fn w35_move_to_unsynced_target_is_offline_first_then_replayed() {
    let (core, imap, _smtp, account_id, inbox_id) = setup("move").await;

    // 本地先行建夹（is_synced=false；mock CREATE 尽力而为成功，但行标志未收取=未同步）
    let target = core.create_folder(account_id, None, "L1").await.expect("create_folder");
    assert!(!target.is_synced, "新建夹未收取 → 未同步");

    let msgs = core.list_messages(inbox_id, 0, 1).await.expect("msgs");
    assert_eq!(msgs.len(), 1);
    let (mid, subject) = (msgs[0].id, msgs[0].subject.clone());

    // 本地先行：零触网（mock 命令记录零增长）+ 立即成功
    let cmds_before = imap.control.commands().len();
    core.move_message(mid, target.id).await.expect("本地先行 move 成功");
    assert_eq!(
        imap.control.commands().len(),
        cmds_before,
        "未同步目标夹 move 不得触网: {:?}",
        &imap.control.commands()[cmds_before..]
    );

    // 本地立即可见：邮件已在目标夹
    let moved = core.list_messages(target.id, 0, 10).await.expect("target msgs");
    assert_eq!(moved.len(), 1, "本地先行落位");
    assert_eq!(moved[0].subject, subject);

    // 收取回放补偿：远端 COPY 落地（SELECT 源 → UID COPY → \Deleted → CLOSE）
    let cmds_after_move = imap.control.commands().len();
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("回放轮");
    let cmds = imap.control.commands();
    let replay = &cmds[cmds_after_move..];
    assert!(replay.iter().any(|c| c.contains("UID COPY")), "回放必须远端 COPY: {replay:?}");
    assert!(replay.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")), "move 收尾 \\Deleted: {replay:?}");
    assert!(replay.iter().any(|c| c.to_ascii_uppercase().contains(" CLOSE")), "move 收尾 CLOSE: {replay:?}");
    // COPYUID 真实 uid 回写（mock dst = 4242*1000+2+1 = 4242003）
    let moved2 = core.list_messages(target.id, 0, 10).await.expect("after replay");
    assert_eq!(moved2[0].uid, 4242003, "COPYUID 回写: uid={}", moved2[0].uid);
    // 意图队列清空：再一轮收取零 COPY（幂等收敛）
    let cmds2 = imap.control.commands().len();
    let cb2 = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb2).await.expect("收敛轮");
    let replay2 = &imap.control.commands()[cmds2..];
    assert!(!replay2.iter().any(|c| c.contains("UID COPY")), "意图已收敛不得重复 COPY: {replay2:?}");
}

/// ② 未同步目标夹 copy：本地插副本零触网 + 回放远端 COPY（源件保留）。
#[tokio::test(flavor = "multi_thread")]
async fn w35_copy_to_unsynced_target_is_offline_first_then_replayed() {
    let (core, imap, _smtp, account_id, inbox_id) = setup("copy").await;
    let target = core.create_folder(account_id, None, "L1").await.expect("create_folder");

    let msgs = core.list_messages(inbox_id, 0, 1).await.expect("msgs");
    let (mid, subject) = (msgs[0].id, msgs[0].subject.clone());

    let cmds_before = imap.control.commands().len();
    core.copy_message(mid, target.id).await.expect("本地先行 copy 成功");
    assert_eq!(
        imap.control.commands().len(),
        cmds_before,
        "未同步目标夹 copy 不得触网: {:?}",
        &imap.control.commands()[cmds_before..]
    );
    // 本地副本立即可见；源件仍在 INBOX
    let copies = core.list_messages(target.id, 0, 10).await.expect("copy msgs");
    assert_eq!(copies.len(), 1, "本地副本插入");
    assert_eq!(copies[0].subject, subject);
    let src = core.list_messages(inbox_id, 0, 10).await.expect("src msgs");
    assert_eq!(src.len(), 2, "copy 不删源");

    // 回放：远端 COPY 落地；目标夹本地行数不变（副本行已由本地先行插入）
    let cmds_after_copy = imap.control.commands().len();
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("回放轮");
    let replay = &imap.control.commands()[cmds_after_copy..];
    assert!(replay.iter().any(|c| c.contains("UID COPY")), "回放必须远端 COPY: {replay:?}");
    assert!(!replay.iter().any(|c| c.contains("\\Deleted")), "copy 不删源: {replay:?}");
    let copies2 = core.list_messages(target.id, 0, 10).await.expect("after replay");
    assert_eq!(copies2.len(), 1, "回放不重复插行（本地先行已插入）");
}

/// ③ 已同步目标夹直连不回归：move 到 INBOX（is_synced=true）→ 远端先行 COPY，
/// 命令记录增长（触网），本地迁移 + uid 回写走原语义。
#[tokio::test(flavor = "multi_thread")]
async fn w35_move_to_synced_target_stays_direct() {
    let (core, imap, _smtp, _account_id, inbox_id) = setup("direct").await;
    let folders = core.list_folders(_account_id).await.expect("folders");
    let target = folders.iter().find(|f| f.remote_name == "INBOX").expect("INBOX").clone();
    let _ = inbox_id;

    let msgs = core.list_messages(target.id, 0, 2).await.expect("msgs");
    let mid = msgs[0].id;

    let cmds_before = imap.control.commands().len();
    core.move_message(mid, target.id).await.expect("直连 move 成功");
    let cmds = imap.control.commands();
    assert!(cmds.len() > cmds_before, "已同步目标夹走远端先行（触网）");
    let replay = &cmds[cmds_before..];
    assert!(replay.iter().any(|c| c.contains("UID COPY")), "直连必须远端 COPY: {replay:?}");
    // 本地迁移生效（INBOX 内保留——同夹转移 = uid 回写收敛）
    let after = core.list_messages(target.id, 0, 10).await.expect("after move");
    assert!(after.iter().any(|m| m.id == mid), "邮件行仍在目标夹");
}
