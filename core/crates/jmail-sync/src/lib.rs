//! # jmail-sync
//!
//! 同步引擎（D-13/D-14）：增量同步主循环、`sync_op` 队列回放、IDLE 实时通道、
//! UIDVALIDITY 变更 → 新 generation（旧代只读保留 30 天）、冲突策略
//! （client intent wins → server 响应为准 → failed 队列）。
//! 每账户单飞行互斥、批次 500、指数退避（≤5 次）（02 §5.2）。
//! M0 骨架：固化状态机与回放决策函数；tokio 运行时与真实 IDLE 于 M1 接入。

use jmail_model::{OpState, SyncOp};

pub mod engine;
pub use engine::{Db, LoginCreds, SyncEngine, SyncError, SyncEvent, SyncEventKind};
// R-20261211-026：POP3 分支与分流表由门面使用（方案 §2.1 账户/同步两行）。
pub use engine::{sync_plan, Pop3SyncEngine, Pop3SyncStats, SyncBranch};

/// 一批回放的上限（02 §5.2 批次 500）。
pub const BATCH_SIZE: usize = 500;

/// 上推重试上限（超过 → failed + 通知，02 §5.2 指数退避）。
pub const MAX_ATTEMPTS: i64 = 5;

/// generation 过渡期：UIDVALIDITY 变更后旧代邮件只读保留天数（D-13）。
pub const ORPHAN_RETENTION_DAYS: i64 = 30;

/// 同步回合结果（骨架）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncOutcome {
    pub pulled_new: u64,
    pub flags_updated: u64,
    pub expunged: u64,
    pub ops_done: u64,
    pub ops_failed: u64,
}

/// 单条 `sync_op` 回放决策（D-14 冲突表的代码化；真实上推由 M1 provider 接入）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayDecision {
    /// 正常执行。
    Execute,
    /// op 不可应用（服务器已删除/移走）→ failed + 通知，不重试。
    MarkFailed,
    /// 退避重试（次数未达上限）。
    Retry,
}

/// 决策一条 sync_op 是否还可执行（先校验 (folder, uidvalidity, uid) 仍存在——D-14）。
pub fn decide_replay(op: &SyncOp, target_exists: bool, transport_ok: bool) -> ReplayDecision {
    if !transport_ok {
        return if op.attempts < MAX_ATTEMPTS {
            ReplayDecision::Retry
        } else {
            ReplayDecision::MarkFailed
        };
    }
    if !target_exists {
        return ReplayDecision::MarkFailed;
    }
    match op.state {
        OpState::Pending => ReplayDecision::Execute,
        OpState::InFlight => ReplayDecision::Retry,
        OpState::Done => ReplayDecision::Execute, // 幂等重放由执行层保证
        OpState::Failed | OpState::Conflict => ReplayDecision::MarkFailed,
    }
}

/// UIDVALIDITY 变更判定：不等 → 新 generation（D-13）。
pub fn is_generation_change(local_uidvalidity: i64, remote_uidvalidity: i64) -> bool {
    local_uidvalidity != remote_uidvalidity
}

