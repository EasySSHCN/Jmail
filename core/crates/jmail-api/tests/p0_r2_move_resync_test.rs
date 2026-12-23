//! P0 R2 热修（2026-12-22）：无 COPYUID 服务器路径回归（真实服务器全静默失败根因）。
//! 场景：
//! ① 无 COPYUID → 目标夹 Message-ID UID SEARCH 精确锁定 new_uid（不再盲推定
//!    UIDNEXT-1），且源夹 \Deleted 清理不再因选中夹切换而失效；
//! ② 推定/回退 new_uid 与目标夹既有行撞 UNIQUE(folder_id,uid,uidvalidity)
//!    → 降级为无 uid 迁移 + 目标夹 needs_resync 标记，远端 COPY 已成功不回滚
//!    （UI 语义 =「已移动，详情稍后同步」，不再静默失败）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_smtp, CopyUidStyle, MiniImapConfig,
    MockMessage,
};
use std::sync::Mutex;

struct SilentCb(Mutex<Vec<String>>);
impl SyncProgressCallback for SilentCb {
    fn on_event(&self, ev: SyncEventRecord) {
        let _ = self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_p0_r2_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(email: &str, imap_port: u16, smtp_port: u16) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: email.into(),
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

/// 装配：mock IMAP（CopyUidStyle::Missing = 无 UIDPLUS 老服务器）+ 核心 + 账户 + 首同步。
fn missing_copyuid_cfg() -> MiniImapConfig {
    MiniImapConfig {
        copy_uid_style: CopyUidStyle::Missing,
        list_lines: Some(vec![
            r#"* LIST (\HasNoChildren) "/" INBOX"#.into(),
            r#"* LIST (\Archive) "/" "Archive""#.into(),
        ]),
        ..MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())
    }
}

async fn setup_with(tag: &str, cfg: MiniImapConfig) -> (JmailCore, jmail_protocol::testmock::MiniImap, i64, i64, i64) {
    let imap = spawn_mini_imap(cfg).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir(tag);
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg("me@local.test", imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("首同步");
    let folders = core.list_folders(account_id).await.expect("folders");
    let inbox = folders
        .iter()
        .find(|f| f.remote_name == "INBOX" && f.is_synced)
        .expect("INBOX 已同步")
        .id;
    let archive = folders
        .iter()
        .find(|f| f.remote_name == "Archive" && f.is_synced)
        .expect("Archive 已同步")
        .id;
    (core, imap, account_id, inbox, archive)
}

/// ① 无 COPYUID → 目标夹 Message-ID UID SEARCH 精确锁定 new_uid（4242003 =
///    mock 真实 COPYUID 公式 uidvalidity*1000+len+1，证明走了 SEARCH 而非
///    UIDNEXT-1/无回写）；源夹 \Deleted + CLOSE 正常执行（重选源夹修复生效）。
#[tokio::test(flavor = "multi_thread")]
async fn p0_r2_no_copyuid_search_pins_new_uid_and_cleanup_survives() {
    let cfg = missing_copyuid_cfg();
    let imap = spawn_mini_imap(cfg.clone()).await;
    // 注入：目标夹按源件 Message-ID 检索命中 mock 真实新 uid（模拟服务器真实落位；
    // fixture msgs[0] = uid 2 → Message-ID "<2@mock.local>"）
    imap.control.set_search_header_hits("<2@mock.local>", vec![4242_003]);
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("search");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg("me@local.test", imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("首同步");
    let folders = core.list_folders(account_id).await.expect("folders");
    let inbox = folders.iter().find(|f| f.remote_name == "INBOX" && f.is_synced).expect("INBOX").id;
    let archive = folders.iter().find(|f| f.remote_name == "Archive" && f.is_synced).expect("Archive").id;

    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let id0 = msgs[0].id;
    let before = imap.control.commands().len();

    core.move_message(id0, archive).await.expect("move ok");

    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    // SEARCH 精确定位发生在目标夹
    assert!(
        replay.iter().any(|c| c.contains("UID SEARCH HEADER Message-ID")),
        "无 COPYUID 必须走目标夹 Message-ID SEARCH: {replay:?}"
    );
    // 源夹清理不再因选中夹切换失效：\Deleted 与 CLOSE 均真实送达
    assert!(replay.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")), "源夹 \\Deleted: {replay:?}");
    assert!(replay.iter().any(|c| c.contains(" CLOSE")), "源夹 CLOSE: {replay:?}");
    // 本地：行落在目标夹且 uid = SEARCH 命中的真实新 uid（非 UIDNEXT 推定/不回写）
    let after = core.list_messages(archive, 0, 10).await.expect("dst");
    let m = after.iter().find(|x| x.id == id0).expect("moved row");
    assert_eq!(m.uid, 4242_003, "uid 必须为 SEARCH 精确锁定值: {} / {replay:?}", m.uid);
    assert!(core.list_messages(inbox, 0, 10).await.expect("src").iter().all(|x| x.id != id0), "源夹不含 id0");
    // 目标夹未被标记 needs_resync（精确路径无需降级）
    let st = core.folder_sync_state(archive).await.expect("sync_state");
    assert!(!st.contains("needs_resync\":true"), "精确路径不得误标 resync: {st}");
}

/// ② 撞键 → 降级：目标夹已有 uid=99 行，注入 SEARCH 命中 99（模拟 UIDNEXT-1/
///    回退推定与既有行冲突）→ move_messages_batch 不整体回滚远端（UID COPY +
///    \\Deleted + CLOSE 全送达），本地行以无 uid 形态落位 + needs_resync 标记 +
///    resynced 上报（UI 提示「已移动，详情稍后同步」）。
#[tokio::test(flavor = "multi_thread")]
async fn p0_r2_uid_collision_degrades_to_resync_without_remote_rollback() {
    // Archive 预置一封 uid=99（撞键目标行）
    let mut cfg = missing_copyuid_cfg();
    cfg.folder_messages.insert(
        "Archive".into(),
        vec![MockMessage::new(99, "archived", "a@x.test", "me@local.test", "old row")],
    );
    let (core, imap, _account_id, inbox, archive) = setup_with("collision", cfg).await;
    // 注入：目标夹按源件 Message-ID 检索命中 99（= 与既有行撞 UNIQUE）
    imap.control.set_search_header_hits("<1@mock.local>", vec![99]);

    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let id0 = msgs[0].id;
    let before = imap.control.commands().len();

    let res = core.move_messages_batch(vec![id0], archive).await.expect("batch ok");
    assert!(res.moved.contains(&id0), "降级项仍计 moved: {:?}", res.moved);
    assert_eq!(res.resynced, vec![id0], "resynced 上报降级项: {:?}", res.resynced);
    assert!(res.failed.is_empty(), "降级不是失败: {:?}", res.failed);

    // 远端不回滚：COPY / \Deleted / CLOSE 全送达（远端已成功语义保留）
    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    assert!(replay.iter().any(|c| c.contains("UID COPY")), "远端 COPY 已执行: {replay:?}");
    assert!(replay.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")), "源夹清理: {replay:?}");
    assert!(replay.iter().any(|c| c.contains(" CLOSE")), "源夹 CLOSE: {replay:?}");

    // 本地：行已落位目标夹（无 uid 回写 → 保持旧 uid，同步按 message_id 归位）
    let after = core.list_messages(archive, 0, 10).await.expect("dst");
    assert!(after.iter().any(|x| x.id == id0), "降级项已本地落位目标夹");
    assert!(core.list_messages(inbox, 0, 10).await.expect("src").iter().all(|x| x.id != id0), "源夹不含 id0");
    // 目标夹 needs_resync 标记已置位（sync_state JSON，无 schema 变更）
    let st = core.folder_sync_state(archive).await.expect("sync_state");
    assert!(st.contains("needs_resync\":true"), "目标夹必须标记 needs_resync: {st}");
}
