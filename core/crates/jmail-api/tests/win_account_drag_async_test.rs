//! 相关改进（Windows 后端；mock IMAP/本地库；不触真网）：
//! ① 同账号移动本地先行：命令立即返回时本地已迁移，后台 IMAP 稍后完成；
//! ② 后台失败：事件带服务器原文错误 + 本地 N 封事务性移回原文件夹；
//! ③ 批量部分失败：整体回滚（不清理源夹、反向清理已 COPY 的目标副本）、逐项清楚；
//! ④ 幂等：requestId 重放 / 已在目标夹 / 回滚幂等；
//! ⑤ 跨账号复制：目标账号 APPEND 新增副本、源账号原邮件保留；
//! ⑥ 跨账号复制批量逐项失败 + 幂等跳过 + 重试补齐；
//! ⑦ 目标账号为 POP3：拒绝并返回原因（不执行任何 APPEND/迁移）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_pop3, spawn_mini_smtp, MiniImap,
    MiniImapConfig, MiniPop3Config, MiniSmtp,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct SilentCb(Mutex<Vec<String>>);
impl SyncProgressCallback for SilentCb {
    fn on_event(&self, ev: SyncEventRecord) {
        let _ = self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!(
        "jmail_win_transfer_{}_{}",
        tag,
        std::process::id()
    ));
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

fn archive_list_lines() -> Option<Vec<String>> {
    Some(vec![
        r#"* LIST (\HasNoChildren) "/" INBOX"#.into(),
        r#"* LIST (\Archive) "/" "Archive""#.into(),
    ])
}

async fn sync_now(core: &JmailCore, account_id: i64) {
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("sync_account");
}

/// 账户 A：mock IMAP（INBOX 两封 + Archive 已同步空夹）+ SMTP + 核心 + 首同步。
async fn setup(
    tag: &str,
) -> (Arc<JmailCore>, MiniImap, MiniSmtp, i64, i64, i64) {
    let cfg = MiniImapConfig {
        list_lines: archive_list_lines(),
        ..MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())
    };
    let imap = spawn_mini_imap(cfg).await;
    let smtp = spawn_mini_smtp(
        Some(10_485_760),
        Some(("me@local.test".into(), "pw123".into())),
    )
    .await;
    let dir = temp_dir(tag);
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = Arc::new(JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core"));
    let account_id = core
        .add_account(
            account_cfg("me@local.test", imap.addr.port(), smtp.addr.port()),
            "pw123".into(),
        )
        .await
        .expect("add_account");
    sync_now(&core, account_id).await;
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

/// 在核心上再添加一个 mock IMAP 账户 B（INBOX + Archive 已同步）。
async fn add_account_b(
    core: &Arc<JmailCore>,
    email: &str,
) -> (MiniImap, MiniSmtp, i64, i64, i64) {
    let cfg = MiniImapConfig {
        list_lines: archive_list_lines(),
        ..MiniImapConfig::new(email, "pw123", default_mock_messages())
    };
    let imap = spawn_mini_imap(cfg).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some((email.into(), "pw123".into()))).await;
    let account_id = core
        .add_account(account_cfg(email, imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add account B");
    sync_now(core, account_id).await;
    let folders = core.list_folders(account_id).await.expect("folders B");
    let inbox = folders
        .iter()
        .find(|f| f.remote_name == "INBOX" && f.is_synced)
        .expect("INBOX B")
        .id;
    let archive = folders
        .iter()
        .find(|f| f.remote_name == "Archive" && f.is_synced)
        .expect("Archive B")
        .id;
    (imap, smtp, account_id, inbox, archive)
}

async fn wait_until(mut f: impl FnMut() -> bool, what: &str) {
    for _ in 0..100 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("等待超时: {what}");
}

fn noop_cb() -> WinMoveEventCallback {
    Arc::new(|_ev: WinMoveAsyncEvent| {})
}

#[tokio::test(flavor = "multi_thread")]
async fn win_async_move_local_first_success_is_silent_and_idempotent() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("async_ok").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    assert_eq!(msgs.len(), 2);
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();

    // 让后台 COPY 慢 1.2s，验证命令返回时本地已完成迁移（本地先行）。
    imap.control.set_copy_delay_ms(Some(1200));
    let events: Arc<Mutex<Vec<WinMoveAsyncEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = Arc::clone(&events);
    let cb: WinMoveEventCallback = Arc::new(move |ev: WinMoveAsyncEvent| {
        ev_clone.lock().unwrap().push(ev);
    });
    let before = imap.control.commands().len();

    let accepted = core
        .win_move_messages_local_first(ids.clone(), archive, Some("req-ok".into()), cb)
        .expect("local-first accepted");
    assert_eq!(accepted.moved, ids, "受理回执覆盖本批全部邮件");
    assert!(accepted.already_in_target.is_empty());

    // 命令刚返回：本地已迁移（不等 IMAP）；源夹空、目标夹 2 封。
    assert!(
        core.list_messages(inbox, 0, 10).await.expect("src").is_empty(),
        "本地先行：源文件夹已空"
    );
    assert_eq!(
        core.list_messages(archive, 0, 10).await.expect("dst").len(),
        2,
        "本地先行：目标文件夹立即 2 封"
    );

    // 等后台完成（状态 succeeded），期间成功静默（无事件）。
    let batch_id = accepted.batch_id.clone();
    let core_status = Arc::clone(&core);
    wait_until(
        || {
            core_status
                .win_async_move_status(&batch_id)
                .ok()
                .flatten()
                .map(|v| v["state"] == "succeeded")
                .unwrap_or(false)
        },
        "后台移动成功状态",
    )
    .await;
    assert!(events.lock().unwrap().is_empty(), "成功必须静默（无失败事件）");
    let replay = imap.control.commands()[before..].to_vec();
    assert_eq!(
        replay.iter().filter(|c| c.contains("UID COPY")).count(),
        2,
        "后台逐封 COPY 各一次: {replay:?}"
    );
    assert!(
        replay.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")),
        "源夹清理在全部 COPY 成功后执行: {replay:?}"
    );
    assert_eq!(
        core.list_messages(archive, 0, 10).await.expect("dst").len(),
        2,
        "后台成功后目标夹仍 2 封"
    );

    // 幂等（requestId 重放）：返回同一受理结果，不重复迁移/触网。
    let after_first = imap.control.commands().len();
    let replay_acc = core
        .win_move_messages_local_first(
            ids.clone(),
            archive,
            Some("req-ok".into()),
            noop_cb(),
        )
        .expect("replay accepted");
    assert_eq!(replay_acc, accepted, "同一 requestId 返回同一受理结果");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        imap.control.commands().len(),
        after_first,
        "requestId 重放不得新增任何 IMAP 命令"
    );

    // 幂等（无 requestId，但邮件已在目标夹）：already_in_target，不重复触网/迁移。
    let acc2 = core
        .win_move_messages_local_first(ids.clone(), archive, None, noop_cb())
        .expect("already-in-target accepted");
    assert!(acc2.moved.is_empty(), "已在目标夹不再迁移");
    assert_eq!(acc2.already_in_target, ids, "已在目标夹的 id 全部上报");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        imap.control.commands().len(),
        after_first,
        "已在目标夹的重复调用不得新增 IMAP 命令"
    );
    assert!(events.lock().unwrap().is_empty(), "仍无失败事件");
}