/// 下一步退避等待（毫秒）：指数退避，封顶 15 分钟。
pub fn backoff_ms(attempts: i64) -> i64 {
    let base: i64 = 30_000; // 30s
    let factor = 1i64.checked_shl(attempts.clamp(0, 5) as u32).unwrap_or(32);
    (base * factor).min(15 * 60 * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jmail_model::now_epoch_ms;
    use jmail_model::SyncOpType;

    fn op(state: OpState, attempts: i64) -> SyncOp {
        SyncOp {
            id: 1,
            account_id: 1,
            folder_id: Some(1),
            message_id: Some(1),
            op_type: SyncOpType::Flags,
            payload_json: "{}".into(),
            state,
            attempts,
            created_at: now_epoch_ms(),
            applied_at: None,
        }
    }

    #[test]
    fn pending_executes_when_target_alive() {
        assert_eq!(decide_replay(&op(OpState::Pending, 0), true, true), ReplayDecision::Execute);
    }

    #[test]
    fn vanished_target_fails_without_retry() {
        assert_eq!(decide_replay(&op(OpState::Pending, 0), false, true), ReplayDecision::MarkFailed);
    }

    #[test]
    fn transport_down_backs_off_then_fails() {
        assert_eq!(decide_replay(&op(OpState::Pending, 0), true, false), ReplayDecision::Retry);
        assert_eq!(decide_replay(&op(OpState::Pending, 5), true, false), ReplayDecision::MarkFailed);
    }

    #[test]
    fn generation_change_detected() {
        assert!(is_generation_change(111, 222));
        assert!(!is_generation_change(111, 111));
    }

    #[test]
    fn backoff_is_exponential_and_capped() {
        assert_eq!(backoff_ms(0), 30_000);
        assert_eq!(backoff_ms(4), 30_000 * 16);
        // 第 5 次起触顶 15 分钟封顶
        assert_eq!(backoff_ms(5), 15 * 60 * 1000);
        assert_eq!(backoff_ms(9), 15 * 60 * 1000);
    }
}

// ── M1-W1 引擎集成测试（迷你 IMAP fixture，全链路）─────────────────────────

#[cfg(test)]
mod engine_tests {
    use crate::engine::{outcome::Outcome, LoginCreds, SyncEngine, SyncEvent};
    use jmail_model::{new_ulid, AuthType, Provider, Security};
    use jmail_store::NewAccountInput; use jmail_protocol::imap::{ImapClient, ImapConfig}; use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, MiniImapConfig, MockMessage};
    use jmail_protocol::{IdleEvent, MailProvider};
    use jmail_store::{compile_match_query, Store};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::mpsc;

    fn account_in(store: &Store) -> i64 {
        store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("insert account")
    }

    #[tokio::test]
    async fn full_sync_pulls_folders_messages_and_fts() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());

        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();

        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });

        let outcome: Outcome = engine.full_sync().await.expect("full_sync");
        assert_eq!(outcome.pulled_new, 2, "两封 mock 邮件全拉");
        assert_eq!(outcome.orphaned, 0);

        // 事件流
        let mut got_started = false;
        let mut got_completed = false;
        while let Ok(ev) = rx.try_recv() {
            match ev.kind {
                crate::engine::SyncEventKind::Started => got_started = true,
                crate::engine::SyncEventKind::Completed => got_completed = true,
                _ => {}
            }
        }
        assert!(got_started && got_completed);

        // 库内状态：文件夹/邮件/正文/FTS
        let store = db.lock().unwrap();
        let accounts = store.list_accounts().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        assert!(folders.iter().any(|f| f.remote_name == "INBOX" && f.is_synced && f.last_uid == 2));
        let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().all(|m| m.fetch_state == jmail_model::FetchState::Full));
        let cjk = msgs.iter().find(|m| m.subject.as_deref() == Some("登录确认")).unwrap();
        assert!(cjk.body_text.contains("482913"), "body: {}", cjk.body_text);
        assert_eq!(cjk.from_text, "no-reply@example.test");
        // FTS 命中
        let hits = store.search_threads(&compile_match_query("验证码").unwrap(), None, 0, 10).unwrap();
        assert_eq!(hits.len(), 1, "中文全文搜索命中");
        assert_eq!(accounts.len(), 1);
        let acc = store.get_account(account_id).unwrap().unwrap();
        assert!(acc.last_sync_at.is_some(), "同步时间回写");
    }

    #[test]
    fn r006_to_new_message_decodes_encoded_words_and_gb18030_multipart() {
        use base64::Engine as _;
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        // 实测截图结构：多段 encoded-word subject + =?utf-8?B?…?= <info8@qq.com> 发件人
        let subject_raw = format!(
            "=?utf-8?B?{0}?= =?utf-8?B?{1}?=",
            b64("腾讯成".as_bytes()),
            b64("功助手".as_bytes())
        );
        let mut fm = jmail_protocol::FetchedMessage { uid: 7, seq: 1, ..Default::default() };
        fm.envelope = Some(jmail_protocol::Envelope {
            subject: Some(subject_raw),
            from: vec![jmail_model::Address {
                name: Some(format!("=?utf-8?B?{0}?=", b64("腾讯团队".as_bytes()))),
                email: "info8@qq.com".into(),
            }],
            to: vec![jmail_model::Address { name: None, email: "me@qq.test".into() }],
            ..Default::default()
        });
        // gb18030 multipart base64 BODY[TEXT] 段
        let (cow, _, _) = encoding_rs::GB18030.encode("尊敬的客户：您的验证码是482913");
        let section = format!(
            "--NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/plain; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {0}\r\n\
             --NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/html; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {1}\r\n\
             --NextPart_62ED1830_124192C8_3B325958--\r\n",
            b64(cow.as_ref()),
            b64("<p>验证码 482913</p>".as_bytes())
        );
        let new = crate::engine::to_new_message(1, 2, 4242, &fm, Some(section.as_bytes()), &[]);
        assert_eq!(new.subject, Some("腾讯成功助手".to_string()), "多段 encoded-word 解码+折叠");
        assert_eq!(new.from_text, "腾讯团队 <info8@qq.com>", "发件人显示名解码");
        assert!(new.body_text.contains("验证码是482913"), "multipart 展平入库: {:?}", new.body_text);
        assert!(!new.body_text.contains("NextPart"), "MIME 源文不得入库");
        assert!(!new.body_text.contains("Content-Transfer-Encoding"), "CTE 头不得入库");
    }

    // ── base64-body-rc：单部件裸 base64 正文 + 外层头解码（IMAP/POP3 同源）────

    #[test]
    fn base64_body_rc_to_new_message_decodes_single_part_with_header() {
        let body = jmail_mail::b64_76("Demo-Home 每日简报 2026-12-16（周三）\r\n第二行".as_bytes());
        let mut fm = jmail_protocol::FetchedMessage { uid: 626, seq: 1, ..Default::default() };
        fm.header = Some(
            b"From: GZ Mail API <sender@example.test>\r\n\
Subject: report\r\n\
MIME-Version: 1.0\r\n\
Content-Type: text/plain; charset=\"utf-8\"\r\n\
Content-Transfer-Encoding: base64\r\n\r\n"
                .to_vec(),
        );
        let new = crate::engine::to_new_message(1, 2, 4242, &fm, Some(body.as_bytes()), &[]);
        assert!(new.body_text.starts_with("Demo-Home 每日简报 2026-12-16（周三）"), "{:?}", new.body_text);
        assert!(new.body_text.contains("第二行"));
        assert!(!new.body_text.contains("5pel"), "不得残留 base64 源文");
    }

    #[test]
    fn base64_body_rc_to_new_message_without_header_keeps_legacy_behavior() {
        let raw = "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=";
        let mut fm = jmail_protocol::FetchedMessage { uid: 627, seq: 1, ..Default::default() };
        fm.header = None;
        let new = crate::engine::to_new_message(1, 2, 4242, &fm, Some(raw.as_bytes()), &[]);
        assert_eq!(new.body_text, raw, "外层头缺失 → 同现状原样");
    }

    #[test]
    fn base64_body_rc_pop3_message_from_raw_decodes() {
        let raw = b"From: <sender@example.test>\r\n\
To: sender@example.test\r\n\
Subject: self-send\r\n\
MIME-Version: 1.0\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=\r\n";
        let new = crate::engine::pop3_to_new_message(1, 2, 99, raw, &[]);
        assert_eq!(new.body_text, "worker6 self-send verification body");
    }

    #[tokio::test]
    async fn base64_body_rc_full_sync_fetches_header_and_decodes() {
        use base64::Engine as _;
        let encoded =
            base64::engine::general_purpose::STANDARD.encode("worker6 self-send verification body".as_bytes());
        let msg = MockMessage::new(1, "self-send", "sender@example.test", "me@local.test", &encoded)
            .with_header("MIME-Version: 1.0")
            .with_header("Content-Type: text/plain; charset=utf-8")
            .with_header("Content-Transfer-Encoding: base64");
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![msg])).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].body_text, "worker6 self-send verification body");
        assert_ne!(msgs[0].body_text, encoded, "body_text 不得是 base64 源文");
    }

    #[tokio::test]
    async fn base64_body_rc_legacy_repair_requires_outer_header_cte() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let encoded = b64("worker6 self-send verification body");
        let ambiguous = b64("plain base64-looking text that must stay untouched");
        let msg1 = MockMessage::new(1, "self-send", "sender@example.test", "me@local.test", &encoded)
            .with_header("MIME-Version: 1.0")
            .with_header("Content-Type: text/plain; charset=utf-8")
            .with_header("Content-Transfer-Encoding: base64");
        let msg2 = MockMessage::new(2, "ambiguous", "sender@example.test", "me@local.test", &ambiguous);
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![msg1, msg2])).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let inbox_id;
        let uid1_id;
        {
            let store = db.lock().unwrap();
            let folders = store.list_folders(account_id).unwrap();
            inbox_id = folders.iter().find(|f| f.remote_name == "INBOX").unwrap().id;
            let msgs = store.list_messages(inbox_id, 0, 10).unwrap();
            let m1 = msgs.iter().find(|m| m.uid == 1).unwrap();
            let m2 = msgs.iter().find(|m| m.uid == 2).unwrap();
            assert_eq!(m1.body_text, "worker6 self-send verification body");
            assert_eq!(m2.body_text, ambiguous, "无 MIME 外层头 → 原样");
            uid1_id = m1.id;
            // 模拟存量脏行：uid1 的 body_text 被旧版本写成 base64 源文
            store.update_message_body(uid1_id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
        }
        let fixed = engine.repair_legacy_base64_bodies().await.unwrap();
        assert_eq!(fixed, 1, "只有外层头 CTE=base64 的 uid1 被修复；无头 uid2 不动");
        {
            let store = db.lock().unwrap();
            let msgs = store.list_messages(inbox_id, 0, 10).unwrap();
            let m1 = msgs.iter().find(|m| m.uid == 1).unwrap();
            let m2 = msgs.iter().find(|m| m.uid == 2).unwrap();
            assert_eq!(m1.body_text, "worker6 self-send verification body");
            assert_eq!(m2.body_text, ambiguous, "外层头缺失的行不得猜 base64");
            assert_eq!(
                store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
                Some("v2"),
                "修复完成置幂等锁"
            );
        }
        assert_eq!(engine.repair_legacy_base64_bodies().await.unwrap(), 0, "幂等：二次 0 行");
    }

    /// R-20261217-001：full_sync 必须在抓取前 emit FolderStarted（夹名真实），
    /// 状态栏/进度子窗「正在收取 X」的事件源覆盖。
    #[tokio::test]
    async fn r001_full_sync_emits_folder_started_before_fetch() {
        let server =
            spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let mut events: Vec<(crate::engine::SyncEventKind, Option<String>, String)> = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push((ev.kind, ev.folder, ev.detail));
        }
        let started_idx = events
            .iter()
            .position(|(k, f, _)| {
                *k == crate::engine::SyncEventKind::FolderStarted
                    && f.as_deref() == Some("INBOX")
            })
            .expect("必须有 INBOX 的 FolderStarted 事件");
        let first_fetch_idx = events
            .iter()
            .position(|(k, _, _)| {
                *k == crate::engine::SyncEventKind::MessageFetched
                    || *k == crate::engine::SyncEventKind::FolderSynced
            })
            .unwrap_or(usize::MAX);
        assert!(
            started_idx < first_fetch_idx,
            "FolderStarted 必须先于抓取类事件：started={started_idx} fetch={first_fetch_idx} events={events:?}"
        );
    }

    /// R-20261217-013：同夹多候选 → 整夹修复只 SELECT 一次（旧实现逐候选 SELECT
    /// 触发服务端断连 select_failed）；两候选都按远端头重解修复，令牌置 v2。
    #[tokio::test]
    async fn r013_legacy_repair_selects_once_per_folder() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let plain1 = "r013 第一封旧库 base64 正文候选";
        let plain2 = "r013 第二封旧库 base64 正文候选（同夹批量取）";
        let mk = |uid: u32, subj: &str, plain: &str| {
            let encoded = b64(plain);
            MockMessage::new(uid, subj, "sender@example.test", "me@local.test", &encoded)
                .with_header("MIME-Version: 1.0")
                .with_header("Content-Type: text/plain; charset=utf-8")
                .with_header("Content-Transfer-Encoding: base64")
        };
        let server = spawn_mini_imap(MiniImapConfig::new(
            "me@local.test",
            "pw",
            vec![mk(1, "legacy-1", plain1), mk(2, "legacy-2", plain2)],
        ))
        .await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let (inbox_id, ids) = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
            (
                inbox.id,
                msgs.iter().map(|m| (m.id, m.uid)).collect::<Vec<_>>(),
            )
        };
        assert_eq!(ids.len(), 2);
        {
            let store = db.lock().unwrap();
            // 模拟 0.8.13 旧库脏行：两封 body_text 均为裸 base64
            for (id, uid) in &ids {
                let encoded = b64(if *uid == 1 { plain1 } else { plain2 });
                store.update_message_body(*id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            }
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
        }
        let before = server.control.commands().len();
        let fixed = engine.repair_legacy_base64_bodies().await.unwrap();
        let tail = server.control.commands()[before..].to_vec();
        let selects: Vec<&String> = tail
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" SELECT "))
            .collect();
        assert_eq!(fixed, 2, "同夹两候选都按远端头重解修复");
        assert_eq!(
            selects.len(),
            1,
            "整夹修复只允许一次 SELECT（逐候选 SELECT 会触发断连）：{selects:?}"
        );
        {
            let store = db.lock().unwrap();
            let msgs = store.list_messages(inbox_id, 0, 10).unwrap();
            assert_eq!(
                msgs.iter().find(|m| m.uid == 1).unwrap().body_text,
                plain1
            );
            assert_eq!(
                msgs.iter().find(|m| m.uid == 2).unwrap().body_text,
                plain2
            );
            assert_eq!(
                store
                    .meta_get(&format!("legacy_base64_body_repair:{account_id}"))
                    .unwrap()
                    .as_deref(),
                Some("v2"),
                "全部候选终态 → 置 v2"
            );
        }
    }

    /// 0.8.13 旧库场景（无 header 列/body_text=base64）+ 0.8.14 误置 v1 令牌：
    /// 纯中文单行正文（无空白）旧候选门曾漏检；修复必须重抓远端 BODY[HEADER]+BODY[TEXT] 重解。
    #[tokio::test]
    async fn base64_body_rc_legacy_repair_chinese_no_space_after_poisoned_v1() {
        use base64::Engine as _;
        let plain = "这是一封旧邮件正文升级前已写成base64";
        let encoded = base64::engine::general_purpose::STANDARD.encode(plain.as_bytes());
        let msg = MockMessage::new(1, "旧邮件", "sender@example.test", "me@local.test", &encoded)
            .with_header("MIME-Version: 1.0")
            .with_header("Content-Type: text/plain; charset=utf-8")
            .with_header("Content-Transfer-Encoding: base64");
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![msg])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let (inbox_id, id) = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let m = store
                .list_messages(inbox.id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            assert_eq!(m.body_text, plain, "新链路按远端头正确解码");
            (inbox.id, m.id)
        };
        {
            let store = db.lock().unwrap();
            // 模拟 0.8.13 旧行：body_text=裸 base64；库内无 header 列（旧行无头可依）
            store.update_message_body(id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            // 模拟 0.8.14 已把令牌误置 v1（无候选/跳过仍写）：v2 语义必须重新扫描
            store.meta_set("legacy_base64_body_repair", "v1").unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v1").unwrap();
        }
        let fixed = engine.repair_legacy_base64_bodies().await.unwrap();
        assert_eq!(fixed, 1, "无空白中文 base64 旧行必须被重抓重解修复");
        {
            let store = db.lock().unwrap();
            let m = store
                .list_messages(inbox_id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            assert_eq!(m.body_text, plain);
            assert_eq!(
                store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
                Some("v2")
            );
        }
        let mut saw_diag = false;
        while let Ok(ev) = rx.try_recv() {
            if ev.detail.contains("候选 1") && ev.detail.contains("成功 1") {
                saw_diag = true;
            }
        }
        assert!(saw_diag, "修复需输出候选/成功/跳过诊断");
    }

    /// 旧库 GBK/GB18030 中文 body_text=base64（解码非 UTF-8，旧候选门漏检）。
    #[tokio::test]
    async fn base64_body_rc_legacy_repair_gbk_candidate() {
        use base64::Engine as _;
        let plain = "GBK编码旧邮件正文这是一段足够长的存量邮件内容";
        let (gbk, _, _) = encoding_rs::GB18030.encode(plain);
        let encoded = base64::engine::general_purpose::STANDARD.encode(gbk.as_ref());
        let msg = MockMessage::new(1, "旧邮件", "sender@example.test", "me@local.test", &encoded)
            .with_header("MIME-Version: 1.0")
            .with_header("Content-Type: text/plain; charset=GB18030")
            .with_header("Content-Transfer-Encoding: base64");
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![msg])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let id = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let m = store
                .list_messages(inbox.id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            assert_eq!(m.body_text, plain);
            store.update_message_body(m.id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
            m.id
        };
        assert_eq!(engine.repair_legacy_base64_bodies().await.unwrap(), 1);
        let store = db.lock().unwrap();
        assert_eq!(store.get_message(id).unwrap().unwrap().body_text, plain);
        assert_eq!(
            store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
            Some("v2")
        );
    }

    /// 网络/协议失败（BODY[TEXT] 畸形字面量 → 取正文失败）：不写完成令牌；
    /// 下一轮（新连接/同 UID）重试成功。
    #[tokio::test]
    async fn base64_body_rc_legacy_repair_failure_keeps_token_and_retries_next_round() {
        use base64::Engine as _;
        let plain = "网络失败后下一轮重试正文";
        let encoded = base64::engine::general_purpose::STANDARD.encode(plain.as_bytes());
        let new_msg = || {
            MockMessage::new(1, "旧邮件", "sender@example.test", "me@local.test", &encoded)
                .with_header("MIME-Version: 1.0")
                .with_header("Content-Type: text/plain; charset=utf-8")
                .with_header("Content-Transfer-Encoding: base64")
        };
        let malformed = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![new_msg()]);
        cfg.malformed_literal = malformed.clone();
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let (inbox_id, id) = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let m = store
                .list_messages(inbox.id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            store.update_message_body(m.id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
            (inbox.id, m.id)
        };
        malformed.lock().unwrap().insert(("INBOX".to_string(), 1));
        let fixed0 = engine.repair_legacy_base64_bodies().await.unwrap();
        assert_eq!(fixed0, 0, "取正文协议失败 → 0 修复");
        {
            let store = db.lock().unwrap();
            assert_eq!(
                store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
                Some("v0"),
                "失败轮不得写完成令牌"
            );
            assert_eq!(store.get_message(id).unwrap().unwrap().body_text, encoded);
        }
        // 下一轮：新服务器（同 UID/UIDVALIDITY）+ 新连接，重试成功。
        let server2 = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![new_msg()])).await;
        let mut client2 = ImapClient::new(ImapConfig::new(
            server2.addr.ip().to_string(),
            server2.addr.port(),
            Security::None,
        ));
        client2.connect().await.unwrap();
        client2.login("me@local.test", "pw").await.unwrap();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        let mut engine2 = SyncEngine::new(&mut client2, db.clone(), account_id, tx2);
        assert_eq!(engine2.repair_legacy_base64_bodies().await.unwrap(), 1);
        let store = db.lock().unwrap();
        assert_eq!(store.get_message(id).unwrap().unwrap().body_text, plain);
        assert_eq!(
            store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
            Some("v2")
        );
        let _ = inbox_id;
    }

    /// UIDVALIDITY 不符属未决（不写完成令牌），原文不动。
    #[tokio::test]
    async fn base64_body_rc_legacy_repair_uidvalidity_mismatch_keeps_token() {
        use base64::Engine as _;
        let plain = "UIDVALIDITY不符不得改写";
        let encoded = base64::engine::general_purpose::STANDARD.encode(plain.as_bytes());
        let msg = || {
            MockMessage::new(1, "旧邮件", "sender@example.test", "me@local.test", &encoded)
                .with_header("MIME-Version: 1.0")
                .with_header("Content-Type: text/plain; charset=utf-8")
                .with_header("Content-Transfer-Encoding: base64")
        };
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", vec![msg()])).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let id = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let m = store
                .list_messages(inbox.id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            store.update_message_body(m.id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
            m.id
        };
        let mut cfg2 = MiniImapConfig::new("me@local.test", "pw", vec![msg()]);
        cfg2.uidvalidity = 9999;
        let server2 = spawn_mini_imap(cfg2).await;
        let mut client2 = ImapClient::new(ImapConfig::new(
            server2.addr.ip().to_string(),
            server2.addr.port(),
            Security::None,
        ));
        client2.connect().await.unwrap();
        client2.login("me@local.test", "pw").await.unwrap();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        let mut engine2 = SyncEngine::new(&mut client2, db.clone(), account_id, tx2);
        assert_eq!(engine2.repair_legacy_base64_bodies().await.unwrap(), 0);
        let store = db.lock().unwrap();
        assert_eq!(store.get_message(id).unwrap().unwrap().body_text, encoded);
        assert_eq!(
            store.meta_get(&format!("legacy_base64_body_repair:{account_id}")).unwrap().as_deref(),
            Some("v0"),
            "未决候选不得写完成令牌"
        );
    }

    /// 部分文件夹失败（full_sync 早退路径）也必须执行存量 base64 修复。
    #[tokio::test]
    async fn base64_body_rc_legacy_repair_runs_even_when_other_folder_fails() {
        use base64::Engine as _;
        let plain = "部分夹失败仍修复的旧正文";
        let encoded = base64::engine::general_purpose::STANDARD.encode(plain.as_bytes());
        let msg = MockMessage::new(1, "旧邮件", "sender@example.test", "me@local.test", &encoded)
            .with_header("MIME-Version: 1.0")
            .with_header("Content-Type: text/plain; charset=utf-8")
            .with_header("Content-Transfer-Encoding: base64");
        let cfg = MiniImapConfig::new("me@local.test", "pw", vec![msg]);
        let select_drop = cfg.select_drop.clone();
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });
        engine.first_sync_limit = 500;
        engine.full_sync().await.expect("full_sync");
        let id = {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            let m = store
                .list_messages(inbox.id, 0, 10)
                .unwrap()
                .into_iter()
                .find(|m| m.uid == 1)
                .unwrap();
            store.update_message_body(m.id, &encoded, "", jmail_model::FetchState::Full).unwrap();
            store.meta_set(&format!("legacy_base64_body_repair:{account_id}"), "v0").unwrap();
            m.id
        };
        select_drop.lock().unwrap().insert("Sent Items".to_string());
        // P0（0.8.21）：单夹失败不再拖垮整轮——full_sync 返回 Ok（部分成功），
        // 失败夹计入 folders_failed 且 is_synced=false（可重试）。
        let res = engine
            .full_sync()
            .await
            .expect("Sent Items 掉线但 INBOX 成功 → 部分成功返回 Ok");
        assert_eq!(res.folders_failed, 1, "Sent Items 失败计入 folders_failed");
        let store = db.lock().unwrap();
        assert_eq!(
            store.get_message(id).unwrap().unwrap().body_text,
            plain,
            "部分夹失败早退前仍必须跑存量修复"
        );
    }

    #[tokio::test]
    async fn second_run_is_incremental_noop() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.first_sync_limit = 500;
        engine.full_sync().await.unwrap();
        let second: Outcome = engine.full_sync().await.expect("second");
        assert_eq!(second.pulled_new, 0, "UIDVALIDITY 不变 + last_uid 到位 → 无新");
        assert_eq!(second.flags_updated, 0);
    }

    // ── T2（R-20261211-007）：收信窗口生效（首同步 SINCE 裁剪 / 增量不裁剪）──

    /// 端到端：账户收信窗口 30 天 → 首同步只拉窗口内邮件（mock 的
    /// `UID SEARCH SINCE` 按 INTERNALDATE 过滤）；第二次 full_sync 走增量，
    /// **不得**再发任何 SEARCH（窗口只作用于首同步，07 §3.2）。
    #[tokio::test]
    async fn sync_window_days_trims_first_sync_but_not_incremental() {
        let today = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000),
        );
        let old_day = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000) - 400,
        );
        let msgs = vec![
            MockMessage::new(1, "历史存量", "a@old.test", "me@local.test", "旧正文")
                .with_internaldate(&old_day),
            MockMessage::new(2, "近期邮件", "b@new.test", "me@local.test", "新正文")
                .with_internaldate(&today),
        ];
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", msgs)).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 30;

        let outcome: Outcome = engine.full_sync().await.expect("full_sync");
        assert_eq!(outcome.pulled_new, 1, "30 天窗口只放行 1 封（另一封 400 天前）");

        // 线上形状：首同步确实发了 SINCE 检索（窗口真的落到协议层），日期 = 近 30 天
        let since_day = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000) - 30,
        );
        let cmds = server.control.commands();
        let since_cmds: Vec<&String> =
            cmds.iter().filter(|c| c.to_ascii_uppercase().contains("SEARCH SINCE")).collect();
        assert!(!since_cmds.is_empty(), "首同步须发 UID SEARCH SINCE，命令序列: {cmds:?}");
        assert!(
            since_cmds.iter().all(|c| c.contains(&since_day)),
            "SINCE 日期须为近 30 天（{since_day}）: {since_cmds:?}"
        );

        // 库内：只有窗口内那封
        {
            let store = db.lock().unwrap();
            let inbox = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .expect("INBOX");
            let rows = store.list_messages(inbox.id, 0, 10).unwrap();
            assert_eq!(rows.len(), 1, "窗口外存量不得入库: {:?}",
                rows.iter().map(|m| m.subject.clone()).collect::<Vec<_>>());
            assert_eq!(rows[0].subject.as_deref(), Some("近期邮件"));
        }

        // 增量：第二轮不得再发 SEARCH（只按 last_uid 续拉）
        let before = server.control.commands().len();
        let second: Outcome = engine.full_sync().await.expect("second");
        assert_eq!(second.pulled_new, 0);
        let tail: Vec<String> = server.control.commands()[before..].to_vec();
        assert!(
            !tail.iter().any(|c| c.to_ascii_uppercase().contains("SEARCH")),
            "增量路径不得被窗口裁剪/再检索: {tail:?}"
        );
    }

    // ── 同步慢根因 A+B 修复回归（0.8.13）───────────────────────────────────

    fn uid_fetch_sets(cmds: &[String]) -> Vec<String> {
        cmds.iter()
            .filter_map(|c| {
                let t: Vec<&str> = c.split_whitespace().collect();
                if t.len() > 3
                    && t[1].eq_ignore_ascii_case("UID")
                    && t[2].eq_ignore_ascii_case("FETCH")
                {
                    Some(t[3].to_string())
                } else {
                    None
                }
            })
            .collect()
    }

    /// A 修复（引擎层·评审补充①）：窗口按 SINCE 命中 UID 集合抓取。
    /// uid 1..6、SINCE 只命中 {3,5,6}（1/2/4 为窗口外旧邮件）：断言头/体 FETCH
    /// 命令均为集合 `3,5,6`，不含 1/2/4，也不出现连续区间 `:`；库内只落 3 封。
    #[tokio::test]
    async fn first_sync_fetches_since_hit_uids_as_set_not_range() {
        let today = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000),
        );
        let old = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000) - 400,
        );
        let msgs = vec![
            MockMessage::new(1, "旧1", "o@x.test", "me@local.test", "旧正文1").with_internaldate(&old),
            MockMessage::new(2, "旧2", "o@x.test", "me@local.test", "旧正文2").with_internaldate(&old),
            MockMessage::new(3, "新3", "n@x.test", "me@local.test", "新正文3").with_internaldate(&today),
            MockMessage::new(4, "旧4", "o@x.test", "me@local.test", "旧正文4").with_internaldate(&old),
            MockMessage::new(5, "新5", "n@x.test", "me@local.test", "新正文5").with_internaldate(&today),
            MockMessage::new(6, "新6", "n@x.test", "me@local.test", "新正文6").with_internaldate(&today),
        ];
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", msgs)).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 90;

        let outcome: Outcome = engine.full_sync().await.expect("full_sync");
        assert_eq!(outcome.pulled_new, 3, "仅 SINCE 命中 3 封入库");
        let cmds = server.control.commands();
        assert!(cmds.iter().any(|c| c.contains("UID SEARCH SINCE")), "序列: {cmds:?}");
        let fetch_sets = uid_fetch_sets(&cmds);
        assert_eq!(fetch_sets.len(), 2, "头+正文各一次集合 FETCH: {cmds:?}");
        assert!(
            fetch_sets.iter().all(|s| s == "3,5,6"),
            "FETCH 必须为 SINCE 命中集合 3,5,6，不含 1/2/4: {fetch_sets:?}"
        );
        assert!(
            !fetch_sets.iter().any(|s| s.contains(':')),
            "不得再按连续 UID 区间抓取: {fetch_sets:?}"
        );
        let store = db.lock().unwrap();
        let inbox = store
            .list_folders(account_id)
            .unwrap()
            .into_iter()
            .find(|f| f.remote_name == "INBOX")
            .expect("INBOX");
        let rows = store.list_messages(inbox.id, 0, 10).unwrap();
        let mut subjects: Vec<String> = rows.iter().filter_map(|m| m.subject.clone()).collect();
        subjects.sort();
        assert_eq!(
            subjects,
            vec!["新3".to_string(), "新5".to_string(), "新6".to_string()],
            "窗口外旧邮件不得入库"
        );
    }

    /// A 修复（引擎层·全量窗口 window=0）：先 `UID SEARCH ALL` 取全量 UID 列表，
    /// 仍按 UID 集合抓取（`1,2,5`，不按 `1:5` 连续区间）。
    #[tokio::test]
    async fn full_window_uses_uid_search_all_and_set_fetch() {
        let msgs = vec![
            MockMessage::new(1, "m1", "a@x.test", "me@local.test", "b1"),
            MockMessage::new(2, "m2", "a@x.test", "me@local.test", "b2"),
            MockMessage::new(5, "m5", "a@x.test", "me@local.test", "b5"),
        ];
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", msgs)).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 0;

        let outcome: Outcome = engine.full_sync().await.expect("full_sync");
        assert_eq!(outcome.pulled_new, 3);
        let cmds = server.control.commands();
        assert!(
            cmds.iter().any(|c| c.contains("UID SEARCH ALL")),
            "全量模式须先取全量 UID 列表: {cmds:?}"
        );
        let fetch_sets = uid_fetch_sets(&cmds);
        assert_eq!(fetch_sets.len(), 2, "头+正文各一次集合 FETCH: {cmds:?}");
        assert!(
            fetch_sets.iter().all(|s| s == "1,2,5"),
            "全量模式也走 UID 集合（1,2,5）: {fetch_sets:?}"
        );
        assert!(
            !fetch_sets.iter().any(|s| s.contains(':')),
            "全量模式不得按连续区间 1:5 抓取: {fetch_sets:?}"
        );
    }

    /// B 修复 + 评审补充③：窗口内邮件命中畸形 literal → 单夹判协议错、连接
    /// 重置、full_sync 用 creds 重连后继续其余夹，最后汇总 Err（不静默吞）；
    /// 总耗时在 3s 量级（旧实现单封卡满 30s）。
    #[tokio::test]
    async fn malformed_literal_fails_folder_reconnects_and_continues_others() {
        let today = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000),
        );
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![])
            .with_folder_messages(
                "INBOX.&YqWIaA-",
                vec![MockMessage::new(1, "报表窗口内畸形", "a@x.test", "me@local.test", "坏正文")
                    .with_internaldate(&today)],
            )
            .with_folder_messages(
                "INBOX.&T911WQ-",
                vec![MockMessage::new(1, "保留正常", "a@x.test", "me@local.test", "保留正文")
                    .with_internaldate(&today)],
            )
            .with_folder_messages(
                "INBOX",
                vec![MockMessage::new(1, "收件箱正常", "a@x.test", "me@local.test", "收件箱正文")
                    .with_internaldate(&today)],
            )
            .with_malformed_literal("INBOX.&YqWIaA-", 1);
        cfg.list_lines = Some(vec![
            r#"* LIST (\HasNoChildren) "." "INBOX.&YqWIaA-""#.into(),
            r#"* LIST (\HasNoChildren) "." "INBOX.&T911WQ-""#.into(),
            r#"* LIST (\HasNoChildren) "." INBOX"#.into(),
        ]);
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 90;
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        let started = std::time::Instant::now();
        // P0（0.8.21）：单夹畸形 literal 不再拖垮整轮——自动重试一次仍失败后
        // 继续其余夹，full_sync 返回 Ok（部分成功），失败夹计入 folders_failed。
        let outcome = engine
            .full_sync()
            .await
            .expect("单夹畸形 literal → 部分成功 Ok（其余夹已同步）");
        let elapsed = started.elapsed();
        assert_eq!(outcome.folders_failed, 1, "1 个夹失败计入 folders_failed");
        assert!(elapsed < Duration::from_secs(15), "literal 空闲超时不卡 30s: {elapsed:?}");
        let mut failed_details = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if ev.kind == crate::engine::SyncEventKind::Failed {
                failed_details.push(ev.detail);
            }
        }
        let msg = failed_details.join("\n");
        assert!(msg.contains("报表"), "失败事件应含失败夹名（解码后）: {msg}");
        assert!(msg.contains("字面量"), "失败事件应含字面量协议错误: {msg}");
        assert!(msg.contains("自动重试"), "失败事件应说明已自动重试: {msg}");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        let by = |rn: &str| {
            folders
                .iter()
                .find(|f| f.remote_name == rn)
                .unwrap_or_else(|| panic!("缺夹 {rn}"))
        };
        assert!(!by("INBOX.&YqWIaA-").is_synced, "畸形 literal 夹本轮失败未完成");
        assert!(by("INBOX.&T911WQ-").is_synced, "重连后其余夹继续同步（保留）");
        assert!(by("INBOX").is_synced, "重连后其余夹继续同步（INBOX）");
        {
            let store = db.lock().unwrap();
            let inbox = by("INBOX");
            let rows = store.list_messages(inbox.id, 0, 10).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].subject.as_deref(), Some("收件箱正常"));
            let keep = by("INBOX.&T911WQ-");
            let rows = store.list_messages(keep.id, 0, 10).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].subject.as_deref(), Some("保留正常"));
        }
        let cmds = server.control.commands();
        let logins = cmds
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" LOGIN "))
            .count();
        assert!(logins >= 2, "单夹失败后必须重连重登，LOGIN 次数={logins}");
        let selects: Vec<String> = cmds
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" SELECT "))
            .cloned()
            .collect();
        assert!(
            selects.iter().any(|c| c.contains("INBOX.&T911WQ-")),
            "重连后继续 保留: {selects:?}"
        );
        assert!(
            selects.iter().any(|c| c.ends_with("\"INBOX\"")),
            "重连后继续 INBOX: {selects:?}"
        );
    }

    /// 评审补充④：6xm 形态等价 mock 端到端回归。
    /// LIST 顺序与真实服务器一致：npm→GitHub→通知→报表→保留→Spam→Trash→Sent→
    /// Drafts→INBOX（INBOX 最后）；报表 uid 4,5,6,12,13,14 与 保留 uid 37..=54
    /// 为窗口外旧邮件且注入畸形 literal（0 字节）。SINCE(90 天) 命中集合不含这些
    /// 旧 UID → 不应被 FETCH → 整轮成功、INBOX 最后也收齐、自寄件在库。
    #[tokio::test]
    async fn sixm_shape_fixture_syncs_inbox_last_without_touching_malformed_old() {
        let today = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000),
        );
        let old = jmail_protocol::imap::imap_date_from_days(
            jmail_model::now_epoch_ms().div_euclid(86_400_000) - 400,
        );
        let mk = |uid: u32, subject: String, day: &str| {
            MockMessage::new(uid, &subject, "s@x.test", "me@local.test", "body").with_internaldate(day)
        };
        let report_old: Vec<u32> = vec![4, 5, 6, 12, 13, 14];
        let report_set: String = (1..=17u32)
            .filter(|u| !report_old.contains(u))
            .map(|u| u.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let keep_old: Vec<u32> = (37..=54).collect();
        let keep_set: String = (1..=58u32)
            .filter(|u| !keep_old.contains(u))
            .map(|u| u.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let mut malformed: Vec<(&str, u32)> = Vec::new();
        let report_msgs: Vec<MockMessage> = (1..=17u32)
            .map(|u| {
                let is_old = report_old.contains(&u);
                if is_old {
                    malformed.push(("INBOX.&YqWIaA-", u));
                }
                mk(u, format!("报表-{u}"), if is_old { &old } else { &today })
            })
            .collect();
        let keep_msgs: Vec<MockMessage> = (1..=58u32)
            .map(|u| {
                let is_old = keep_old.contains(&u);
                if is_old {
                    malformed.push(("INBOX.&T911WQ-", u));
                }
                mk(u, format!("保留-{u}"), if is_old { &old } else { &today })
            })
            .collect();
        let inbox_msgs: Vec<MockMessage> = (614..=627u32)
            .map(|u| {
                let subject = if u == 627 {
                    "Jmail 0.8.13 foldermap verify6 self-send 20261217".to_string()
                } else {
                    format!("INBOX-{u}")
                };
                mk(u, subject, &today)
            })
            .collect();
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", inbox_msgs)
            .with_folder_messages(
                "INBOX.npm",
                (1..=29u32).map(|u| mk(u, format!("npm-{u}"), &today)).collect(),
            )
            .with_folder_messages(
                "INBOX.GitHub",
                (1..=303u32).map(|u| mk(u, format!("GitHub-{u}"), &today)).collect(),
            )
            .with_folder_messages(
                "INBOX.&kBp35Q-",
                (1..=148u32).map(|u| mk(u, format!("通知-{u}"), &today)).collect(),
            )
            .with_folder_messages("INBOX.&YqWIaA-", report_msgs)
            .with_folder_messages("INBOX.&T911WQ-", keep_msgs)
            .with_folder_messages("Spam", vec![])
            .with_folder_messages(
                "Trash",
                (1..=8u32).map(|u| mk(u, format!("Trash-{u}"), &today)).collect(),
            )
            .with_folder_messages(
                "Sent",
                (1..=264u32).map(|u| mk(u, format!("Sent-{u}"), &today)).collect(),
            )
            .with_folder_messages("Drafts", vec![]);
        for (folder, uid) in &malformed {
            cfg = cfg.with_malformed_literal(folder, *uid);
        }
        cfg.list_lines = Some(
            [
                r#"* LIST (\HasNoChildren) "." "INBOX.npm""#,
                r#"* LIST (\HasNoChildren) "." "INBOX.GitHub""#,
                r#"* LIST (\HasNoChildren) "." "INBOX.&kBp35Q-""#,
                r#"* LIST (\HasNoChildren) "." "INBOX.&YqWIaA-""#,
                r#"* LIST (\HasNoChildren) "." "INBOX.&T911WQ-""#,
                r#"* LIST (\Junk \HasNoChildren) "." "Spam""#,
                r#"* LIST (\Trash \HasNoChildren) "." "Trash""#,
                r#"* LIST (\Sent \HasNoChildren) "." "Sent""#,
                r#"* LIST (\Drafts \HasNoChildren) "." "Drafts""#,
                r#"* LIST (\HasChildren) "." "INBOX""#,
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
        );
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.sync_window_days = 90;

        let started = std::time::Instant::now();
        let outcome: Outcome = engine.full_sync().await.expect("6xm 形态首同步应完整成功");
        assert!(started.elapsed() < Duration::from_secs(30), "不应因旧畸形 literal 卡住: {:?}", started.elapsed());
        // 窗口内应落：29+303+148+(17-6)+(58-18)+0+8+264+0+14 = 817
        assert_eq!(outcome.pulled_new, 817, "窗口内邮件总数");

        // 命令序列：SELECT 顺序与 LIST 一致（INBOX 最后）
        let cmds = server.control.commands();
        let select_order: Vec<String> = cmds
            .iter()
            .filter_map(|c| {
                let t: Vec<&str> = c.split_whitespace().collect();
                if t.len() > 2 && t[1].eq_ignore_ascii_case("SELECT") {
                    Some(t[2].trim_matches('"').to_string())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            select_order,
            vec![
                "INBOX.npm",
                "INBOX.GitHub",
                "INBOX.&kBp35Q-",
                "INBOX.&YqWIaA-",
                "INBOX.&T911WQ-",
                "Spam",
                "Trash",
                "Sent",
                "Drafts",
                "INBOX",
            ],
            "SELECT 顺序应与 LIST 一致（INBOX 最后）"
        );

        // 按 SELECT 分段收集各夹 FETCH 集合：报表/保留/INBOX 必须是窗口命中集合
        let mut per_folder: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        let mut current = String::new();
        for c in &cmds {
            let t: Vec<&str> = c.split_whitespace().collect();
            if t.len() > 2 && t[1].eq_ignore_ascii_case("SELECT") {
                current = t[2].trim_matches('"').to_string();
            } else if t.len() > 3
                && t[1].eq_ignore_ascii_case("UID")
                && t[2].eq_ignore_ascii_case("FETCH")
            {
                per_folder.entry(current.clone()).or_default().push(t[3].to_string());
            }
        }
        let report_sets = per_folder.get("INBOX.&YqWIaA-").expect("报表 FETCH");
        assert_eq!(report_sets.len(), 2, "报表：头+正文两次集合 FETCH: {report_sets:?}");
        assert!(
            report_sets.iter().all(|s| *s == report_set),
            "报表 FETCH 集合应为 SINCE 命中全集（不含旧畸形 uid 4/5/6/12/13/14）: {report_sets:?} vs {report_set}"
        );
        let keep_sets = per_folder.get("INBOX.&T911WQ-").expect("保留 FETCH");
        assert_eq!(keep_sets.len(), 2, "保留：头+正文两次集合 FETCH: {keep_sets:?}");
        assert!(
            keep_sets.iter().all(|s| *s == keep_set),
            "保留 FETCH 集合应为 SINCE 命中全集（不含旧畸形 uid 37..=54）: {keep_sets:?}"
        );
        for s in report_sets {
            let uids: Vec<u32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            assert!(
                !uids.iter().any(|u| report_old.contains(u)),
                "报表 FETCH 集合混入窗口外旧畸形 UID: {s}"
            );
            assert!(!s.contains(':'), "不得出现连续区间: {s}");
        }
        for s in keep_sets {
            let uids: Vec<u32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            assert!(
                !uids.iter().any(|u| keep_old.contains(u)),
                "保留 FETCH 集合混入窗口外旧畸形 UID: {s}"
            );
            assert!(!s.contains(':'), "不得出现连续区间: {s}");
        }
        let inbox_set: Vec<String> = (614..=627u32).map(|u| u.to_string()).collect();
        let inbox_set = inbox_set.join(",");
        let inbox_sets = per_folder.get("INBOX").expect("INBOX FETCH");
        assert_eq!(inbox_sets.len(), 2, "INBOX：头+正文两次集合 FETCH: {inbox_sets:?}");
        assert!(
            inbox_sets.iter().all(|s| *s == inbox_set),
            "INBOX 作为最后一夹按 UID 集合 614..627 抓取: {inbox_sets:?}"
        );

        // 库内核对
        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let by = |rn: &str| {
            folders
                .iter()
                .find(|f| f.remote_name == rn)
                .unwrap_or_else(|| panic!("缺夹 {rn}"))
        };
        for rn in [
            "INBOX.npm",
            "INBOX.GitHub",
            "INBOX.&kBp35Q-",
            "INBOX.&YqWIaA-",
            "INBOX.&T911WQ-",
            "Spam",
            "Trash",
            "Sent",
            "Drafts",
            "INBOX",
        ] {
            assert!(by(rn).is_synced, "夹 {rn} 应已同步");
        }
        let count = |rn: &str| store.list_messages(by(rn).id, 0, 1000).unwrap().len();
        assert_eq!(count("INBOX.npm"), 29);
        assert_eq!(count("INBOX.GitHub"), 303);
        assert_eq!(count("INBOX.&kBp35Q-"), 148);
        assert_eq!(count("INBOX.&YqWIaA-"), 11, "报表窗口内 11 封");
        assert_eq!(count("INBOX.&T911WQ-"), 40, "保留窗口内 40 封");
        assert_eq!(count("Trash"), 8);
        assert_eq!(count("Sent"), 264);
        assert_eq!(count("INBOX"), 14, "INBOX 最后仍收齐 14 封");
        assert_eq!(by("INBOX").last_uid, 627, "INBOX 末 UID = 627（自寄件）");
        let inbox_rows = store.list_messages(by("INBOX").id, 0, 100).unwrap();
        assert!(
            inbox_rows
                .iter()
                .any(|m| m.subject.as_deref() == Some("Jmail 0.8.13 foldermap verify6 self-send 20261217")),
            "自寄件（INBOX UID627）应按窗口内集合收入收件箱"
        );
    }

    // ── W35-F5（R-103① Bug A）收取管线 flags 保真回归锁 ─────────────────────    // 取证（data-w35 冻结库）：id=45（uid=3371 APPEND 无 \Seen）insert 时
    // flags_changed_at=NULL（未读入库），SEEN 于 +10.7min 由 openThread 写入
    //（sync_op #95/#96 吻合）——「入库即置已读」不成立；本组测试锁定保真行为。

    /// 端到端：真 mock IMAP（FETCH 恒回 `FLAGS ()`）→ full_sync → 全部入库**未读**
    /// + folder_unread_counts 口径收件箱条目=2（修复断言：入库即置已读即红）。
    #[tokio::test]
    async fn w35_f5_full_sync_keeps_fetched_unread_unread() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        let outcome: Outcome = engine.full_sync().await.expect("full_sync");
        assert_eq!(outcome.pulled_new, 2);
        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 2);
        assert!(
            msgs.iter().all(|m| m.flags == 0),
            "入库未读保持未读: {:?}",
            msgs.iter().map(|m| m.flags).collect::<Vec<_>>()
        );
        let unread: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM message WHERE folder_id = ?1 AND orphaned = 0 AND (flags & 1) = 0",
                [inbox.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unread, 2, "folder_unread_counts 口径：收件箱未读=2");
    }

    /// 纯函数：FETCH FLAGS 列 → 位掩码忠实映射（远端未读 → 本地未读；\Seen → SEEN；
    /// 大小写不敏感——服务器端变体 \seen/\SEEN 同样命中）。
    #[test]
    fn w35_f5_to_new_message_flags_mapping_is_faithful() {
        let mut fm = jmail_protocol::FetchedMessage { uid: 1, seq: 1, ..Default::default() };
        fm.flags = vec!["\\Seen".to_string()];
        let seen = crate::engine::to_new_message(1, 2, 42, &fm, None, &[]);
        assert_eq!(seen.flags, jmail_model::msg_flags::SEEN, "\\Seen → SEEN 位");
        fm.flags = vec!["\\seen".to_string(), "\\Flagged".to_string()];
        let mixed = crate::engine::to_new_message(1, 2, 42, &fm, None, &[]);
        assert_eq!(
            mixed.flags,
            jmail_model::msg_flags::SEEN | jmail_model::msg_flags::FLAGGED,
            "小写 \\seen 命中（to_ascii_uppercase 口径）"
        );
        fm.flags = vec![];
        let unseen = crate::engine::to_new_message(1, 2, 42, &fm, None, &[]);
        assert_eq!(unseen.flags, 0, "远端未读（FLAGS 缺省空）→ 本地未读");
    }

    #[tokio::test]
    async fn uidvalidity_change_orphans_old_generation_and_repulls() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.full_sync().await.unwrap();

        // 伪造旧代：已有两封邮件与 folder 行都改写为旧代 999（模拟服务器换代前的本地态）
        {
            let store = db.lock().unwrap();
            let folders = store.list_folders(account_id).unwrap();
            let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap().id;
            store
                .conn
                .execute("UPDATE message SET uidvalidity = 999 WHERE folder_id = ?1", [inbox])
                .unwrap();
            store.update_folder_progress(inbox, 999, 2, 0, true).unwrap();
        }

        let outcome: Outcome = engine.full_sync().await.expect("generation sync");
        assert_eq!(outcome.orphaned, 2, "旧代 999 两封置 orphaned");
        assert_eq!(outcome.pulled_new, 2, "新代 4242 全量重拉（不受旧代同 uid 去重拦截）");

        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
        assert_eq!(inbox.uidvalidity, 4242);
        assert_eq!(inbox.last_uid, 2);
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 2, "orphaned 不出现在列表");
        assert!(msgs.iter().all(|m| !m.orphaned && m.uidvalidity == 4242));
    }

    #[tokio::test]
    async fn idle_step_processes_exists_event() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        client.select("INBOX").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db, account_id, tx);

        // 先注入同步基础（文件夹行），再推 EXISTS
        {
            let store = engine.db.lock().unwrap();
            store.upsert_folder(account_id, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0).unwrap();
        }
        let ctl = server.control.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            ctl.notify_exists(3);
        });
        let ev = engine.idle_step("INBOX", Duration::from_secs(3)).await.expect("idle_step");
        assert_eq!(ev, IdleEvent::Exists(3));
    }

    // ── P1-7①：IDLE 循环的停机响应（旧实现最坏等满 29 分钟预算）───────────────

    /// `run_idle_loop` 在途等待期间收到 shutdown → **秒级**返回（不是等满 IDLE 预算）。
    #[tokio::test]
    async fn secfix_idle_loop_returns_promptly_on_shutdown() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        client.select("INBOX").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db, account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        // 150ms 后叫停（此刻循环正处于 29 分钟预算的 IDLE 等待里）
        let stopper = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let _ = shutdown_tx.send(true);
        });
        let started = std::time::Instant::now();
        let res = engine.run_idle_loop("INBOX", &mut shutdown_rx).await;
        let elapsed = started.elapsed();
        assert!(res.is_ok(), "停机是正常退出: {res:?}");
        assert!(
            elapsed < Duration::from_secs(5),
            "停机后必须秒级返回（旧实现要等满 IDLE 预算），实际 {elapsed:?}"
        );
        let _ = stopper.await;
    }

    /// shutdown 已置位再进入循环 → 立即返回（轮次边界判定不退化）。
    #[tokio::test]
    async fn secfix_idle_loop_exits_immediately_when_already_stopped() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        client.select("INBOX").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db, account_id, tx);
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(true);
        let _ = &shutdown_tx;
        let started = std::time::Instant::now();
        let res = engine.run_idle_loop("INBOX", &mut shutdown_rx).await;
        assert!(res.is_ok());
        assert!(started.elapsed() < Duration::from_secs(2), "已停机 → 不进入任何等待");
    }

    // ── P1-8：Authentication-Results 只信末实例 + authserv-id 域校验 ────────────

    /// 伪造首头 pass + 末头 fail（本域 authserv-id）→ `AUTH_RESULTS_FAIL` 置位，
    /// 且入库的 `auth_results` 原文 = **末实例**（不是被伪造的首实例）。
    #[test]
    fn secfix_auth_results_uses_last_instance_with_matching_authserv() {
        let raw = concat!(
            "From: paypal <notice@secure-verify.top>\r\n",
            "Authentication-Results: mx.secure-verify.top; spf=pass dkim=pass dmarc=pass\r\n",
            "Authentication-Results: mx.qq.com; spf=fail dkim=fail dmarc=fail\r\n",
            "Subject: 认证头伪造\r\n\r\n",
            "body\r\n"
        );
        let mut fm = jmail_protocol::FetchedMessage { uid: 7, seq: 1, ..Default::default() };
        fm.header = Some(raw.as_bytes().to_vec());
        fm.envelope = Some(jmail_protocol::Envelope {
            subject: Some("认证头伪造".into()),
            from: vec![jmail_model::Address { name: Some("paypal".into()), email: "notice@secure-verify.top".into() }],
            to: vec![jmail_model::Address { name: None, email: "me@qq.com".into() }],
            ..Default::default()
        });
        let domains = vec!["qq.com".to_string()];
        let new = crate::engine::to_new_message(1, 2, 42, &fm, None, &domains);
        assert_ne!(
            new.risk_flags & jmail_mail::risk::AUTH_RESULTS_FAIL,
            0,
            "末实例 fail 必须置位（首实例是被伪造的 pass）"
        );
        let stored = new.auth_results.as_deref().unwrap_or("");
        assert!(stored.contains("dmarc=fail"), "入库原文取末实例: {stored}");
        assert!(!stored.contains("secure-verify"), "不得存伪造首实例: {stored}");
    }

    /// 只有一条**非本域** authserv-id 的头（伪造）→ 该头不参与判定：
    /// 不置位（即使它自称 fail），也不抑制其它信号。
    #[test]
    fn secfix_forged_auth_results_ignored_entirely() {
        let raw = concat!(
            "From: Alice <alice@example.com>\r\n",
            "Authentication-Results: evil.example; spf=fail dkim=fail dmarc=fail\r\n",
            "\r\nbody\r\n"
        );
        let mut fm = jmail_protocol::FetchedMessage { uid: 8, seq: 1, ..Default::default() };
        fm.header = Some(raw.as_bytes().to_vec());
        fm.envelope = Some(jmail_protocol::Envelope {
            subject: Some("伪造认证头".into()),
            from: vec![jmail_model::Address { name: Some("Alice".into()), email: "alice@example.com".into() }],
            to: vec![jmail_model::Address { name: None, email: "me@qq.com".into() }],
            ..Default::default()
        });
        let domains = vec!["qq.com".to_string()];
        let new = crate::engine::to_new_message(1, 2, 42, &fm, None, &domains);
        assert_eq!(
            new.risk_flags & jmail_mail::risk::AUTH_RESULTS_FAIL,
            0,
            "非本域 authserv-id 的头不得置位"
        );
        assert!(new.auth_results.is_none(), "不可信头不入库（不参与任何判定）");
    }

    // ── M1-W3：批量正文（缺口 #9）+ HTML part 存储（缺口 #8）────────────────────

    #[tokio::test]
    async fn full_sync_batch_fetches_bodies_in_one_command() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.full_sync().await.expect("full_sync");

        // 命令序列真实出现批量正文取（单 RTT），且不再出现逐封 UID FETCH 1 (BODY.PEEK[TEXT])
        // A 修复后批量命令为集合式 `1,2`（非连续区间 `1:2`）。
        let cmds = server.control.commands();
        let batch = cmds.iter().any(|c| c.contains("UID FETCH 1,2 (UID BODY.PEEK[TEXT])"));
        assert!(batch, "必须有集合式批量 BODY.PEEK[TEXT] 命令: {cmds:?}");
        let per_msg = cmds.iter().any(|c| {
            c.contains("UID FETCH 1 (BODY.PEEK[TEXT])") || c.contains("UID FETCH 2 (BODY.PEEK[TEXT])")
        });
        assert!(!per_msg, "批量成功时不应回退逐封: {cmds:?}");
        // 正文仍正确入库
        let store = db.lock().unwrap();
        let inbox = store.list_folders(account_id).unwrap().into_iter().find(|f| f.remote_name == "INBOX").unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert!(msgs.iter().all(|m| m.fetch_state == jmail_model::FetchState::Full));
        let cjk = msgs.iter().find(|m| m.body_text.contains("482913"));
        assert!(cjk.is_some());
        // 纯文本邮件无 HTML part → 不误写 body_html_ref
        assert!(msgs.iter().all(|m| m.body_html_ref.is_none()));
    }

    #[tokio::test]
    async fn full_sync_stores_html_part_into_blobstore() {
        let html_mail = jmail_protocol::testmock::MockMessage::new(
            1,
            "富文本周报",
            "boss@example.test",
            "me@local.test",
            "<p>富文本 <b>正文</b> <script>alert(1)</script></p>",
        );
        let server = spawn_mini_imap(MiniImapConfig::new(
            "me@local.test",
            "pw",
            vec![html_mail, jmail_protocol::testmock::MockMessage::new(2, "纯文本", "a@b.test", "me@local.test", "plain body")],
        ))
        .await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());

        let blob_root = std::env::temp_dir().join(format!("jmail_sync_blob_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&blob_root);
        let blob = Arc::new(jmail_store::BlobStore::new(
            &blob_root,
            jmail_crypto::derive_kek("sync-test", &[5u8; 16], jmail_crypto::MasterPasswordParams::light()),
        ));

        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.blob = Some(blob.clone());
        engine.full_sync().await.expect("full_sync");

        let store = db.lock().unwrap();
        let inbox = store.list_folders(account_id).unwrap().into_iter().find(|f| f.remote_name == "INBOX").unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        let html_msg = msgs.iter().find(|m| m.subject.as_deref() == Some("富文本周报")).expect("富文本邮件");
        let r = html_msg.body_html_ref.clone().expect("HTML part 已落 blobs");
        let stored_html = String::from_utf8(blob.read(&r).unwrap()).unwrap();
        assert!(stored_html.contains("富文本"), "blob 回读: {stored_html}");
        // 纯文本邮件无 html_ref
        let plain = msgs.iter().find(|m| m.subject.as_deref() == Some("纯文本")).unwrap();
        assert!(plain.body_html_ref.is_none());
        let _ = std::fs::remove_dir_all(&blob_root);
    }

    // ── W6（R-20261203-006 返工 ②）：真实 multipart EML fixture 端到端入库 ────

    /// 真实 base64 multipart EML（实测截图同构）→ mock IMAP 全链同步入库 →
    /// 断言库内 body_text 与 snippet 均无 boundary/CTE 头且正文可读（锁定
    /// 「入库路径解析后再入 body_text」——W5 实测只生效了头字段解码的回归防线）。
    #[tokio::test]
    async fn w6_full_sync_ingests_base64_multipart_eml_without_mime_source() {
        use base64::Engine as _;
        let gb_plain = {
            let (cow, _, _) = encoding_rs::GB18030.encode("尊敬的客户：您的验证码是748201，请勿泄露。");
            base64::engine::general_purpose::STANDARD.encode(cow.as_ref())
        };
        let boundary = "NextPart_62ED1830_124192C8_3B325958";
        let emul_text_section = format!(
            "--{boundary}\r\n\
             Content-Type: text/plain; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             {gb_plain}\r\n\
             --{boundary}\r\n\
             Content-Type: text/html; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             {0}\r\n\
             --{boundary}--\r\n",
            base64::engine::general_purpose::STANDARD.encode("<html><body><p>验证码 748201</p></body></html>".as_bytes())
        );
        let subject_raw = format!(
            "=?utf-8?B?{0}?= =?utf-8?B?{1}?=",
            base64::engine::general_purpose::STANDARD.encode("腾讯成功".as_bytes()),
            base64::engine::general_purpose::STANDARD.encode("助手通知".as_bytes()),
        );
        let from_raw = format!(
            "=?utf-8?B?{0}?= <info8@qq.com>",
            base64::engine::general_purpose::STANDARD.encode("腾讯团队".as_bytes()),
        );
        let server = spawn_mini_imap(MiniImapConfig::new(
            "me@local.test",
            "pw",
            vec![jmail_protocol::testmock::MockMessage::new(
                1,
                &subject_raw,
                &from_raw,
                "me@local.test",
                &emul_text_section,
            )],
        ))
        .await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.full_sync().await.expect("full_sync");

        // 全链断言（库内真值，非投影）
        let store = db.lock().unwrap();
        let inbox = store
            .list_folders(account_id)
            .unwrap()
            .into_iter()
            .find(|f| f.remote_name == "INBOX")
            .unwrap();
        let msgs = store.list_messages(inbox.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 1);
        let m = &msgs[0];
        assert_eq!(m.fetch_state, jmail_model::FetchState::Full);
        assert!(
            m.body_text.contains("验证码是748201"),
            "正文已解码入库（gb18030+base64）: {:?}",
            m.body_text
        );
        assert!(!m.body_text.contains(boundary), "body_text 无 boundary");
        assert!(!m.body_text.contains("Content-Transfer-Encoding"), "body_text 无 CTE 头");
        assert!(!m.snippet_text.contains(boundary), "snippet 无 boundary: {}", m.snippet_text);
        assert!(m.snippet_text.contains("验证码"), "snippet 来自正文: {}", m.snippet_text);
    }

    // ── W6（R-20261203-014）：modified UTF-7 文件夹 display_name 入库 ─────────

    /// LIST 返回 &UXZO1mWHTvZZOQ- → remote_name 保留原编码、display_name 中文。
    #[tokio::test]
    async fn w6_full_sync_stores_decoded_folder_display_name() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        // 引擎上游 LIST 之外：直接驱动 upsert 路径的语义由 mock LIST 行决定；
        // mock 的文件夹清单不可配 → 这里验证引擎同款解码语义（engine 展平逻辑）。
        let display = jmail_mail::decode_modified_utf7("&UXZO1mWHTvZZOQ-");
        {
            let store = db.lock().unwrap();
            let fid = store.upsert_folder(account_id, "&UXZO1mWHTvZZOQ-", &display, None, 9).unwrap();
            let f = store.get_folder(fid).unwrap().unwrap();
            assert_eq!(f.remote_name, "&UXZO1mWHTvZZOQ-", "remote_name 原编码保留（SELECT 用）");
            assert_eq!(f.display_name, "其他文件夹", "display_name 存解码 UTF-8");
        }
        // mock 全链仍走通；R-20261216-004：mock LIST 的 INBOX 无 SPECIAL-USE 属性
        // → 名称精确回退识别为 Inbox，display_name 用权威中文映射「收件箱」；
        // special_use 有值时的权威中文映射由 engine.rs match 分支保证（上方
        // upsert 直驱段已验证无标志夹 display 解码落库语义）。
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.full_sync().await.unwrap();
        let store = db.lock().unwrap();
        let inbox = store
            .list_folders(account_id)
            .unwrap()
            .into_iter()
            .find(|f| f.remote_name == "INBOX")
            .expect("INBOX");
        assert_eq!(
            inbox.display_name, "收件箱",
            "无 \\Inbox 属性 INBOX 按名称回退识别为标准夹"
        );
        assert_eq!(inbox.special_use, Some(jmail_model::SpecialUse::Inbox));
    }

    // ── W15 R-W4#1：sync_op STORE 回放执行器（UID STORE FLAGS 真实上推）──────

    /// 正向链：set_message_flags 同构 sync_op 入队 → 同步回合收尾回放 →
    /// mock 收到 `UID STORE 1 (FLAGS.SILENT (\Seen))` + op 置 done。
    #[tokio::test]
    async fn w15_replay_pushes_uid_store_and_marks_done() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        // 入队 Flags op（payload 与 jmail-api set_message_flags 同构）
        let (inbox_id, uidvalidity) = {
            let store = db.lock().unwrap();
            let f = store
                .list_folders(account_id)
                .unwrap()
                .into_iter()
                .find(|f| f.remote_name == "INBOX")
                .unwrap();
            (f.id, f.uidvalidity)
        };
        let payload = serde_json::json!({
            "folder_id": inbox_id,
            "uid": 1,
            "uidvalidity": uidvalidity,
            "flags": jmail_model::msg_flags::SEEN,
        });
        db.lock().unwrap()
            .push_sync_op(account_id, Some(inbox_id), Some(1), jmail_model::SyncOpType::Flags, &payload.to_string())
            .unwrap();

        let outcome = engine.full_sync().await.expect("回放轮");
        assert_eq!(outcome.ops_done, 1, "回放成功 1 条");
        // 命令序列真实出现 UID STORE（绝对替换 + SEEN）
        let cmds = server.control.commands();
        let hit = cmds.iter().any(|c| c.contains("UID STORE 1 FLAGS.SILENT (\\Seen)"));
        assert!(hit, "必须有 UID STORE FLAGS 命令: {cmds:?}");
        // op 置 done（pending 队列清空 + 落库态核对）
        assert!(db.lock().unwrap().pending_sync_ops(account_id, 100).unwrap().is_empty());
        let state: String = db.lock().unwrap()
            .conn
            .query_row("SELECT state FROM sync_op WHERE account_id=?1", [account_id], |r| r.get(0))
            .unwrap();
        assert_eq!(state, "done");
    }

    /// 代变更不可寻址：uidvalidity 不匹配 → failed 不重试（零 STORE 命令）。
    #[tokio::test]
    async fn w15_replay_marks_failed_when_generation_changed() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        let inbox_id = db.lock().unwrap()
            .list_folders(account_id).unwrap()
            .into_iter().find(|f| f.remote_name == "INBOX").unwrap().id;
        // 旧代 999 → 目标不可寻址
        let payload = serde_json::json!({
            "folder_id": inbox_id, "uid": 1, "uidvalidity": 999,
            "flags": jmail_model::msg_flags::SEEN,
        });
        db.lock().unwrap()
            .push_sync_op(account_id, Some(inbox_id), Some(1), jmail_model::SyncOpType::Flags, &payload.to_string())
            .unwrap();

        let outcome = engine.full_sync().await.expect("回放轮");
        assert_eq!(outcome.ops_failed, 1, "代变更 → failed");
        assert_eq!(outcome.ops_done, 0);
        let cmds = server.control.commands();
        assert!(!cmds.iter().any(|c| c.contains("UID STORE")), "不可应用不得上推: {cmds:?}");
        let state: String = db.lock().unwrap()
            .conn
            .query_row("SELECT state FROM sync_op WHERE account_id=?1", [account_id], |r| r.get(0))
            .unwrap();
        assert_eq!(state, "failed");
    }

    /// 尝试预算耗尽（attempts≥5）→ 直接 failed，零网络动作。
    #[tokio::test]
    async fn w15_replay_marks_failed_when_attempts_exhausted() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        let inbox_id = db.lock().unwrap()
            .list_folders(account_id).unwrap()
            .into_iter().find(|f| f.remote_name == "INBOX").unwrap().id;
        let payload = serde_json::json!({
            "folder_id": inbox_id, "uid": 1, "uidvalidity": 4242,
            "flags": jmail_model::msg_flags::SEEN,
        });
        let op_id = db.lock().unwrap()
            .push_sync_op(account_id, Some(inbox_id), Some(1), jmail_model::SyncOpType::Flags, &payload.to_string())
            .unwrap();
        // 直接置 attempts=5（预算耗尽注入）
        {
            let store = db.lock().unwrap();
            store
                .update_sync_op_state(op_id, jmail_model::OpState::Pending, 5, None)
                .unwrap();
        }

        let outcome = engine.full_sync().await.expect("回放轮");
        assert_eq!(outcome.ops_failed, 1, "预算耗尽 → failed");
        let cmds = server.control.commands();
        assert!(!cmds.iter().any(|c| c.contains("UID STORE")), "预算耗尽不得上推: {cmds:?}");
        let state: String = db.lock().unwrap()
            .conn
            .query_row("SELECT state FROM sync_op WHERE account_id=?1", [account_id], |r| r.get(0))
            .unwrap();
        assert_eq!(state, "failed");
    }

    /// W21 R-20261204-069（P0）端到端：LIST 返回五默认夹 + 双归档 → full_sync
    /// 后五默认夹全部存活（remote_name/display/special_use/is_protected），
    /// 归档去重仍生效（双 archive 行归一）。QQ 真库同构形态。
    #[tokio::test]
    async fn r069w21_full_sync_keeps_default_folders_and_dedupes_archive() {
        use jmail_protocol::testmock::MiniImapConfig;
        let server = spawn_mini_imap(MiniImapConfig {
            list_lines: Some(vec![
                r#"* LIST (\HasNoChildren) "/" INBOX"#.into(),
                r#"* LIST (\Drafts) "/" "Drafts""#.into(),
                r#"* LIST (\Sent) "/" "Sent Messages""#.into(),
                r#"* LIST (\Trash) "/" "Deleted Messages""#.into(),
                r#"* LIST (\Junk) "/" "Junk""#.into(),
                r#"* LIST (\Archive) "/" "Archive""#.into(),
                r#"* LIST (\Archive \HasChildren) "/" "&UXZO1mWHTvZZOQ-/&kK5O9l9SaGM-""#.into(),
                r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-""#.into(),
            ]),
            ..MiniImapConfig::new("me@local.test", "pw", default_mock_messages())
        })
        .await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());

        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();

        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("full_sync");
        while rx.try_recv().is_ok() {}

        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        // R-20261216-004：INBOX 无 \Inbox 属性 → 名称精确回退识别为 Inbox，
        // display='收件箱'、special_use=Some("inbox")；其余四夹 mock 有标志 → 权威中文。
        // 断言以「行存在 + 绑定正确」为准。
        let defaults = [
            ("INBOX", "收件箱", Some("inbox")),
            ("Drafts", "草稿箱", Some("drafts")),
            ("Sent Messages", "已发送", Some("sent")),
            ("Deleted Messages", "已删除", Some("trash")),
            ("Junk", "垃圾邮件", Some("junk")),
        ];
        for (rn, dn, su) in &defaults {
            let f = folders
                .iter()
                .find(|f| &f.remote_name == rn)
                .unwrap_or_else(|| panic!("P0：默认夹 {rn} 在 full_sync 后消失"));
            assert_eq!(&f.display_name, dn, "{rn} display");
            assert_eq!(
                f.special_use.as_ref().map(|s| s.as_str()),
                *su,
                "{rn} special_use"
            );
        }
        // 归档去重生效：双 archive LIST 行 → 归一
        let arch: Vec<_> = folders.iter().filter(|f| f.special_use == Some(jmail_model::SpecialUse::Archive)).collect();
        assert_eq!(arch.len(), 1, "归档仅剩单行（去重生效）: {:?}", arch.iter().map(|f| &f.remote_name).collect::<Vec<_>>());
        // 其他文件夹（无标志）行在
        assert!(folders.iter().any(|f| f.remote_name == "&UXZO1mWHTvZZOQ-"));
    }

    // ── W35 R-20261204-103⑪ 追加：create_folder 深度序回放 + move/copy 意图回放 ──

    /// ①三层子夹回放顺序：父先子后（L1 → L1/L2 → L1/L2/L3 深度序）、全 Done、
    /// folder 行 is_synced 置位（收取轮 LIST 未刷出的窗口里标志也正确）。
    #[tokio::test]
    async fn w35_replay_create_folder_parent_before_child() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        // 本地先行三层夹（模拟 UI 离线建夹：folder 行 + create_folder 意图入队；
        // 入队顺序乱序注入 L3/L1/L2 → 深度排序必须仍然父先子后）
        let l1 = db.lock().unwrap().create_folder(account_id, "Other/L1", "L1", None).unwrap();
        let l2 = db.lock().unwrap().create_folder(account_id, "Other/L1/L2", "L2", Some(l1)).unwrap();
        let l3 = db.lock().unwrap().create_folder(account_id, "Other/L1/L2/L3", "L3", Some(l2)).unwrap();
        for (fid, rn) in [(l3, "Other/L1/L2/L3"), (l1, "Other/L1"), (l2, "Other/L1/L2")] {
            let payload = serde_json::json!({"op": "create_folder", "remote_name": rn, "folder_id": fid});
            db.lock().unwrap()
                .push_sync_op(account_id, None, None, jmail_model::SyncOpType::Append, &payload.to_string())
                .unwrap();
        }

        let outcome = engine.full_sync().await.expect("回放轮");
        assert_eq!(outcome.ops_done, 3, "三条 create 意图全部收敛");

        // CREATE 命令序列深度序：L1 位置 < L1/L2 < L1/L2/L3
        let cmds = server.control.commands();
        let pos = |rn: &str| {
            cmds.iter()
                .position(|c| c.contains(&format!("CREATE \"{rn}\"")))
                .unwrap_or_else(|| panic!("缺 CREATE {rn}: {cmds:?}"))
        };
        let (p1, p2, p3) = (pos("Other/L1"), pos("Other/L1/L2"), pos("Other/L1/L2/L3"));
        assert!(p1 < p2 && p2 < p3, "父先子后：{p1} {p2} {p3} in {cmds:?}");

        // op 全 Done + folder 行 is_synced=true（回放成功置位，不等收取轮）
        assert!(db.lock().unwrap().pending_sync_ops(account_id, 100).unwrap().is_empty());
        let store = db.lock().unwrap();
        for fid in [l1, l2, l3] {
            let f = store.get_folder(fid).unwrap().unwrap();
            assert!(f.is_synced, "folder {} 回放后应置 synced", f.remote_name);
        }
    }

    /// ②父夹失败子夹等待不丢：CREATE 失败注入 1 次 → 第一轮 L1 失败（留 pending
    /// 退避）且本轮终止（L2/L3 不撞网、attempts 不涨）；第二轮 L1 成功后子夹全部
    /// 跟进收敛。断言含「误判幂等修复」：失败文案含 "not exist" 不再假标 Done。
    #[tokio::test]
    async fn w35_replay_create_folder_parent_fail_child_waits() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", default_mock_messages());
        cfg.create_fail_budget = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        let l1 = db.lock().unwrap().create_folder(account_id, "Other/L1", "L1", None).unwrap();
        let l2 = db.lock().unwrap().create_folder(account_id, "Other/L1/L2", "L2", Some(l1)).unwrap();
        for (fid, rn) in [(l1, "Other/L1"), (l2, "Other/L1/L2")] {
            let payload = serde_json::json!({"op": "create_folder", "remote_name": rn, "folder_id": fid});
            db.lock().unwrap()
                .push_sync_op(account_id, None, None, jmail_model::SyncOpType::Append, &payload.to_string())
                .unwrap();
        }

        // 第一轮：L1 CREATE 撞注入失败 → 不误判幂等（"not exist" ≠ "already exists"）
        let out1 = engine.full_sync().await.expect("第一轮");
        assert_eq!(out1.ops_done, 0, "失败文案含 not exist 不得误判幂等成功");
        assert_eq!(out1.ops_retried, 1, "L1 留 pending 退避");
        let cmds1 = server.control.commands();
        let creates1 = cmds1.iter().filter(|c| c.to_ascii_uppercase().contains("CREATE \"")).count();
        assert_eq!(creates1, 1, "父失败即终止本轮：子夹不得撞网（CREATE 仅 1 次）: {cmds1:?}");
        // L2 的 attempts 不得被消耗（父失败子等待）
        let l2_attempts: i64 = {
            let store = db.lock().unwrap();
            store.conn.query_row(
                "SELECT attempts FROM sync_op WHERE payload_json LIKE '%Other/L1/L2%'",
                [],
                |r| r.get(0),
            ).unwrap()
        };
        assert_eq!(l2_attempts, 0, "子夹 attempts 不涨（等待父）");

        // 第二轮：注入预算耗尽 → L1 成功 → L2 跟进收敛
        let out2 = engine.full_sync().await.expect("第二轮");
        assert_eq!(out2.ops_done, 2, "父成功后子夹跟进");
        assert!(db.lock().unwrap().pending_sync_ops(account_id, 100).unwrap().is_empty());
        let store = db.lock().unwrap();
        for fid in [l1, l2] {
            let f = store.get_folder(fid).unwrap().unwrap();
            assert!(f.is_synced, "{} 应置 synced", f.remote_name);
        }
    }

    /// ③move 意图回放补偿：目标夹 create 意图 + move 意图同队列 → 回放先建夹
    /// 后 UID COPY（COPYUID 真实 uid 回写本地行）→ 源夹 \Deleted + CLOSE 收尾。
    #[tokio::test]
    async fn w35_replay_move_message_after_target_created() {
        let server = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw", default_mock_messages())).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx.clone());
        engine.full_sync().await.expect("首同步");

        let (inbox_id, msg_row) = {
            let store = db.lock().unwrap();
            let inbox = store.list_folders(account_id).unwrap().into_iter()
                .find(|f| f.remote_name == "INBOX").unwrap();
            let m = store.list_messages(inbox.id, 0, 1).unwrap().into_iter().next().unwrap();
            (inbox.id, m.id)
        };
        // 本地先行：目标夹行（未同步）+ create 意图 + move 意图
        let target = db.lock().unwrap().create_folder(account_id, "Other/L1", "L1", None).unwrap();
        let create_payload = serde_json::json!({"op": "create_folder", "remote_name": "Other/L1", "folder_id": target});
        let move_payload = serde_json::json!({
            "op": "move_message",
            "message_id": msg_row,
            "target_folder_id": target,
            "source_remote": "INBOX",
            "target_remote": "Other/L1",
            "uid": 1,
        });
        {
            let store = db.lock().unwrap();
            store.push_sync_op(account_id, None, None, jmail_model::SyncOpType::Append, &create_payload.to_string()).unwrap();
            store.push_sync_op(account_id, Some(target), Some(msg_row), jmail_model::SyncOpType::Move, &move_payload.to_string()).unwrap();
        }

        let outcome = engine.full_sync().await.expect("回放轮");
        assert_eq!(outcome.ops_done, 2, "create + move 意图全部收敛");
        let cmds = server.control.commands();
        let p_create = cmds.iter().position(|c| c.contains("CREATE \"Other/L1\"")).expect("CREATE 目标夹");
        let p_copy = cmds.iter().position(|c| c.contains("UID COPY 1")).expect("UID COPY 源→目标");
        assert!(p_create < p_copy, "先建目标夹后 COPY: {cmds:?}");
        assert!(cmds.iter().any(|c| c.contains("+FLAGS.SILENT (\\Deleted)")), "move 收尾源夹 \\Deleted: {cmds:?}");
        assert!(cmds.iter().any(|c| c.to_ascii_uppercase().contains(" CLOSE")), "move 收尾 CLOSE: {cmds:?}");
        // 本地行已迁移 + COPYUID 真实 uid 回写（mock dst = 4242*1000+3 = 4242003）
        {
            let store = db.lock().unwrap();
            let m = store.get_message(msg_row).unwrap().unwrap();
            assert_eq!(m.folder_id, target, "本地行已迁入目标夹");
            assert_eq!(m.uid, 4242003, "COPYUID 真实 uid 回写: uid={}", m.uid);
            let _ = inbox_id;
        }
        assert!(db.lock().unwrap().pending_sync_ops(account_id, 100).unwrap().is_empty());
    }

    /// R-20261216-004：两阶段同步 + 单夹 SELECT 断线隔离。
    /// LIST 10 夹；Sent Messages 的每次 SELECT 直接断开（故障注入）。断言：
    /// 10 条文件夹已全部落库（阶段一）；自动重试一次仍失败后其余 9 夹继续同步完成
    /// （is_synced=true），失败夹仅自身未同步可重试；full_sync 返回 Ok（部分成功，
    /// folders_failed=1），Failed 事件含失败夹与失败数。
    #[tokio::test]
    async fn r004_full_sync_two_phase_survives_select_disconnect() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", default_mock_messages());
        cfg.list_lines = Some(vec![
            r#"* LIST (\HasNoChildren) "/" "INBOX""#.into(),
            r#"* LIST (\HasNoChildren) "/" "INBOX.npm""#.into(),
            r#"* LIST (\HasNoChildren) "/" "INBOX.GitHub""#.into(),
            r#"* LIST (\HasNoChildren) "/" "INBOX.&kBp35Q-""#.into(),
            r#"* LIST (\HasNoChildren) "/" "INBOX.&YqWIaA-""#.into(),
            r#"* LIST (\Sent) "/" "Sent Messages""#.into(),
            r#"* LIST (\Drafts) "/" "Drafts""#.into(),
            r#"* LIST (\Trash) "/" "Deleted Messages""#.into(),
            r#"* LIST (\Junk) "/" "Junk""#.into(),
            r#"* LIST (\Archive) "/" "Archive""#.into(),
        ]);
        cfg.select_drop
            .lock()
            .expect("select drop lock")
            .insert("Sent Messages".into());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(),
            server.addr.port(),
            Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        // P0（0.8.21）：单夹 SELECT 断线不再拖垮整轮——自动重试一次仍失败后
        // 继续其余 9 夹，full_sync 返回 Ok（部分成功），失败夹计入 folders_failed。
        let outcome = engine
            .full_sync()
            .await
            .expect("单夹 SELECT 断线 → 部分成功 Ok（其余 9 夹已同步）");
        assert_eq!(outcome.folders_failed, 1, "1 个夹失败计入 folders_failed");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        assert_eq!(
            folders.len(),
            10,
            "阶段一已落全量 10 夹: {:?}",
            folders.iter().map(|f| &f.remote_name).collect::<Vec<_>>()
        );
        assert_eq!(
            folders
                .iter()
                .filter(|f| f.special_use == Some(jmail_model::SpecialUse::Inbox))
                .count(),
            1,
            "INBOX 无属性按名称回退为标准夹；INBOX.* 不计入"
        );
        let failed = folders
            .iter()
            .find(|f| f.remote_name == "Sent Messages")
            .expect("Sent Messages 行已落库");
        assert!(!failed.is_synced, "故障夹本轮未完成、可重试");
        let synced = folders.iter().filter(|f| f.is_synced).count();
        assert_eq!(
            synced, 9,
            "其余 9 夹（含失败夹之后的 Drafts/Trash/Junk/Archive）继续完成"
        );

        // 重连确有发生：LOGIN 至少两次（初始 + 重连）；失败夹之后的夹被 SELECT
        let cmds = server.control.commands();
        let logins = cmds
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" LOGIN "))
            .count();
        assert!(logins >= 2, "单夹失败后用 creds 重连，LOGIN 次数={logins}");
        let selects: Vec<_> = cmds
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" SELECT "))
            .collect();
        for after in ["Drafts", "Deleted Messages", "Junk", "Archive"] {
            assert!(
                selects.iter().any(|c| c.contains(after)),
                "重连后继续 {after}: {selects:?}"
            );
        }
        // 事件流出现 Failed（含失败夹名）
        let mut failed_events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if ev.kind == crate::engine::SyncEventKind::Failed {
                failed_events.push(ev.detail);
            }
        }
        assert!(
            failed_events.iter().any(|d| d.contains("Sent Messages")),
            "Failed 事件含失败夹: {failed_events:?}"
        );
        assert!(
            failed_events.iter().any(|d| d.contains("1 个文件夹同步失败")),
            "汇总 Failed 事件含失败数: {failed_events:?}"
        );
    }

    /// R-20261216：6xm 形态（delimiter = "."）层级文件夹端到端：
    /// INBOX.* 挂收件箱、深度递归虚拟容器、同名异父、Noselect/Noinferiors、
    /// display 叶名与 wire 全名分离。
    #[tokio::test]
    async fn r20261216_dot_delimiter_hierarchy_6xm_fixture() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
        cfg.list_lines = Some(vec![
            "* LIST (\\HasNoChildren) \".\" INBOX",
            "* LIST (\\HasNoChildren) \".\" Sent",
            "* LIST (\\HasNoChildren) \".\" \"INBOX.GitHub\"",
            "* LIST (\\HasNoChildren) \".\" \"INBOX.npm\"",
            "* LIST (\\HasNoChildren) \".\" \"INBOX.&kBp35Q-\"",
            "* LIST (\\HasNoChildren) \".\" \"INBOX.a.b.c\"",
            "* LIST (\\HasNoChildren) \".\" \"Other.222.333\"",
            "* LIST (\\HasNoChildren) \".\" \"Alpha.Shared\"",
            "* LIST (\\HasNoChildren) \".\" \"Beta.Shared\"",
            "* LIST (\\HasNoChildren) \".\" \"INBOX.Trash\"",
            "* LIST (\\HasNoChildren) \".\" \"ArchiveRoot.Leaf\"",
            "* LIST (\\Noselect \\HasChildren) \".\" \"ArchiveRoot\"",
            "* LIST (\\Noinferiors) \".\" \"NoKids\"",
        ].into_iter().map(str::to_string).collect());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(), server.addr.port(), Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("dot delimiter full_sync");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        let by = |rn: &str| folders.iter().find(|f| f.remote_name == rn).unwrap_or_else(|| panic!("缺 {rn}"));
        let inbox = by("INBOX");
        assert_eq!(inbox.display_name, "收件箱");
        assert!(inbox.parent_id.is_none());
        assert_eq!(inbox.delimiter.as_deref(), Some("."));

        let github = by("INBOX.GitHub");
        assert_eq!(github.display_name, "GitHub", "普通夹只显叶名");
        assert_eq!(github.remote_name, "INBOX.GitHub", "协议操作名保留 wire 全名");
        assert_eq!(github.parent_id, Some(inbox.id));
        assert_eq!(github.special_use, None, "INBOX.* 不因叶名/前缀升级特殊夹");
        let npm = by("INBOX.npm");
        assert_eq!(npm.display_name, "npm");
        assert_eq!(npm.parent_id, Some(inbox.id));
        let decoded = by("INBOX.&kBp35Q-");
        assert_eq!(decoded.display_name, "通知", "末段 mUTF-7 解码显示");
        assert_eq!(decoded.remote_name, "INBOX.&kBp35Q-");
        assert_eq!(decoded.parent_id, Some(inbox.id));
        let trash_child = by("INBOX.Trash");
        assert_eq!(trash_child.special_use, None, "INBOX.Trash 仍是普通子夹");
        assert_eq!(trash_child.parent_id, Some(inbox.id));

        // 多级缺失父：INBOX.a / INBOX.a.b 补虚拟容器，递归挂到 INBOX
        let a = by("INBOX.a");
        let ab = by("INBOX.a.b");
        let abc = by("INBOX.a.b.c");
        assert_eq!(a.parent_id, Some(inbox.id));
        assert_eq!(ab.parent_id, Some(a.id));
        assert_eq!(abc.parent_id, Some(ab.id));
        assert!(!a.is_selectable && !ab.is_selectable, "虚拟父仅作容器");
        assert_eq!(abc.display_name, "c");
        assert_eq!(abc.delimiter.as_deref(), Some("."));

        // 其他前缀深度：Other.222.333 同样挂父（不因前缀非 INBOX 平铺）
        let other = by("Other");
        let other222 = by("Other.222");
        let other333 = by("Other.222.333");
        assert_eq!(other222.parent_id, Some(other.id));
        assert_eq!(other333.parent_id, Some(other222.id));
        assert_eq!(other333.display_name, "333");
        assert!(!other.is_selectable && !other222.is_selectable);

        // 同名异父：两条 leaf=Shared 各自保留，父不同
        let alpha_sh = by("Alpha.Shared");
        let beta_sh = by("Beta.Shared");
        assert_ne!(alpha_sh.id, beta_sh.id);
        assert_eq!(alpha_sh.display_name, "Shared");
        assert_eq!(beta_sh.display_name, "Shared");
        assert_eq!(alpha_sh.parent_id, Some(by("Alpha").id));
        assert_eq!(beta_sh.parent_id, Some(by("Beta").id));
        assert_ne!(alpha_sh.parent_id, beta_sh.parent_id);

        // Noselect 容器 + 子夹；Noinferiors 仅标志
        let noselect = by("ArchiveRoot");
        assert!(!noselect.is_selectable);
        assert!(!noselect.is_synced, "Noselect 不抓取");
        assert_eq!(noselect.display_name, "ArchiveRoot");
        assert_eq!(by("ArchiveRoot.Leaf").parent_id, Some(noselect.id));
        let nokids = by("NoKids");
        assert!(nokids.is_selectable && nokids.is_noinferiors);

        // 服务器命令：Noselect / 虚拟容器不得被 SELECT
        let selects: Vec<String> = server.control.commands()
            .into_iter()
            .filter(|c| c.to_ascii_uppercase().contains(" SELECT "))
            .collect();
        let quoted = |n: &str| format!("\"{n}\"");
        for n in ["ArchiveRoot", "INBOX.a", "INBOX.a.b", "Other", "Other.222", "Alpha", "Beta"] {
            assert!(
                !selects.iter().any(|c| c.contains(&quoted(n))),
                "不可选节点 {n} 被 SELECT: {selects:?}"
            );
        }
        assert!(selects.iter().any(|c| c.contains(&quoted("INBOX.GitHub"))));
    }

    /// R-20261216：7xm 形态（delimiter = "/"）其他文件夹层级与 Noselect 容器。
    #[tokio::test]
    async fn r20261216_slash_delimiter_other_folder_hierarchy() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
        cfg.list_lines = Some(vec![
            "* LIST (\\HasNoChildren) \"/\" INBOX",
            "* LIST (\\HasChildren \\Noselect) \"/\" \"&UXZO1mWHTvZZOQ-\"",
            "* LIST (\\HasNoChildren) \"/\" \"&UXZO1mWHTvZZOQ-/&dtFjpw-\"",
            "* LIST (\\HasNoChildren) \"/\" \"&UXZO1mWHTvZZOQ-/222\"",
        ].into_iter().map(str::to_string).collect());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(), server.addr.port(), Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("slash delimiter full_sync");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        let parent = folders.iter().find(|f| f.remote_name == "&UXZO1mWHTvZZOQ-").unwrap();
        assert_eq!(parent.delimiter.as_deref(), Some("/"));
        assert!(!parent.is_selectable, "Noselect 容器");
        let note = folders.iter().find(|f| f.remote_name == "&UXZO1mWHTvZZOQ-/&dtFjpw-").unwrap();
        assert_eq!(note.display_name, "监控", "RFC 3501 mUTF-7 解码叶名");
        assert_eq!(note.parent_id, Some(parent.id));
        let two = folders.iter().find(|f| f.remote_name == "&UXZO1mWHTvZZOQ-/222").unwrap();
        assert_eq!(two.display_name, "222");
        assert_eq!(two.parent_id, Some(parent.id));
        assert!(folders.iter().all(|f| f.parent_id != Some(0)));
    }

    /// R-20261216：NIL 分隔符账号无层级——点号留在显示名里，全部为根夹。
    #[tokio::test]
    async fn r20261216_nil_delimiter_is_flat() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
        cfg.list_lines = Some(vec![
            "* LIST (\\HasNoChildren) NIL \"Flat\"",
            "* LIST (\\HasNoChildren) NIL \"Flat.Child\"",
        ].into_iter().map(str::to_string).collect());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(), server.addr.port(), Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("nil delimiter full_sync");
        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        for rn in ["Flat", "Flat.Child"] {
            let f = folders.iter().find(|f| f.remote_name == rn).unwrap();
            assert!(f.parent_id.is_none(), "NIL 分隔符全部根夹: {rn}");
            assert_eq!(f.delimiter, None);
            assert_eq!(f.display_name, rn);
        }
    }

    /// R-20261218：QQ 真实 LIST 形态（根夹「其他文件夹」\NoSelect\HasChildren +
    /// 子夹 wire 名「&UXZO...-/&T911WQ-」等，delimiter="/"）→ 根作父、子显叶名、
    /// 根不重复（无虚拟容器行）、remote_name 全路径原样保留。
    const QQ_LIST_LINES: [&str; 11] = [
        r#"* LIST (\HasNoChildren) "/" INBOX"#,
        r#"* LIST (\Drafts) "/" "Drafts""#,
        r#"* LIST (\Sent) "/" "Sent Messages""#,
        r#"* LIST (\Trash) "/" "Deleted Messages""#,
        r#"* LIST (\Junk) "/" "Junk""#,
        r#"* LIST (\NoSelect \HasChildren) "/" "&UXZO1mWHTvZZOQ-""#,
        r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-/&T911WQ-""#,
        r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-/QQ&kK5O9ouilgU-""#,
        r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-""#,
        r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-/&dtFjpw-""#,
        r#"* LIST (\HasNoChildren) "/" "&UXZO1mWHTvZZOQ-/oksmtp@yeah.net""#,
    ];

    #[tokio::test]
    async fn r20261218_qq_other_folder_root_hierarchy_leaf_names() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
        cfg.list_lines = Some(QQ_LIST_LINES.iter().map(|s| s.to_string()).collect());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(), server.addr.port(), Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("QQ full_sync");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        let root = folders.iter().find(|f| f.remote_name == "&UXZO1mWHTvZZOQ-").unwrap();
        assert_eq!(root.display_name, "其他文件夹");
        assert_eq!(root.parent_id, None, "根「其他文件夹」是顶层父节点");
        assert_eq!(root.delimiter.as_deref(), Some("/"));
        assert!(!root.is_selectable, "\\NoSelect 根仅作容器");
        assert_eq!(root.special_use, None);
        // 真实 QQ 子夹 → 叶名 + 挂根，绝不显示全路径
        for (rn, leaf) in [
            ("&UXZO1mWHTvZZOQ-/&T911WQ-", "保留"),
            ("&UXZO1mWHTvZZOQ-/QQ&kK5O9ouilgU-", "QQ邮件订阅"),
            ("&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "短信通知"),
            ("&UXZO1mWHTvZZOQ-/&dtFjpw-", "监控"),
            ("&UXZO1mWHTvZZOQ-/oksmtp@yeah.net", "oksmtp@yeah.net"),
        ] {
            let f = folders.iter().find(|f| f.remote_name == rn).unwrap();
            assert_eq!(f.display_name, leaf, "{rn} 叶名");
            assert!(!f.display_name.contains('/'), "{rn} 不得带全路径");
            assert_eq!(f.parent_id, Some(root.id), "{rn} 挂根");
            assert_eq!(f.delimiter.as_deref(), Some("/"));
            assert_eq!(f.special_use, None);
        }
        // 不产生额外虚拟「其他文件夹」行（根只有一条）
        assert_eq!(
            folders.iter().filter(|f| f.display_name == "其他文件夹").count(),
            1,
            "根不重复、无虚拟容器叠层"
        );
        // 侧栏计数口径：非 special 夹 = 根 + 5 子夹
        assert_eq!(folders.iter().filter(|f| f.special_use.is_none()).count(), 6);
    }

    /// R-20261218：旧库（0.8.13 前）QQ 行全路径 display_name + NULL delimiter /
    /// parent —— 下一轮 full_sync 的 upsert 刷新为叶名并补父链（升级修复路径）。
    #[tokio::test]
    async fn r20261218_qq_legacy_fullpath_rows_refresh_on_sync() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![]);
        cfg.list_lines = Some(QQ_LIST_LINES.iter().map(|s| s.to_string()).collect());
        let server = spawn_mini_imap(cfg).await;
        let store = Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap();
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(store));
        let account_id = account_in(&db.lock().unwrap());
        {
            let s = db.lock().unwrap();
            s.upsert_folder(account_id, "&UXZO1mWHTvZZOQ-", "其他文件夹", None, 0).unwrap();
            s.upsert_folder(account_id, "&UXZO1mWHTvZZOQ-/&T911WQ-", "其他文件夹/保留", None, 1).unwrap();
            s.upsert_folder(account_id, "&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "其他文件夹/短信通知", None, 2).unwrap();
        }
        let mut client = ImapClient::new(ImapConfig::new(
            server.addr.ip().to_string(), server.addr.port(), Security::None,
        ));
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel::<SyncEvent>();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds { username: "me@local.test".into(), secret: "pw".into(), xoauth2: false });
        engine.full_sync().await.expect("QQ legacy upgrade full_sync");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        let root = folders.iter().find(|f| f.remote_name == "&UXZO1mWHTvZZOQ-").unwrap();
        for (rn, leaf) in [
            ("&UXZO1mWHTvZZOQ-/&T911WQ-", "保留"),
            ("&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-", "短信通知"),
        ] {
            let f = folders.iter().find(|f| f.remote_name == rn).unwrap();
            assert_eq!(f.display_name, leaf, "旧全路径行同步后刷新叶名 {rn}");
            assert_eq!(f.parent_id, Some(root.id), "旧行补父链 {rn}");
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// P0（0.8.21）：文件夹部分失败不拖垮账户 + 自动重试一次 + 慢速大 literal 端到端。
// 事故：CTO@trae.email 添加账号时 Sent/Drafts 两夹大邮件 literal 3s 超时，
// full_sync 汇总 Err → 门面 sync_account 失败 → UI 显示「添加账号失败」。
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod p0_partial_folder_tests {
    use crate::engine::{LoginCreds, SyncEngine, SyncEventKind};
    use jmail_model::{new_ulid, AuthType, Provider, Security};
    use jmail_protocol::imap::{ImapClient, ImapConfig};
    use jmail_protocol::testmock::{spawn_mini_imap, LiteralFault, MiniImapConfig, MockMessage};
    use jmail_protocol::MailProvider;
    use jmail_store::{NewAccountInput, Store};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::mpsc;

    fn account_in(store: &Store) -> i64 {
        store
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("insert account")
    }

    fn two_folder_list() -> Vec<String> {
        vec![
            r#"* LIST (\HasNoChildren) "/" "INBOX""#.into(),
            r#"* LIST (\Sent) "/" "Sent""#.into(),
        ]
    }

    fn open_client(addr: &std::net::SocketAddr) -> ImapClient {
        ImapClient::new(ImapConfig::new(addr.ip().to_string(), addr.port(), Security::None))
    }

    /// 一次性 SELECT 断线：失败 → 重连 → 自动重试一次 → 成功；folders_failed=0、全夹同步。
    #[tokio::test]
    async fn transient_folder_failure_retries_once_and_succeeds() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![])
            .with_folder_messages(
                "INBOX",
                vec![MockMessage::new(1, "收件箱", "a@x.test", "me@local.test", "收件箱正文")],
            )
            .with_folder_messages(
                "Sent",
                vec![MockMessage::new(1, "已发送", "a@x.test", "me@local.test", "已发送正文")],
            )
            .with_select_drop_once("Sent");
        cfg.list_lines = Some(two_folder_list());
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = open_client(&server.addr);
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        let outcome = engine.full_sync().await.expect("一次性断线自动重试后成功");
        assert_eq!(outcome.folders_failed, 0, "重试成功不计失败夹");
        assert_eq!(outcome.pulled_new, 2, "两夹各 1 封都拉回");
        {
            let store = db.lock().unwrap();
            let folders = store.list_folders(account_id).unwrap();
            assert!(folders.iter().all(|f| f.is_synced), "全部夹同步完成: {folders:?}");
        }
        let mut details = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            details.push(format!("{:?} {}", ev.kind, ev.detail));
        }
        let all = details.join("\n");
        assert!(all.contains("自动重试一次"), "事件应记录自动重试: {all}");
        let cmds = server.control.commands();
        let logins = cmds
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains(" LOGIN "))
            .count();
        assert!(logins >= 2, "失败后用 creds 重连，LOGIN 次数={logins}");
    }

    /// 持续失败夹：full_sync 返回 Ok（部分成功，folders_failed=1）；失败夹
    /// is_synced=false 且仍在文件夹列表（可见/可重试）；故障恢复后下一轮补齐。
    #[tokio::test]
    async fn persistent_folder_failure_returns_ok_then_next_sync_completes_after_recovery() {
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![])
            .with_folder_messages(
                "INBOX",
                vec![MockMessage::new(1, "收件箱", "a@x.test", "me@local.test", "收件箱正文")],
            )
            .with_folder_messages(
                "Sent",
                vec![MockMessage::new(1, "已发送", "a@x.test", "me@local.test", "已发送正文")],
            );
        cfg.list_lines = Some(two_folder_list());
        let sent_drop = cfg.select_drop.clone();
        sent_drop.lock().unwrap().insert("Sent".into());
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = open_client(&server.addr);
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        let outcome = engine
            .full_sync()
            .await
            .expect("单夹失败不拖垮整账户：部分成功返回 Ok");
        assert_eq!(outcome.folders_failed, 1, "Sent 失败计入 folders_failed");
        assert_eq!(outcome.pulled_new, 1, "INBOX 已拉新");
        {
            let store = db.lock().unwrap();
            let folders = store.list_folders(account_id).unwrap();
            let sent = folders.iter().find(|f| f.remote_name == "Sent").expect("失败夹仍可见");
            let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
            assert!(!sent.is_synced, "失败夹标记未同步（可见、可重试）");
            assert!(inbox.is_synced, "成功夹正常完成");
        }
        let mut kinds = Vec::new();
        let mut failed = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            kinds.push(format!("{:?}", ev.kind));
            if ev.kind == SyncEventKind::Failed {
                failed.push(ev.detail);
            }
        }
        assert!(kinds.iter().any(|k| k == "Completed"), "部分失败也有 Completed: {kinds:?}");
        assert!(failed.iter().any(|d| d.contains("Sent")), "失败夹事件可见: {failed:?}");

        // 故障恢复 → 下一轮 full_sync 重试失败夹并补齐。
        sent_drop.lock().unwrap().remove("Sent");
        let second = engine.full_sync().await.expect("恢复后下一轮同步成功");
        assert_eq!(second.folders_failed, 0, "恢复后无失败夹");
        assert_eq!(second.pulled_new, 1, "补齐 Sent 的 1 封");
        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let sent = folders.iter().find(|f| f.remote_name == "Sent").unwrap();
        assert!(sent.is_synced, "失败夹重试后完成");
        let msgs = store.list_messages(sent.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 1, "Sent 邮件落库");
    }

    /// 端到端：Sent 夹 28,962,727 字节大邮件慢速分块（总耗时 >3s）→ 同步成功、
    /// 正文完整入库、folders_failed=0（旧实现整段 3s 超时 → 失败 → 添加账号失败）。
    #[tokio::test]
    async fn slow_large_literal_in_sent_folder_syncs_end_to_end() {
        const BIG: usize = 28_962_727;
        let mut body = String::with_capacity(BIG + 16);
        while body.len() < BIG {
            body.push_str("0123456789abcdef");
        }
        body.truncate(BIG);
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![])
            .with_folder_messages(
                "INBOX",
                vec![MockMessage::new(1, "收件箱", "a@x.test", "me@local.test", "收件箱正文")],
            )
            .with_folder_messages(
                "Sent",
                vec![MockMessage::new(1, "大附件已发送", "a@x.test", "me@local.test", &body)],
            )
            .with_literal_fault(
                "Sent",
                1,
                LiteralFault::slow(1024 * 1024, Duration::from_millis(150)),
            );
        cfg.list_lines = Some(two_folder_list());
        let server = spawn_mini_imap(cfg).await;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = account_in(&db.lock().unwrap());
        let mut client = open_client(&server.addr);
        client.connect().await.unwrap();
        client.login("me@local.test", "pw").await.unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut engine = SyncEngine::new(&mut client, db.clone(), account_id, tx);
        engine.creds = Some(LoginCreds {
            username: "me@local.test".into(),
            secret: "pw".into(),
            xoauth2: false,
        });

        let started = std::time::Instant::now();
        let outcome = engine
            .full_sync()
            .await
            .expect("28.9MB 慢速大 literal 必须同步成功（旧 3s 整段超时会失败）");
        let elapsed = started.elapsed();
        assert_eq!(outcome.folders_failed, 0, "无失败夹");
        assert_eq!(outcome.pulled_new, 2, "INBOX + Sent 各 1 封");
        assert!(elapsed > Duration::from_secs(3), "必须跨过旧 3s 窗口: {elapsed:?}");
        let store = db.lock().unwrap();
        let folders = store.list_folders(account_id).unwrap();
        let sent = folders.iter().find(|f| f.remote_name == "Sent").unwrap();
        assert!(sent.is_synced, "Sent 同步完成");
        let msgs = store.list_messages(sent.id, 0, 10).unwrap();
        assert_eq!(msgs.len(), 1);
        let detail = store.get_message(msgs[0].id).unwrap().unwrap();
        assert_eq!(detail.body_text.len(), BIG, "28.9MB 正文完整入库");
    }
}

