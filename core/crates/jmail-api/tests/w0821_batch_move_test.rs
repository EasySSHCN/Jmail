//! Windows 0.8.21（R-20261220-006）：批量 move 后端回归（mock IMAP 全链）。
//! 覆盖：批量全成（单连接/单 EXPUNGE）、部分失败隔离、跨账号、去重/空集、
//! 未同步目标夹本地先行 + 回放不重复、已同步目标夹离线全失败不丢数据、
//! 组内 stale 收敛（不改其它项语义）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_smtp, MiniImapConfig,
};
use std::sync::Mutex;

struct SilentCb(Mutex<Vec<String>>);
impl SyncProgressCallback for SilentCb {
    fn on_event(&self, ev: SyncEventRecord) {
        let _ = self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w0821_batch_{}_{}", tag, std::process::id()));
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

/// 公共装配：mock IMAP（带 Archive 已同步空夹）/SMTP + 核心 + 账户 + 首同步。
/// 返回 (core, imap, smtp, account_id, inbox_id, archive_id)。
async fn setup(
    tag: &str,
) -> (
    JmailCore,
    jmail_protocol::testmock::MiniImap,
    jmail_protocol::testmock::MiniSmtp,
    i64,
    i64,
    i64,
) {
    let base = MiniImapConfig::new("me@local.test", "pw123", default_mock_messages());
    let cfg = MiniImapConfig {
        list_lines: Some(vec![
            r#"* LIST (\HasNoChildren) "/" INBOX"#.into(),
            r#"* LIST (\Archive) "/" "Archive""#.into(),
        ]),
        ..base
    };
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
    (core, imap, smtp, account_id, inbox, archive)
}

/// ① 批量全成：已同步目标夹 → 一次 LOGIN/SELECT 源夹、逐封 COPY、合并一次
///    \Deleted STORE、一次 CLOSE（EXPUNGE）；本地全部迁移到目标夹。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_all_success_single_session_single_expunge() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("all_ok").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    assert_eq!(msgs.len(), 2, "fixture INBOX 两封");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    let uids: Vec<i64> = msgs.iter().map(|m| m.uid).collect();

    let before = imap.control.commands().len();
    let res = core.move_messages_batch(ids.clone(), archive).await.expect("batch move");
    assert!(res.failed.is_empty(), "全成不得有失败: {:?}", res.failed);
    assert_eq!(res.moved, ids, "moved 覆盖全部输入（保序）");

    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    let logins = replay.iter().filter(|c| c.starts_with("LOGIN") || c.contains(" LOGIN ")).count();
    assert_eq!(logins, 1, "整组必须只登录一次: {replay:?}");
    let copies = replay.iter().filter(|c| c.contains("UID COPY")).count();
    assert_eq!(copies, 2, "逐封 COPY 各一次: {replay:?}");
    let deletes: Vec<&String> = replay
        .iter()
        .filter(|c| c.contains("+FLAGS.SILENT (\\Deleted)"))
        .collect();
    assert_eq!(deletes.len(), 1, "批量 \\Deleted 合并为一条: {replay:?}");
    // 解析合并 uid-set（两句顺序由处理顺序决定，按集合比较）
    let uid_set_str = deletes[0]
        .split("UID STORE ")
        .nth(1)
        .expect("UID STORE 行")
        .split(' ')
        .next()
        .expect("uid-set");
    let mut got: Vec<i64> = uid_set_str
        .split(',')
        .filter_map(|s| s.parse::<i64>().ok())
        .collect();
    got.sort_unstable();
    let mut want = uids.clone();
    want.sort_unstable();
    assert_eq!(got, want, "合并 uid-set 必须恰为全部成功 COPY 的 uid: {}", deletes[0]);
    let closes = replay.iter().filter(|c| c.trim_end().ends_with(" CLOSE") || c.contains(" CLOSE")).count();
    assert_eq!(closes, 1, "EXPUNGE(CLOSE) 整组只一次: {replay:?}");

    // 本地迁移：源夹空、目标夹 2 封
    assert!(core.list_messages(inbox, 0, 10).await.expect("src").is_empty(), "源夹已移空");
    let moved = core.list_messages(archive, 0, 10).await.expect("dst");
    assert_eq!(moved.len(), 2, "目标夹两封");
    for id in &ids {
        assert!(moved.iter().any(|m| m.id == *id), "message {id} 已迁移目标夹");
    }
}

/// ② 部分失败隔离：不存在 message_id 入 failed，其余照常移动，本地不受影响。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_partial_failure_isolates_each_message() {
    let (core, _imap, _smtp, _account_id, inbox, archive) = setup("partial").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    let ghost = 999_999i64;