#[tokio::test(flavor = "multi_thread")]
async fn win_async_move_remote_failure_rolls_back_locally_and_emits_raw_error() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("async_fail_conn").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();

    // 服务器不可达：后台连接失败 → 失败事件 + 本地移回。
    imap.control.shutdown();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let events: Arc<Mutex<Vec<WinMoveAsyncEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = Arc::clone(&events);
    let cb: WinMoveEventCallback = Arc::new(move |ev: WinMoveAsyncEvent| {
        ev_clone.lock().unwrap().push(ev);
    });

    let accepted = core
        .win_move_messages_local_first(ids.clone(), archive, Some("req-fail".into()), cb)
        .expect("本地先行受理成功（不等待 IMAP）");
    assert_eq!(accepted.moved, ids);

    let events_check = Arc::clone(&events);
    wait_until(|| !events_check.lock().unwrap().is_empty(), "失败事件").await;
    let ev = events.lock().unwrap()[0].clone();
    assert_eq!(ev.batch_id, accepted.batch_id);
    assert_eq!(ev.state, "failed_rolled_back", "全部本地移回");
    assert_eq!(ev.rolled_back, ids, "rolledBack 覆盖本批全部");
    assert!(ev.rollback_failed.is_empty());
    assert_eq!(ev.moved_count, ids.len());
    assert!(!ev.failed.is_empty(), "必须带具体失败项");
    assert!(
        ev.failed.iter().all(|f| !f.error.is_empty()),
        "失败项带 IMAP/连接错误原文: {:?}",
        ev.failed
    );
    assert!(
        ev.message.contains("移回") && ev.message.contains("移动失败"),
        "摘要须含失败原因与已移回提示: {}",
        ev.message
    );

    // 本地回滚：源夹恢复 2 封、目标夹空。
    assert_eq!(
        core.list_messages(inbox, 0, 10).await.expect("src").len(),
        2,
        "失败后本地 N 封已移回原文件夹"
    );
    assert!(
        core.list_messages(archive, 0, 10).await.expect("dst").is_empty(),
        "失败后目标夹本地无残留"
    );
    // 状态可查
    let st = core.win_async_move_status(&accepted.batch_id).expect("status").expect("status record");
    assert_eq!(st["state"], "failed_rolled_back");
    // 审计日志已收尾（无遗留 pending op）
    {
        let db = core.db();
        let g = db.lock().unwrap();
        assert!(
            g.pending_sync_ops(_account_id, 100).unwrap().is_empty(),
            "失败后台任务已把审计日志标 Failed（不遗留 pending）"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn win_async_move_partial_hard_failure_rolls_back_whole_batch() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("async_partial").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    let uid_fail = msgs[1].uid as u32;
    // 第二封 COPY 硬失败（服务器原文拒绝；区别于 stale 收敛文案）。
    imap.control.set_copy_fail_uid(Some(uid_fail));
    let before = imap.control.commands().len();

    let events: Arc<Mutex<Vec<WinMoveAsyncEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = Arc::clone(&events);
    let cb: WinMoveEventCallback = Arc::new(move |ev: WinMoveAsyncEvent| {
        ev_clone.lock().unwrap().push(ev);
    });
    let accepted = core
        .win_move_messages_local_first(ids.clone(), archive, Some("req-partial".into()), cb)
        .expect("accepted");
    let events_check = Arc::clone(&events);
    wait_until(|| !events_check.lock().unwrap().is_empty(), "部分失败事件").await;
    let ev = events.lock().unwrap()[0].clone();
    assert_eq!(ev.batch_id, accepted.batch_id);
    assert_eq!(ev.state, "failed_rolled_back", "部分失败 → 整批回滚");
    assert_eq!(ev.rolled_back.len(), 2, "两封本地均已移回");
    let fail2 = ev
        .failed
        .iter()
        .find(|f| f.message_id == ids[1])
        .expect("失败项清楚列出");
    assert!(
        fail2.error.contains("[OVERQUOTA] Mailbox is full"),
        "失败项保留服务器原文: {}",
        fail2.error
    );
    let fail1 = ev
        .failed
        .iter()
        .find(|f| f.message_id == ids[0])
        .expect("被连带回滚项同样列出");
    assert!(
        fail1.error.contains("同批其他邮件移动失败") && fail1.error.contains("[OVERQUOTA]"),
        "连带回滚项注明原因原文: {}",
        fail1.error
    );

    // 本地两封都回到源夹、目标夹空（无丢失/无半态）。
    assert_eq!(core.list_messages(inbox, 0, 10).await.expect("src").len(), 2);
    assert!(core.list_messages(archive, 0, 10).await.expect("dst").is_empty());

    // 远端：成功 COPY 的那封不得清理源夹（uid1 不删）；反向清理已 COPY 的目标副本 uid 4242003。
    let replay = imap.control.commands()[before..].to_vec();
    assert_eq!(
        replay.iter().filter(|c| c.contains("UID COPY")).count(),
        2,
        "两封各尝试一次 COPY: {replay:?}"
    );
    assert!(
        !replay.iter().any(|c| c.contains("UID STORE 1 ")),
        "失败路径不得清理源夹 uid1（否则本地回滚后源远端缺件）: {replay:?}"
    );
    assert!(
        replay
            .iter()
            .any(|c| c.contains("UID STORE 4242003 +FLAGS.SILENT (\\Deleted)")),
        "已 COPY 的目标副本（目标新 uid 4242003）被反向标记删除: {replay:?}"
    );

    // 幂等重试：清除故障注入后，用**同一 requestId** 重试（失败后的幂等缓存已撤销）
    // → 正常受理并成功；不丢不重。
    imap.control.set_copy_fail_uid(None);
    let events2: Arc<Mutex<Vec<WinMoveAsyncEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev2 = Arc::clone(&events2);
    let cb2: WinMoveEventCallback = Arc::new(move |ev: WinMoveAsyncEvent| {
        ev2.lock().unwrap().push(ev);
    });
    let retry = core
        .win_move_messages_local_first(
            ids.clone(),
            archive,
            Some("req-partial".into()),
            cb2,
        )
        .expect("失败回滚后同 requestId 可重试");
    assert_ne!(retry.batch_id, accepted.batch_id, "重试生成新批次");
    assert_eq!(retry.moved, ids);
    let core_status = Arc::clone(&core);
    let retry_batch = retry.batch_id.clone();
    wait_until(
        || {
            core_status
                .win_async_move_status(&retry_batch)
                .ok()
                .flatten()
                .map(|v| v["state"] == "succeeded")
                .unwrap_or(false)
        },
        "重试成功状态",
    )
    .await;
    assert!(events2.lock().unwrap().is_empty(), "重试成功静默");
    assert!(core.list_messages(inbox, 0, 10).await.expect("src").is_empty());
    assert_eq!(
        core.list_messages(archive, 0, 10).await.expect("dst").len(),
        2,
        "重试成功后目标夹两封（不丢不重）"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn win_async_move_validation_is_all_or_nothing_before_local_move() {
    let (core, imap, _smtp, _account_id, inbox, archive) = setup("async_validate").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let id0 = msgs[0].id;
    let before = imap.control.commands().len();

    // 含不存在 id → 整批 Err，零本地改动、零触网。
    let err = core
        .win_move_messages_local_first(
            vec![id0, 987_654],
            archive,
            Some("req-bad".into()),
            noop_cb(),
        )
        .expect_err("不存在 id 必须整批拒绝");
    assert!(matches!(err, JmailError::NotFound(_)), "err={err:?}");
    assert_eq!(
        core.list_messages(inbox, 0, 10).await.expect("src").len(),
        2,
        "整批拒绝：源夹未动"
    );
    assert!(core.list_messages(archive, 0, 10).await.expect("dst").is_empty());
    assert_eq!(imap.control.commands().len(), before, "校验失败不得触网");
}

#[tokio::test(flavor = "multi_thread")]
async fn win_cross_account_copy_appends_and_keeps_source() {
    let (core, imap_a, _smtp_a, _acc_a, inbox_a, archive_a) = setup("xcopy_ok").await;
    let (imap_b, _smtp_b, _acc_b, _inbox_b, archive_b) =
        add_account_b(&core, "other@local.test").await;

    let src_msgs = core.list_messages(inbox_a, 0, 10).await.expect("msgs A");
    let src = src_msgs[0].clone();
    let before_a = imap_a.control.commands().len();
    let before_b = imap_b.control.commands().len();

    let res = core
        .win_copy_messages_cross_account(vec![src.id], archive_b)
        .await
        .expect("cross copy");
    assert_eq!(res.target_account_id, _acc_b);
    assert_eq!(res.copied, vec![src.id], "目标新增副本");
    assert!(res.skipped.is_empty() && res.failed.is_empty());

    // 目标账号本地新增副本（同主题/正文/Message-ID）；源账号原 N 封保留。
    let dst = core.list_messages(archive_b, 0, 10).await.expect("dst B");
    assert_eq!(dst.len(), 1, "目标账号 Archive 新增 1 封");
    assert_eq!(
        dst[0].message_id_header, src.message_id_header,
        "同一封邮件（Message-ID 一致）"
    );
    assert_eq!(dst[0].subject, src.subject);
    assert_eq!(dst[0].body_text, src.body_text);
    assert_ne!(dst[0].account_id, src.account_id, "副本属于目标账号");
    assert_eq!(
        core.list_messages(inbox_a, 0, 10).await.expect("src A").len(),
        2,
        "源账号原文件夹 N 封保留"
    );
    assert!(
        core.list_messages(archive_a, 0, 10).await.expect("src archive").is_empty(),
        "源账号其它文件夹不受影响"
    );

    // 目标账号远端收到 APPEND；源账号远端零改动（无 COPY/STORE/APPEND）。
    let cmds_b = &imap_b.control.commands()[before_b..];
    assert_eq!(
        cmds_b.iter().filter(|c| c.contains("APPEND")).count(),
        1,
        "目标账号 APPEND 恰一次: {cmds_b:?}"
    );
    assert!(
        cmds_b.iter().any(|c| c.contains("APPEND \"Archive\"")),
        "APPEND 写入目标文件夹的 remote_name（Archive）: {cmds_b:?}"
    );
    let replay_a = &imap_a.control.commands()[before_a..];
    assert!(
        replay_a.is_empty(),
        "跨账号复制不得触源账号远端（源保留）: {replay_a:?}"
    );

    // 幂等：同参数再调 → skipped，不重复 APPEND，目标仍 1 封。
    let before_b2 = imap_b.control.commands().len();
    let res2 = core
        .win_copy_messages_cross_account(vec![src.id], archive_b)
        .await
        .expect("cross copy replay");
    assert!(res2.copied.is_empty(), "不重复创建副本");
    assert_eq!(res2.skipped, vec![src.id], "幂等跳过");
    assert!(res2.failed.is_empty());
    assert_eq!(
        imap_b.control.commands()[before_b2..]
            .iter()
            .filter(|c| c.contains("APPEND"))
            .count(),
        0,
        "幂等跳过不得新增 APPEND"
    );
    assert_eq!(core.list_messages(archive_b, 0, 10).await.expect("dst B2").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn win_cross_account_copy_batch_has_per_item_errors_and_retry_completes() {
    let (core, _imap_a, _smtp_a, _acc_a, inbox_a, _archive_a) = setup("xcopy_batch").await;
    let (imap_b, _smtp_b, _acc_b, _inbox_b, archive_b) =
        add_account_b(&core, "other2@local.test").await;

    let src_msgs = core.list_messages(inbox_a, 0, 10).await.expect("msgs A");
    let ids: Vec<i64> = src_msgs.iter().map(|m| m.id).collect();
    assert_eq!(ids.len(), 2);

    // 第一次 APPEND 被目标服务器拒绝（原文 OVERQUOTA），其余照常。
    imap_b.control.set_append_fail_budget(1);
    let before_b = imap_b.control.commands().len();

    let mut input = vec![ids[0], ids[1], ids[0], 777_777];
    let res = core
        .win_copy_messages_cross_account(input.clone(), archive_b)
        .await
        .expect("batch cross copy");
    assert_eq!(res.copied, vec![ids[1]], "首项失败不影响第二项");
    assert!(res.skipped.is_empty());
    let f0 = res
        .failed
        .iter()
        .find(|f| f.message_id == ids[0])
        .expect("首项失败清楚列出");
    assert!(
        f0.error.contains("[OVERQUOTA] Mailbox is full"),
        "保留服务器原文: {}",
        f0.error
    );
    assert!(
        res.failed.iter().any(|f| f.message_id == 777_777),
        "不存在 id 入 failed"
    );
    assert_eq!(core.list_messages(archive_b, 0, 10).await.expect("dst").len(), 1);
    assert_eq!(
        core.list_messages(inbox_a, 0, 10).await.expect("src A").len(),
        2,
        "源账号两封保留"
    );
    assert_eq!(
        imap_b.control.commands()[before_b..]
            .iter()
            .filter(|c| c.contains("APPEND"))
            .count(),
        2,
        "去重后 [a0,a1] → APPEND 恰好两次（重复 id 不重复上传）"
    );

    // 重试同一批：已成功的 a1 跳过，失败项 a0 补齐；源账号仍 2 封。
    let before_b2 = imap_b.control.commands().len();
    let res2 = core
        .win_copy_messages_cross_account(input.clone(), archive_b)
        .await
        .expect("retry batch cross copy");
    assert_eq!(res2.copied, vec![ids[0]], "失败项重试成功");
    assert_eq!(res2.skipped, vec![ids[1]], "已成功项幂等跳过");
    assert!(res2
        .failed
        .iter()
        .any(|f| f.message_id == 777_777));
    assert_eq!(core.list_messages(archive_b, 0, 10).await.expect("dst2").len(), 2);
    assert_eq!(
        imap_b.control.commands()[before_b2..]
            .iter()
            .filter(|c| c.contains("APPEND"))
            .count(),
        1,
        "重试只补传失败项（a1 不重复 APPEND）"
    );
    assert_eq!(
        core.list_messages(inbox_a, 0, 10).await.expect("src A2").len(),
        2,
        "源账号始终保留原 N 封"
    );
    input.clear();
}

#[tokio::test(flavor = "multi_thread")]
async fn win_cross_account_copy_rejects_pop_target_with_reason() {
    let (core, imap_a, _smtp_a, _acc_a, inbox_a, _archive_a) = setup("xcopy_pop").await;
    let src_msgs = core.list_messages(inbox_a, 0, 10).await.expect("msgs A");
    let src_id = src_msgs[0].id;

    // POP3 账户 + 同步（建 INBOX 文件夹）。
    let pop = spawn_mini_pop3(MiniPop3Config::new("pop@local.test", "pw123", vec![])).await;
    let pop_cfg = AccountConfig {
        provider: Provider::Pop3,
        auth_type: AuthType::AppPassword,
        email: "pop@local.test".into(),
        display_name: Some("POP 账户".into()),
        color: None,
        imap_host: None,
        imap_port: None,
        imap_security: None,
        smtp_host: None,
        smtp_port: None,
        smtp_security: None,
        pop3_host: Some("127.0.0.1".into()),
        pop3_port: Some(pop.addr.port() as i64),
        pop3_security: Some(Security::None),
        sync_window_days: 90,
    };
    let pop_account = core
        .add_account(pop_cfg, "pw123".into())
        .await
        .expect("add POP account");
    sync_now(&core, pop_account).await;
    let pop_inbox = core
        .list_folders(pop_account)
        .await
        .expect("folders POP")
        .into_iter()
        .find(|f| f.remote_name == "INBOX")
        .expect("POP INBOX")
        .id;

    let before_a = imap_a.control.commands().len();
    let before_pop = pop.commands().len();
    let err = core
        .win_copy_messages_cross_account(vec![src_id], pop_inbox)
        .await
        .expect_err("POP 目标必须拒绝");
    let msg = err.to_string();
    assert!(
        msg.contains("POP3") && msg.contains("IMAP"),
        "拒绝原因须点明 POP3 非 IMAP: {msg}"
    );
    assert_eq!(
        imap_a.control.commands().len(),
        before_a,
        "POP 目标拒绝时不触源账号"
    );
    assert_eq!(
        pop.commands().len(),
        before_pop,
        "POP 目标拒绝时不触目标账号"
    );
    assert_eq!(
        core.list_messages(inbox_a, 0, 10).await.expect("src A").len(),
        2,
        "源账号原邮件保留"
    );
    assert!(
        core.list_messages(pop_inbox, 0, 10).await.expect("pop inbox").is_empty(),
        "POP 目标不产生副本"
    );
}

/// 相关改进 徽章清零回归（2026-12-27）：folder_unread_counts_json 必须返回该账号全部文件夹
/// （未读 0 也出行，JSON 形状不变）。解析成 folderId → unread 便于断言。
async fn unread_counts(core: &JmailCore, account_id: i64) -> std::collections::BTreeMap<i64, i64> {
    let json = core
        .folder_unread_counts_json(account_id)
        .await
        .expect("folder_unread_counts_json");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&json).expect("counts json rows");
    rows.into_iter()
        .map(|r| {
            (
                r["folderId"].as_i64().expect("folderId"),
                r["unread"].as_i64().expect("unread"),
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn folder_unread_counts_emits_zero_rows_for_empty_and_cleared_folders() {
    let (core, _imap, _smtp, account_id, inbox, archive) = setup("unread_zero_rows").await;

    // 初始：Archive 是已同步空夹（0 未读）——修复前 SQL 只从 message 分组，Archive 无行。
    let counts = unread_counts(&core, account_id).await;
    assert_eq!(counts.get(&inbox), Some(&2), "INBOX 2 封未读: {counts:?}");
    assert_eq!(
        counts.get(&archive),
        Some(&0),
        "0 未读的空文件夹也必须出行（前端 merge 才能把旧徽章清零）: {counts:?}"
    );

    // 本地先行把 INBOX 两封移入 Archive：INBOX 变 0 后不得从 rows 消失，Archive 变 2。
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();
    let accepted = core
        .win_move_messages_local_first(ids, archive, Some("req-unread-zero".into()), noop_cb())
        .expect("accepted");
    let core_status = Arc::clone(&core);
    let batch_id = accepted.batch_id.clone();
    wait_until(
        || {
            core_status
                .win_async_move_status(&batch_id)
                .ok()
                .flatten()
                .map(|v| v["state"] == "succeeded")
                .unwrap_or(false)
        },
        "后台移动成功状态",
    )
    .await;

    let counts = unread_counts(&core, account_id).await;
    assert_eq!(
        counts.get(&inbox),
        Some(&0),
        "INBOX 未读清零后必须仍出行且 unread=0（不得从 rows 消失）: {counts:?}"
    );
    assert_eq!(counts.get(&archive), Some(&2), "Archive 移入 2 封未读: {counts:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn folder_unread_counts_after_failed_move_rollback_emits_zero_row_for_target() {
    let (core, imap, _smtp, account_id, inbox, archive) = setup("unread_zero_rollback").await;
    let msgs = core.list_messages(inbox, 0, 10).await.expect("msgs");
    let ids: Vec<i64> = msgs.iter().map(|m| m.id).collect();

    // 服务器不可达 → 后台失败 → 本地事务回滚（与 相关改进 残项窗同构）。
    imap.control.shutdown();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let events: Arc<Mutex<Vec<WinMoveAsyncEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = Arc::clone(&events);
    let cb: WinMoveEventCallback = Arc::new(move |ev: WinMoveAsyncEvent| {
        ev_clone.lock().unwrap().push(ev);
    });
    let _accepted = core
        .win_move_messages_local_first(ids.clone(), archive, Some("req-unread-rb".into()), cb)
        .expect("本地先行受理成功");
    let events_check = Arc::clone(&events);
    wait_until(|| !events_check.lock().unwrap().is_empty(), "失败事件").await;
    assert_eq!(
        events.lock().unwrap()[0].state, "failed_rolled_back",
        "整批回滚完成（事件在回滚提交后发出）"
    );

    // 相关改进 徽章清零的数据库前提：回滚后目标夹未读 0 仍必须有行；源夹恢复 2 封未读。
    let counts = unread_counts(&core, account_id).await;
    assert_eq!(
        counts.get(&archive),
        Some(&0),
        "回滚后 Notes/目标夹 0 未读必须出行（前端 merge 才能归零）: {counts:?}"
    );
    assert_eq!(
        counts.get(&inbox),
        Some(&2),
        "回滚后源夹 2 封未读恢复: {counts:?}"
    );
}
