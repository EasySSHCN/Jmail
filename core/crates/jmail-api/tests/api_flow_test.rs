//! jmail-api 门面端到端集成测试（迷你 IMAP/SMTP fixture，master-password 凭据库，真实 DB/迁移/FTS）。
//! 流：建核心 → add_account → sync_account（回调收事件）→ list_threads/search →
//! send_mail（outbox 状态机 sent + 本地 Sent 副本）→ 失败路径 retrying → append_sent_copy。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, spawn_mini_smtp, MiniImapConfig};
use std::time::Duration;

struct CollectingCb(std::sync::Mutex<Vec<String>>);
impl SyncProgressCallback for CollectingCb {
    fn on_event(&self, ev: SyncEventRecord) {
        self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_api_flow_{}_{}", tag, std::process::id()));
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

#[tokio::test(flavor = "multi_thread")]
async fn full_facade_flow() {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("main");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();

    // 主密码模式（Argon2id standard 64MB/3）
    let core = JmailCore::new(db_path.clone(), dir.clone(), Some("主密码".into())).expect("new core");
    assert_eq!(core.keystore_kind().await, "portable-master-password");

    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add_account");

    // 全量首同步（回调收事件）
    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    let report = core.sync_account(account_id, cb).await.expect("sync_account");
    assert_eq!(report.pulled_new, 2, "拉新两封");

    // 会话/邮件/搜索
    let threads = core.list_threads(account_id, None, 0, 10).await.expect("list_threads");
    assert_eq!(threads.len(), 2);
    assert!(threads.iter().all(|t| t.unread_count >= 1));
    let folders = core.list_folders(account_id).await.expect("list_folders");
    assert!(folders.iter().any(|f| f.remote_name == "INBOX" && f.is_synced));
    assert!(folders.iter().any(|f| f.special_use == Some(jmail_model::SpecialUse::Sent)), "Sent Items 已同步");

    let hits = core.search_threads("验证码".into(), Some(account_id), 0, 10).await.expect("search");
    assert_eq!(hits.len(), 1, "CJK 搜索命中");
    assert!(!hits[0].snippet.is_empty(), "snippet 非空");

    let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
    let msgs = core.list_messages(inbox.id, 0, 10).await.expect("list_messages");
    assert_eq!(msgs.len(), 2);
    let detail = core.get_message(msgs[0].id).await.expect("get_message");
    assert!(!detail.body_text.is_empty());
    assert_eq!(detail.fetch_state, jmail_model::FetchState::Full);

    // 草稿
    let draft_id = core
        .save_draft(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["x@y.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("草稿主题".into()),
            body_text: "草稿正文".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("save_draft");
    assert!(draft_id > 0);

    // 发送（成功路径：queued → sending → sent + 本地 Sent 副本）
    let receipt = core
        .send_mail(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["to@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("发送测试 主题".into()),
            body_text: "正文内容，含中文。".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("send_mail");
    assert_eq!(receipt.state, "sent", "detail: {}", receipt.detail);
    assert!(receipt.message_row_id > 0, "本地 Sent 副本已入库");

    // Sent 副本出现在 Sent 文件夹
    let sent_folder = folders.iter().find(|f| f.special_use == Some(jmail_model::SpecialUse::Sent)).unwrap();
    let sent_msgs = core.list_messages(sent_folder.id, 0, 10).await.expect("sent msgs");
    assert_eq!(sent_msgs.len(), 1, "Sent 副本一封");
    assert_eq!(sent_msgs[0].subject.as_deref(), Some("发送测试 主题"));

    // IMAP APPEND 副本通道（mock 回填 APPENDUID）
    let uid = core.append_sent_copy(account_id, receipt.outbox_id).await.expect("append_sent_copy");
    assert!(uid > 0);

    // 第二封发送（同账户 SMTP 可用 → 同样 sent；重试路径由 store 层 outbox 测试覆盖）
    let receipt_bad = core
        .send_mail(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["to2@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("第二封".into()),
            body_text: "x".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("send_mail 二连发");
    assert_eq!(receipt_bad.state, "sent", "detail: {}", receipt_bad.detail);
    // 队列已清空：无到期项
    let processed = core.process_outbox(account_id, 10).await.expect("process_outbox");
    assert_eq!(processed, 0, "无 queued/retrying 到期项");

    // 重开核心（master password 解锁 + 库重开 + 数据仍在）
    drop(core);
    let core2 = JmailCore::new(db_path.clone(), dir, Some("主密码".into())).expect("reopen");
    let threads2 = core2.list_threads(account_id, None, 0, 10).await.expect("threads after reopen");
    assert_eq!(threads2.len(), 4, "两个收件会话 + 两个发送会话");
    let hits2 = core2.search_threads("发送测试".into(), Some(account_id), 0, 10).await.expect("search after reopen");
    assert!(hits2.len() >= 1, "重开后 FTS 仍可搜");

    let _ = Duration::from_secs(0);
}

// ── 开发阶段：接口缺口十项门面用例（开发阶段 报告 §7）─────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn w3_list_accounts_test_connection_thread_messages_flags() {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w3a");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");

    // 缺口 #2：test_connection（IMAP/SMTP 分探 + 20s 超时；错误口令单边失败）
    let good = core
        .test_connection(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("test_connection");
    assert!(good.imap_ok, "imap: {}", good.imap_detail);
    assert!(good.smtp_ok, "smtp: {}", good.smtp_detail);
    let bad = core
        .test_connection(account_cfg(imap.addr.port(), smtp.addr.port()), "wrong".into())
        .await
        .expect("test_connection bad");
    assert!(!bad.imap_ok, "错误口令 IMAP 必须失败");
    assert!(!bad.smtp_ok, "错误口令 SMTP 必须失败");
    // 配置缺失 → 单边失败不掩盖另一边
    let mut half = account_cfg(imap.addr.port(), smtp.addr.port());
    half.imap_host = None;
    let half_res = core.test_connection(half, "pw123".into()).await.expect("half");
    assert!(!half_res.imap_ok);
    assert!(half_res.smtp_ok, "SMTP 不受 IMAP 缺配置影响: {}", half_res.smtp_detail);

    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add_account");

    // 缺口 #1：list_accounts
    let accs = core.list_accounts().await.expect("list_accounts");
    assert_eq!(accs.len(), 1);
    assert_eq!(accs[0].id, account_id);
    assert_eq!(accs[0].email, "me@local.test");
    assert!(accs[0].is_enabled);

    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    let report = core.sync_account(account_id, cb).await.expect("sync");
    assert_eq!(report.pulled_new, 2);

    // 缺口 #3：list_thread_messages（会话邮件卡堆叠）
    let threads = core.list_threads(account_id, None, 0, 10).await.expect("threads");
    assert_eq!(threads.len(), 2);
    let t0 = &threads[0];
    let in_thread = core
        .list_thread_messages(t0.thread_id, 0, 10)
        .await
        .expect("list_thread_messages");
    assert_eq!(in_thread.len(), 1, "单封会话");

    // 缺口 #4：set_message_flags（已读 → unread_count 归零 + sync_op 记录）
    let mid = in_thread[0].id;
    core.set_message_flags(mid, jmail_model::msg_flags::SEEN | jmail_model::msg_flags::FLAGGED)
        .await
        .expect("set_message_flags");
    let threads2 = core.list_threads(account_id, None, 0, 10).await.expect("threads2");
    let t0b = threads2.iter().find(|t| t.thread_id == t0.thread_id).unwrap();
    assert_eq!(t0b.unread_count, 0, "已读后未读计数归零");
    assert_ne!(t0b.flags & jmail_model::msg_flags::FLAGGED, 0, "星标位生效");

    let _ = core.free_account_limit().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn w3_delete_account_soft_and_purge() {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w3b");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add");
    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("sync");

    // 缺口 #5 默认软删：数据保留、列表消失、免费配额释放
    let rep = core.delete_account(account_id, false).await.expect("soft delete");
    assert_eq!(rep.mode, "soft_deleted");
    assert!(core.list_accounts().await.unwrap().is_empty());
    assert!(core.list_threads(account_id, None, 0, 10).await.unwrap().len() >= 1, "软删数据保留");

    // 重新激活同账户再硬删（purge）：行级联 + blob 清理 + 凭据清理
    // （软删账户不再出现在 list_accounts，这里用同 core 直接 purge 原 id）
    let rep2 = core.delete_account(account_id, true).await.expect("purge");
    assert_eq!(rep2.mode, "purged");
    assert!(core.list_threads(account_id, None, 0, 10).await.unwrap().is_empty(), "purge 后邮件清空");
    assert!(core.list_folders(account_id).await.unwrap().is_empty(), "文件夹清空");
    // 不存在账户（开发阶段 口径：StoreError 统一映射为 JmailError::Store 文本）
    let rep3 = core.delete_account(999_999, false).await.expect_err("软删不存在 → 错误");
    assert!(rep3.to_string().contains("not found"), "实际: {rep3}");
}

#[tokio::test(flavor = "multi_thread")]
async fn w3_outbox_listing_and_free_limit() {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w3c");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");

    // 缺口 #6：list_outbox / get_outbox_item（发送成功后队列可见）
    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add");
    let receipt = core
        .send_mail(ComposeInput {
            account_id,
            identity_id: None,
            to: vec!["to@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("队列可见性".into()),
            body_text: "x".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("send_mail");
    assert_eq!(receipt.state, "sent");
    let outbox = core.list_outbox(account_id, 0, 10).await.expect("list_outbox");
    assert_eq!(outbox.len(), 1, "跨重启队列可见");
    assert_eq!(outbox[0].id, receipt.outbox_id);
    assert_eq!(outbox[0].state, "sent");
    assert_eq!(outbox[0].recipients, vec!["to@x.test".to_string()]);
    let item = core.get_outbox_item(receipt.outbox_id).await.expect("get_outbox_item");
    assert_eq!(item.state, "sent");
    assert_eq!(item.recipients, vec!["to@x.test".to_string()]);
    // 注：本测试未做同步（无 Sent 文件夹）→ sent_message_id 为 None 属预期；
    // 含 Sent 副本关联的断言在 full_facade_flow（先同步后发送）覆盖。

    // 缺口 #10：免费 5 账户上限（add_account 不联网，直接连加 6 个）
    for i in 0..4 {
        core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
            .await
            .unwrap_or_else(|e| panic!("第{}个账户添加失败: {e}", i + 2));
    }
    let err = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect_err("第 6 个账户必须被 core 拒绝");
    assert!(matches!(err, JmailError::Config(ref m) if m.contains("5")), "实际: {err:?}");
    assert_eq!(core.free_account_limit().await, 5);
    let _ = dir;
}

#[tokio::test(flavor = "multi_thread")]
async fn w3_safe_html_and_event_stream_shape() {
    let html_mail = jmail_protocol::testmock::MockMessage::new(
        1, "HTML 通知", "no-reply@example.test", "me@local.test",
        "<p>点 <b>这里</b></p><script>alert(1)</script><img src=https://track.test/x onerror=y()>",
    );
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test", "pw123",
        vec![html_mail, jmail_protocol::testmock::MockMessage::new(2, "纯文本", "a@b.test", "me@local.test", "plain")],
    )).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w3d");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add");

    // 缺口 #7：事件流经实时转发任务（同步期事件实时回调；完成后 CollectingCb 内有序留痕）
    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    let report = core.sync_account(account_id, cb).await.expect("sync");
    assert_eq!(report.pulled_new, 2);

    // 缺口 #8：safe_html（ammonia 净化；脚本/事件属性剥离；开发阶段 起远程 img
    // src 提升 data-jurl——默认不加载，任何形态存活 src 不得出现）
    let inbox = core.list_folders(account_id).await.expect("folders").into_iter()
        .find(|f| f.remote_name == "INBOX").unwrap();
    let msgs = core.list_messages(inbox.id, 0, 10).await.expect("msgs");
    let html_msg = msgs.iter().find(|m| m.subject.as_deref() == Some("HTML 通知")).unwrap();
    let detail = core.get_message(html_msg.id).await.expect("get_message");
    let sh = detail.safe_html.as_deref().expect("HTML part 已净化出 FFI");
    assert!(!sh.contains("<script"), "脚本剥离: {sh}");
    assert!(!sh.contains("onerror"), "事件属性剥离: {sh}");
    assert!(!sh.contains(" src="), "img src 一律剥除: {sh}");
    assert!(sh.contains("data-jurl=\"https://track.test/x\""), "远程图提升 data-jurl: {sh}");
    assert!(sh.contains("<b>") || sh.contains("这里"), "安全标签保留: {sh}");
    let plain_detail = core.get_message(msgs.iter().find(|m| m.subject.as_deref() == Some("纯文本")).unwrap().id)
        .await.expect("plain detail");
    assert!(plain_detail.safe_html.is_none(), "纯文本邮件无 safe_html");
}

/// 会话聚合阅读（`list_thread_messages`）的 `safe_html` 投影必须与
/// `get_message` 同源：HTML-only 消息两条路径均非空且逐字节一致，
/// 纯文本消息两条路径均保持 `safe_html = None`（本地 mock IMAP fixture）。
#[tokio::test(flavor = "multi_thread")]
async fn w3_thread_messages_safe_html_matches_get_message() {
    let html_mail = jmail_protocol::testmock::MockMessage::new(
        1, "HTML 通知", "no-reply@example.test", "me@local.test",
        "<p>点 <b>这里</b></p><script>alert(1)</script><img src=https://track.test/x onerror=y()>",
    );
    let plain_mail = jmail_protocol::testmock::MockMessage::new(
        2, "纯文本", "a@b.test", "me@local.test", "plain body",
    );
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test", "pw123", vec![html_mail, plain_mail],
    )).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w3htmlagg");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core.add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into()).await.expect("add");
    let cb = Box::new(CollectingCb(std::sync::Mutex::new(Vec::new())));
    let report = core.sync_account(account_id, cb).await.expect("sync");
    assert_eq!(report.pulled_new, 2);

    let threads = core.list_threads(account_id, None, 0, 10).await.expect("threads");
    let t_html = threads.iter().find(|t| t.subject.as_deref() == Some("HTML 通知")).expect("HTML 会话");
    let t_plain = threads.iter().find(|t| t.subject.as_deref() == Some("纯文本")).expect("纯文本会话");

    let in_html = core.list_thread_messages(t_html.thread_id, 0, 10).await.expect("list_thread_messages html");
    assert_eq!(in_html.len(), 1, "单封 HTML 会话");
    let detail = core.get_message(in_html[0].id).await.expect("get_message html");
    let agg = in_html[0].safe_html.as_deref().expect("会话聚合投影应补填 safe_html");
    let det = detail.safe_html.as_deref().expect("get_message 应给 safe_html");
    assert!(!agg.is_empty(), "聚合投影 safe_html 非空");
    assert_eq!(agg, det, "get_message 与 list_thread_messages 的 safe_html 必须一致");
    assert!(!agg.contains("<script"), "脚本剥离: {agg}");
    assert!(!agg.contains("onerror"), "事件属性剥离: {agg}");

    let in_plain = core.list_thread_messages(t_plain.thread_id, 0, 10).await.expect("list_thread_messages plain");
    assert_eq!(in_plain.len(), 1, "单封纯文本会话");
    assert!(in_plain[0].safe_html.is_none(), "纯文本消息聚合投影 safe_html=None");
    let plain_detail = core.get_message(in_plain[0].id).await.expect("get_message plain");
    assert!(plain_detail.safe_html.is_none(), "纯文本消息 get_message safe_html=None");
}

/// 开发阶段 开发阶段#3：发件队列独立页后端——count/单条重试（失败→重试成功）/
/// 单条取消（retrying → failed 用户取消）/终态护栏。
#[tokio::test(flavor = "multi_thread")]
async fn w15_outbox_page_retry_and_cancel() {
    let mut smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("w15ob");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    // IMAP 端口给不可达占位（发送链不碰 IMAP；无 Sent 文件夹 → 本地副本跳过）
    let account_id = core
        .add_account(account_cfg(1, smtp.addr.port()), "pw123".into())
        .await
        .expect("add");
    let compose = |to: &str, subject: &str| ComposeInput {
        account_id,
        identity_id: None,
        to: vec![to.into()],
        cc: vec![],
        bcc: vec![],
        subject: Some(subject.into()),
        body_text: "正文".into(),
        body_html: None,
        scheduled_at: None,
        encrypt: false,
    };
    // RCPT 全拒 → 两封均入 retrying（退避记账）
    *smtp.reject_rcpt_index.lock().unwrap() = Some(0);
    let r1 = core.send_mail(compose("to1@x.test", "取消样例")).await.expect("send 1");
    assert_eq!(r1.state, "retrying", "detail: {}", r1.detail);
    let r2 = core.send_mail(compose("to2@x.test", "重试样例")).await.expect("send 2");
    assert_eq!(r2.state, "retrying", "detail: {}", r2.detail);
    // 总数（分页条数据面）
    assert_eq!(core.list_outbox_count(account_id).await.expect("count"), 2);
    // 取消第 1 封（retrying → failed 用户取消）
    core.cancel_outbox_item(r1.outbox_id).await.expect("取消");
    let item = core.get_outbox_item(r1.outbox_id).await.expect("详情");
    assert_eq!(item.state, "failed");
    assert!(
        item.last_error.as_deref().unwrap_or_default().contains("用户取消"),
        "取消文案: {:?}",
        item.last_error
    );
    // 终态再取消/重试 → 拒绝（口径护栏）
    assert!(core.cancel_outbox_item(r1.outbox_id).await.is_err(), "终态不可取消");
    assert!(core.retry_outbox_item(r1.outbox_id).await.is_err(), "终态不可重试");
    // 放开拒绝 → 单条重试第 2 封 → sent
    *smtp.reject_rcpt_index.lock().unwrap() = None;
    let r = core.retry_outbox_item(r2.outbox_id).await.expect("单条重试");
    assert_eq!(r.state, "sent", "detail: {}", r.detail);
    let item2 = core.get_outbox_item(r2.outbox_id).await.expect("详情 2");
    assert_eq!(item2.state, "sent");
}