    let mut input = ids.clone();
    input.push(ghost);
    let res = core.move_messages_batch(input, archive).await.expect("batch partial");
    assert_eq!(res.moved, ids, "其余项照常成功");
    assert_eq!(res.failed.len(), 1, "仅不存在项失败: {:?}", res.failed);
    assert_eq!(res.failed[0].message_id, ghost);
    assert!(!res.failed[0].error.is_empty(), "失败项带可读 error");
    assert!(core.list_messages(inbox, 0, 10).await.expect("src").is_empty());
    assert_eq!(core.list_messages(archive, 0, 10).await.expect("dst").len(), 2);
}

/// ③ 空集 / 重复 id 去重 / 目标夹不存在（整批 Err）。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_empty_dedupe_and_missing_target() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("dedupe").await;
    let before = imap.control.commands().len();
    let res = core.move_messages_batch(Vec::new(), archive).await.expect("empty");
    assert!(res.moved.is_empty() && res.failed.is_empty(), "空集返回空结果");
    assert_eq!(imap.control.commands().len(), before, "空集不得触网");

    let err = core.move_messages_batch(vec![1], 98_765).await.expect_err("target missing");
    assert!(matches!(err, JmailError::NotFound(_)), "目标夹不存在 → NotFound: {err:?}");

    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let id0 = msgs[0].id;
    let before = imap.control.commands().len();
    let res = core.move_messages_batch(vec![id0, id0], archive).await.expect("dedupe");
    assert_eq!(res.moved, vec![id0], "重复 id 只处理一次");
    assert!(res.failed.is_empty());
    let replay = &imap.control.commands()[before..];
    assert_eq!(replay.iter().filter(|c| c.contains("UID COPY")).count(), 1, "重复 id 不得重复 COPY: {replay:?}");
    assert!(core.list_messages(archive, 0, 10).await.expect("dst").iter().any(|m| m.id == id0));
}

/// ④ 跨账号目标夹：该封入 failed（不中断同批其他项），本地不变。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_cross_account_item_fails_without_moving() {
    let (core_a, imap_a, _smtp_a, _account_a, inbox_a, _archive_a) = setup("xa").await;
    // 第二账户（独立 mock，账号 B 的文件夹 id 与账号 A 不同）
    let imap_b = spawn_mini_imap(MiniImapConfig::new(
        "other@local.test",
        "pw123",
        default_mock_messages(),
    ))
    .await;
    let smtp_b =
        spawn_mini_smtp(Some(10_485_760), Some(("other@local.test".into(), "pw123".into()))).await;
    let account_b = core_a
        .add_account(
            account_cfg("other@local.test", imap_b.addr.port(), smtp_b.addr.port()),
            "pw123".into(),
        )
        .await
        .expect("add account B");
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core_a.sync_account(account_b, cb).await.expect("sync B");
    let inbox_b = core_a
        .list_folders(account_b)
        .await
        .expect("folders B")
        .into_iter()
        .find(|f| f.remote_name == "INBOX")
        .expect("INBOX B")
        .id;

    let msgs = core_a.list_messages(inbox_a, 0, 10).await.expect("msgs A");
    let id0 = msgs[0].id;
    let before_a = imap_a.control.commands().len();
    let res = core_a.move_messages_batch(vec![id0], inbox_b).await.expect("batch");
    assert!(res.moved.is_empty(), "跨账号项不得成功");
    assert_eq!(res.failed.len(), 1);
    assert_eq!(res.failed[0].message_id, id0);
    assert!(res.failed[0].error.contains("跨账号"), "error={}", res.failed[0].error);
    assert_eq!(imap_a.control.commands().len(), before_a, "跨账号项不得触网/触其它账号");
    assert!(core_a.list_messages(inbox_a, 0, 10).await.expect("msgs A").iter().any(|m| m.id == id0));
}