#[cfg(test)]
mod p0_cancel_tests {
    use crate::engine::{LoginCreds, SyncEngine};
    use jmail_model::{new_ulid, AuthType, Provider, Security};
    use jmail_protocol::imap::{ImapClient, ImapConfig};
    use jmail_protocol::testmock::{spawn_mini_imap, LiteralFault, MiniImapConfig, MockMessage};
    use jmail_protocol::MailProvider;
    use jmail_store::{NewAccountInput, Store};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::mpsc;

    /// 取消及时中断大 literal 读取：INBOX 先完成；Sent 的 28.9MB 慢速 literal
    /// （1MiB/300ms，完整需 ~8.4s）读取 600ms 后置取消旗标 → full_sync 在
    /// ≤2s 内返回 Ok，发 Cancelled 事件，连接已丢弃（无残留半读状态），
    /// 被取消夹 is_synced=false（下一轮可重试）。
    #[tokio::test(flavor = "multi_thread")]
    async fn cancel_during_slow_literal_interrupts_promptly_without_residual_state() {
        const BIG: usize = 28_962_727;
        let mut body = String::with_capacity(BIG + 16);
        while body.len() < BIG {
            body.push_str("0123456789abcdef");
        }
        body.truncate(BIG);
        let mut cfg = MiniImapConfig::new("me@local.test", "pw", vec![])
            .with_folder_messages(
                "INBOX",
                vec![MockMessage::new(1, "收件箱", "a@x.test", "me@local.test", "收件箱正文")],
            )
            .with_folder_messages(
                "Sent",
                vec![MockMessage::new(1, "大附件", "a@x.test", "me@local.test", &body)],
            )
            .with_literal_fault(
                "Sent",
                1,
                LiteralFault::slow(1024 * 1024, Duration::from_millis(300)),
            );
        cfg.list_lines = Some(vec![
            r#"* LIST (\HasNoChildren) "/" "INBOX""#.into(),
            r#"* LIST (\Sent) "/" "Sent""#.into(),
        ]);
        let server = spawn_mini_imap(cfg).await;
        let addr = server.addr;
        let db: Arc<Mutex<Store>> = Arc::new(Mutex::new(
            Store::open_memory(&jmail_store::generate_db_key_hex()).unwrap(),
        ));
        let account_id = db
            .lock()
            .unwrap()
            .insert_account(&NewAccountInput {
                uuid: new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "me@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:me".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let flag_setter = flag.clone();
        let db_task = db.clone();
        let handle = tokio::spawn(async move {
            let mut client = ImapClient::new(ImapConfig::new(
                addr.ip().to_string(),
                addr.port(),
                Security::None,
            ));
            client.connect().await.unwrap();
            client.login("me@local.test", "pw").await.unwrap();
            let (tx, mut rx) = mpsc::unbounded_channel();
            let mut engine = SyncEngine::new(&mut client, db_task, account_id, tx);
            engine.creds = Some(LoginCreds {
                username: "me@local.test".into(),
                secret: "pw".into(),
                xoauth2: false,
            });
            engine.cancel = Some(flag);
            let outcome = engine.full_sync().await;
            let mut details = Vec::new();
            while let Ok(ev) = rx.try_recv() {
                details.push(format!("{:?} {}", ev.kind, ev.detail));
            }
            (outcome, details, client.selected.clone())
        });

        tokio::time::sleep(Duration::from_millis(600)).await;
        let t0 = std::time::Instant::now();
        flag_setter.store(true, Ordering::Relaxed);
        let (outcome, details, selected) = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("取消后 full_sync 必须及时返回（≤5s）")
            .unwrap();
        let after = t0.elapsed();
        let outcome = outcome.expect("取消返回 Ok(outcome)");
        assert_eq!(outcome.folders_failed, 0, "取消不当失败夹");
        assert!(
            after < Duration::from_secs(2),
            "取消后应 ≤1 chunk 中断（非等完 28.9MB）: {after:?}"
        );
        assert!(
            details.iter().any(|d| d.contains("Cancelled")),
            "须发 Cancelled 事件: {details:?}"
        );
        assert!(selected.is_none(), "取消后连接已丢弃（无残留半读状态）");

        let folders = db.lock().unwrap().list_folders(account_id).unwrap();
        assert!(
            folders.iter().find(|f| f.remote_name == "INBOX").unwrap().is_synced,
            "取消前已完成的 INBOX 保持同步"
        );
        assert!(
            !folders.iter().find(|f| f.remote_name == "Sent").unwrap().is_synced,
            "被取消的 Sent 未标记完成（下一轮可重试）"
        );
    }
}