/// ⑤ 目标夹未同步（本地先行）：整批不触网；有效项入 sync_op + 本地迁移；
///    不存在项 failed 不产生 op；收取回放逐封 COPY 且二次收取零重复。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_unsynced_target_offline_first_then_replay_once() {
    let (core, imap, _smtp, account_id, inbox, _archive) = setup("unsynced").await;
    let target = core.create_folder(account_id, None, "BatchTarget").await.expect("create_folder");
    assert!(!target.is_synced, "新建夹未同步");

    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    let mut input = ids.clone();
    input.push(555_555);

    let before = imap.control.commands().len();
    let res = core.move_messages_batch(input, target.id).await.expect("batch offline-first");
    assert_eq!(res.moved, ids, "有效项本地先行成功");
    assert_eq!(res.failed.len(), 1);
    assert_eq!(res.failed[0].message_id, 555_555);
    assert_eq!(imap.control.commands().len(), before, "未同步目标夹不得触网");

    assert!(core.list_messages(inbox, 0, 10).await.expect("src").is_empty(), "源夹本地已移空");
    let local = core.list_messages(target.id, 0, 10).await.expect("dst");
    assert_eq!(local.len(), 2, "目标夹本地立即可见");

    // 入队：每个成功项恰一条 Move op（失败项不入队）
    {
        let db = core.db();
        let g = db.lock().unwrap();
        let ops = g.pending_sync_ops(account_id, 100).unwrap();
        assert_eq!(ops.len(), 2, "两个成功项各入队一条 Move op（失败项不入队）");
        for o in &ops {
            let v: serde_json::Value = serde_json::from_str(&o.payload_json).expect("payload json");
            assert_eq!(v["op"], "move_message", "载荷形状与单封一致");
            assert_eq!(v["target_remote"], "BatchTarget");
            let mid = v["message_id"].as_i64().expect("message_id");
            let uid = v["uid"].as_i64().expect("uid");
            assert_eq!(mid, uid, "fixture message.id 与 uid 同序");
        }
    }
    // 回放：现有 sync 引擎每轮 CLOSE(EXPUNGE) 后不清自身 selected 缓存，同轮同源夹的
    // 第二条 Move op 会退避到下一轮（jmail-sync 既有行为，本批不改 engine）——
    // 因此按多轮收取断言最终收敛，且每条成功项恰回放一次 COPY。
    let mut copy_total = 0usize;
    let mut rounds = 0usize;
    while copy_total < 2 && rounds < 5 {
        rounds += 1;
        let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
        core.sync_account(account_id, cb).await.expect("回放轮");
        copy_total = imap.control.commands()[before..]
            .iter()
            .filter(|c| c.contains("UID COPY"))
            .count();
    }
    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    assert_eq!(copy_total, 2, "每个成功项恰回放一次 COPY（失败项不入队）: {replay:?}");
    let copied_rounds = replay.iter().filter(|c| c.contains("UID COPY")).count();
    assert_eq!(copied_rounds, 2, "不得重复 COPY: {replay:?}");
    assert!(replay.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")), "回放收尾 \\Deleted");
    assert!(replay.iter().any(|c| c.contains(" CLOSE")), "回放收尾 CLOSE");

    // 收敛：pending 清空，再一轮收取零 COPY（不重复 op）
    {
        let db = core.db();
        let g = db.lock().unwrap();
        let ops = g.pending_sync_ops(account_id, 100).unwrap();
        assert!(ops.is_empty(), "回放收敛后无遗留 pending op: {ops:?}");
    }
    let before2 = imap.control.commands().len();
    let cb2 = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb2).await.expect("收敛轮");
    let replay2 = &imap.control.commands()[before2..];
    assert!(
        !replay2.iter().any(|c| c.contains("UID COPY")),
        "意图收敛后不得重复 COPY: {replay2:?}"
    );
}

/// ⑥ 已同步目标夹 + 服务器不可达：整批 failed、零本地迁移、不丢数据。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_synced_target_offline_all_failed_no_data_loss() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("offline").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    imap.control.shutdown();
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;

    let res = core.move_messages_batch(ids.clone(), archive).await.expect("batch returns per-item failures");
    assert!(res.moved.is_empty(), "离线整批不得计成功: {:?}", res.moved);
    let failed_ids: Vec<i64> = res.failed.iter().map(|f| f.message_id).collect();
    assert_eq!(failed_ids, ids, "全部项入 failed");
    assert!(res.failed.iter().all(|f| !f.error.is_empty()), "失败项带原因");
    assert_eq!(core.list_messages(inbox, 0, 10).await.expect("src").len(), 2, "源夹数据原位保留");
    assert!(core.list_messages(archive, 0, 10).await.expect("dst").is_empty(), "目标夹无伪造迁移");
}

/// ⑦ 组内 stale 收敛（源件服务端已被清理）：该封本地迁移且不写 uid；同组其他封
///    正常 COPY + 合并 \Deleted 只含已 COPY 的 uid。
#[tokio::test(flavor = "multi_thread")]
async fn w0821_batch_stale_item_converges_without_polluting_cleanup() {
    let (core, imap, _smtp, _account_id, inbox, _archive) = setup("stale").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    assert_eq!(msgs.len(), 2);
    let (id1, uid1) = (msgs[0].id, msgs[0].uid);
    let (id2, uid2) = (msgs[1].id, msgs[1].uid);

    // uid2 的 COPY 被拒（stale 文案）；复核零命中 → 本地迁移收敛，无重试
    imap.control.set_copy_reject_uid(Some(uid2 as u32));
    imap.control.set_search_header_hits(&format!("<{uid2}@mock.local>"), vec![]);

    let before = imap.control.commands().len();
    let res = core.move_messages_batch(vec![id1, id2], inbox).await.expect("batch stale");
    assert_eq!(res.moved.len(), 2, "stale 收敛项与正常项均成功: {:?}", res.failed);
    assert!(res.failed.is_empty());

    let replay = &imap.control.commands()[before..];
    assert_eq!(replay.iter().filter(|c| c.contains("UID COPY")).count(), 2, "uid1 COPY + uid2 被拒各一次（无重试）: {replay:?}");
    assert!(replay.iter().any(|c| c.contains("UID SEARCH HEADER Message-ID")), "先复核 Message-ID");
    let deletes: Vec<&String> = replay.iter().filter(|c| c.contains("+FLAGS.SILENT (\\Deleted)")).collect();
    assert_eq!(deletes.len(), 1);
    assert!(deletes[0].contains(&format!("UID STORE {uid1} ")), "\\Deleted 只含已 COPY 的 uid1: {}", deletes[0]);
    assert!(!deletes[0].contains(','), "stale 项 uid2 不得混入批量 \\Deleted: {}", deletes[0]);
    assert_eq!(replay.iter().filter(|c| c.contains(" CLOSE")).count(), 1);

    // 本地：两封均仍在本夹（迁移到同夹）；uid1 回写 COPYUID，uid2 保持原 uid
    let after = core.list_messages(inbox, 0, 10).await.expect("after");
    let m1 = after.iter().find(|m| m.id == id1).expect("m1");
    let m2 = after.iter().find(|m| m.id == id2).expect("m2");
    assert_eq!(m1.uid, 4242003, "uid1 COPYUID 回写");
    assert_eq!(m2.uid, uid2, "stale 收敛项不回写 uid");
}
