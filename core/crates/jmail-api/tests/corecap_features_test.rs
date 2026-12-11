//! core-cap 功能集成测试（12 项门面能力补齐）：
//! IDLE / 按需正文 / 备份恢复 / EML+MBOX 导出 / 标签 / snooze / 冲突出口 /
//! 身份签名 / 定时发送 / 搜索字段语法 / 反钓鱼风险位。
//!
//! 全部走真实 DB（SQLCipher + 迁移链）+ 真实门面；网络侧只用仓库既有迷你 IMAP
//! fixture（不连真实邮箱）。

use jmail_api::*;
use jmail_model::{AuthType, FetchState, OpState, Provider, Security, SpecialUse, SyncOpType};
use jmail_store::{NewAccountInput, NewMessage, Store};
use std::sync::{Arc, Mutex};

// ── fixture ────────────────────────────────────────────────────────────────

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_corecap_{}_{}", tag, std::process::id()));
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

/// Store 句柄（测试专用：泄漏 Arc 换取 `'static` 引用，避免 `x().lock()` 的
/// 临时值生命周期问题；测试进程短命，泄漏无实际影响）。
fn store_of(core: &JmailCore) -> &'static Mutex<Store> {
    Box::leak(Box::new(core.db()))
}

/// 建账号（走真实门面 add_account：凭据进 keystore → imap_params/smtp_params 可用；
/// 不触网）+ INBOX 文件夹。
async fn seed_account(core: &JmailCore, email: &str, imap_port: i64) -> i64 {
    let id = core
        .add_account(
            AccountConfig {
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: email.into(),
                display_name: Some("测试账号".into()),
                color: None,
                imap_host: Some("127.0.0.1".into()),
                imap_port: Some(imap_port),
                imap_security: Some(Security::None),
                smtp_host: Some("127.0.0.1".into()),
                smtp_port: Some(imap_port),
                smtp_security: Some(Security::None),
                pop3_host: None,
                pop3_port: None,
                pop3_security: None,
                sync_window_days: 90,
            },
            "pw-test".into(),
        )
        .await
        .expect("add_account");
    {
        let db = store_of(core);
        let g = db.lock().unwrap();
        g.upsert_folder(id, "INBOX", "收件箱", Some(SpecialUse::Inbox), 0).unwrap();
    }
    id
}

#[allow(clippy::too_many_arguments)]
fn seed_message(
    core: &JmailCore,
    account_id: i64,
    uid: i64,
    subject: &str,
    from: &str,
    reply_to_json: Option<&str>,
    auth_results: Option<&str>,
    body: &str,
    flags: i64,
    fetch_state: FetchState,
) -> (i64, i64) {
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
            from_text: from.into(),
            recipients: "me@local.test".into(),
            body_text: body.into(),
            received_at: jmail_model::now_epoch_ms(),
            flags,
            fetch_state,
            reply_to_json: reply_to_json.map(str::to_string),
            auth_results: auth_results.map(str::to_string),
            ..Default::default()
        })
        .unwrap();
    let id = match out {
        jmail_store::InsertOutcome::Inserted(i) => i,
        jmail_store::InsertOutcome::DedupFlagsUpdated(i) => i,
    };
    let thread_id = g.get_message(id).unwrap().unwrap().thread_id;
    (id, thread_id)
}

// ── ① 标签：CRUD + 关联 + 按标签列邮件 + 规则 add_label 真写 ────────────────

#[tokio::test(flavor = "multi_thread")]
async fn labels_crud_and_message_association() {
    let (core, _dir) = open_core("labels");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (m1, _) = seed_message(
        &core, acc, 1, "第一封", "a@b.test", None, None, "正文一", 0, FetchState::Full,
    );
    let (m2, _) = seed_message(
        &core, acc, 2, "第二封", "c@d.test", None, None, "正文二", 0, FetchState::Full,
    );

    let work = core.create_label(acc, "工作".into(), Some("#ff0000".into())).await.unwrap();
    assert_eq!(work.name, "工作");
    assert_eq!(work.color.as_deref(), Some("#ff0000"));
    // 同名幂等：不新建重复行
    let again = core.create_label(acc, "工作".into(), None).await.unwrap();
    assert_eq!(again.id, work.id, "同名标签幂等");
    let personal = core.create_label(acc, "私人".into(), None).await.unwrap();
    assert_eq!(core.list_labels(acc).await.unwrap().len(), 2);

    // 整封覆写
    let n = core.set_message_labels(m1, vec![work.id, personal.id]).await.unwrap();
    assert_eq!(n, 2);
    let mut labels = core.message_labels(m1).await.unwrap();
    labels.sort();
    assert_eq!(labels, vec![work.id, personal.id]);
    // 覆写为单标签（旧的被清）
    core.set_message_labels(m1, vec![work.id]).await.unwrap();
    assert_eq!(core.message_labels(m1).await.unwrap(), vec![work.id]);

    let by_label = core.list_messages_by_label(work.id, 0, 10).await.unwrap();
    assert_eq!(by_label.len(), 1);
    assert_eq!(by_label[0].id, m1);

    // 第二封挂 personal → 删除标签级联清关联
    core.set_message_labels(m2, vec![personal.id]).await.unwrap();
    let removed = core.delete_label(personal.id).await.unwrap();
    assert_eq!(removed, 1, "级联清除 1 条关联");
    assert!(core.message_labels(m2).await.unwrap().is_empty());
    assert_eq!(core.list_labels(acc).await.unwrap().len(), 1);
}

/// 收信链规则 add_label 由 no-op 改为真实写入 message_label。
#[tokio::test(flavor = "multi_thread")]
async fn rule_add_label_writes_message_label() {
    let (core, _dir) = open_core("rulelabel");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let label = core.create_label(acc, "自动".into(), None).await.unwrap();
    let (mid, _) = seed_message(
        &core, acc, 1, "发票通知", "a@b.test", None, None, "发票正文", 0, FetchState::Full,
    );

    let rule = core
        .create_rule(RuleInput {
            account_id: Some(acc),
            name: "发票自动加标签".into(),
            priority: 1,
            trigger: "incoming".into(),
            conditions: vec![RuleConditionSpec {
                field: "subject".into(),
                op: "contains".into(),
                value: Some("发票".into()),
            }],
            actions: vec![RuleActionSpec {
                kind: "add_label".into(),
                param: Some(label.id.to_string()),
            }],
            stop_processing: false,
        })
        .await
        .unwrap();
    assert_eq!(rule.actions[0].kind, "add_label");

    // add_label 缺少 param → 门面拒绝
    let bad = core
        .create_rule(RuleInput {
            account_id: Some(acc),
            name: "坏规则".into(),
            priority: 2,
            trigger: "incoming".into(),
            conditions: vec![RuleConditionSpec {
                field: "subject".into(),
                op: "contains".into(),
                value: Some("x".into()),
            }],
            actions: vec![RuleActionSpec { kind: "add_label".into(), param: None }],
            stop_processing: false,
        })
        .await;
    assert!(bad.is_err(), "add_label 缺 param 应拒绝");

    // 直接走动作执行入口（收信链同函数）验证真实写入
    let db = store_of(&core);
    {
        let g = db.lock().unwrap();
        jmail_api::__test_apply_rule_actions(&g, acc, mid, &[jmail_rules::RuleAction {
            kind: "add_label".into(),
            param: Some(label.id.to_string()),
        }])
        .unwrap();
    }
    assert_eq!(core.message_labels(mid).await.unwrap(), vec![label.id]);
}

// ── ② 稍后处理 snooze：到期前隐藏 / 到期回归 / 取消 ─────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn snooze_hides_until_due_then_returns() {
    let (core, _dir) = open_core("snooze");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (_, tid_a) = seed_message(
        &core, acc, 1, "会话A", "a@b.test", None, None, "正文", 0, FetchState::Full,
    );
    let (_, tid_b) = seed_message(
        &core, acc, 2, "会话B", "c@d.test", None, None, "正文", 0, FetchState::Full,
    );
    assert_eq!(core.list_threads(acc, None, 0, 10).await.unwrap().len(), 2);
    assert_eq!(core.list_threads_count(acc, None).await.unwrap(), 2);

    // 未来 1 小时 snooze → 列表隐藏
    let until = jmail_model::now_epoch_ms() + 3_600_000;
    core.snooze_thread(tid_a, until).await.unwrap();
    let visible = core.list_threads(acc, None, 0, 10).await.unwrap();
    assert_eq!(visible.len(), 1, "snooze 中的会话不再出现");
    assert_eq!(visible[0].thread_id, tid_b);
    assert_eq!(core.list_threads_count(acc, None).await.unwrap(), 1);

    let snoozed = core.list_snoozed().await.unwrap();
    assert_eq!(snoozed.len(), 1);
    assert_eq!(snoozed[0].thread_id, tid_a);
    assert_eq!(snoozed[0].snoozed_until, until);

    // 取消 → 立即回归
    core.unsnooze_thread(tid_a).await.unwrap();
    assert_eq!(core.list_threads(acc, None, 0, 10).await.unwrap().len(), 2);
    assert!(core.list_snoozed().await.unwrap().is_empty());

    // 到期自动回归（时间闸门在读取侧：置一个过去时刻即视为到期）
    core.snooze_thread(tid_a, jmail_model::now_epoch_ms() + 60_000).await.unwrap();
    assert_eq!(core.list_threads(acc, None, 0, 10).await.unwrap().len(), 1);
    {
        let db = store_of(&core);
        let g = db.lock().unwrap();
        // 直接把到期时刻改到过去（模拟时间流逝）
        g.conn
            .execute(
                "UPDATE thread SET snoozed_until = ?2 WHERE id = ?1",
                rusqlite::params![tid_a, jmail_model::now_epoch_ms() - 1],
            )
            .unwrap();
    }
    assert_eq!(core.list_threads(acc, None, 0, 10).await.unwrap().len(), 2, "到期自动回归");
    assert!(core.list_snoozed().await.unwrap().is_empty(), "已到期不再列入");

    // 非法入参：过去时刻拒绝
    let err = core.snooze_thread(tid_a, jmail_model::now_epoch_ms() - 1000).await;
    assert!(err.is_err(), "过期时刻应拒绝");
}

// ── ③ 冲突出口：list + resolve 双向 + count ────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn conflicts_list_and_resolve_both_sides() {
    let (core, _dir) = open_core("conflict");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (mid, _) = seed_message(
        &core, acc, 1, "冲突邮件", "a@b.test", None, None, "正文", 0, FetchState::Full,
    );
    let db = store_of(&core);
    let (op_local, op_remote) = {
        let g = db.lock().unwrap();
        let a = g
            .push_sync_op(acc, None, Some(mid), SyncOpType::Flags, r#"{"flags":1}"#)
            .unwrap();
        let b = g
            .push_sync_op(acc, None, Some(mid), SyncOpType::Move, r#"{"target":3}"#)
            .unwrap();
        for id in [a, b] {
            g.update_sync_op_state(id, OpState::Conflict, 3, None).unwrap();
        }
        (a, b)
    };
    assert_eq!(db.lock().unwrap().count_conflicts().unwrap(), 2);

    let list = core.list_conflicts(0, 10).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].op_id, op_local);
    assert_eq!(list[0].op_type, "flags");
    assert!(list[0].payload_json.contains("flags"));

    // 分页
    let page2 = core.list_conflicts(1, 1).await.unwrap();
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].op_id, op_remote);

    // 保本地 → pending（回放重推）
    assert!(core.resolve_conflict(op_local, KeepSide::Local).await.unwrap());
    // 保远端 → done（丢弃本地意图）
    assert!(core.resolve_conflict(op_remote, KeepSide::Remote).await.unwrap());

    let states: Vec<(String, i64)> = {
        let g = db.lock().unwrap();
        let mut stmt = g
            .conn
            .prepare("SELECT state, attempts FROM sync_op ORDER BY id")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .unwrap();
        rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
    };
    assert_eq!(states[0].0, "pending");
    assert_eq!(states[0].1, 0, "保本地重置重试计数");
    assert_eq!(states[1].0, "done");
    assert_eq!(core.list_conflicts(0, 10).await.unwrap().len(), 0);
    assert_eq!(db.lock().unwrap().count_conflicts().unwrap(), 0);

    // 非冲突行裁决 → 明确错误
    let non_conflict = {
        let g = db.lock().unwrap();
        g.push_sync_op(acc, None, Some(mid), SyncOpType::Flags, "{}").unwrap()
    };
    assert!(core.resolve_conflict(non_conflict, KeepSide::Local).await.is_err());
}

// ── ④ 身份：CRUD + 默认降级 + 发信签名/Reply-To ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn identities_crud_signature_and_reply_to() {
    let (core, _dir) = open_core("identity");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    // add_account 自带一条默认身份 → 清空后从零验证 upsert 语义
    for existing in core.list_identities(acc).await.unwrap() {
        core.delete_identity(existing.id).await.unwrap();
    }
    assert!(core.list_identities(acc).await.unwrap().is_empty());

    let main = core
        .upsert_identity(IdentityInput {
            id: None,
            account_id: acc,
            email: "main@local.test".into(),
            display_name: Some("主身份".into()),
            reply_to: Some("reply@local.test".into()),
            signature_html: Some("<p>签名<i>甲</i></p>".into()),
            signature_text: Some("签名甲".into()),
            is_default: true,
        })
        .await
        .unwrap();
    assert!(main.is_default);

    let alt = core
        .upsert_identity(IdentityInput {
            id: None,
            account_id: acc,
            email: "alt@local.test".into(),
            display_name: None,
            reply_to: None,
            signature_html: None,
            signature_text: None,
            is_default: true,
        })
        .await
        .unwrap();
    let listed = core.list_identities(acc).await.unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, alt.id, "默认身份优先");
    assert!(listed[0].is_default);
    assert!(!listed.iter().find(|i| i.id == main.id).unwrap().is_default, "旧默认降级");

    // 更新（id 给定）
    let updated = core
        .upsert_identity(IdentityInput {
            id: Some(main.id),
            account_id: acc,
            email: "main@local.test".into(),
            display_name: Some("改名".into()),
            reply_to: Some("reply2@local.test".into()),
            signature_html: None,
            signature_text: Some("签名乙".into()),
            is_default: true,
        })
        .await
        .unwrap();
    assert_eq!(updated.display_name.as_deref(), Some("改名"));
    assert_eq!(updated.signature_text.as_deref(), Some("签名乙"));
    assert!(updated.is_default);

    // 发信：定时发送（不触网）→ 检查落盘 MIME 含 Reply-To 与签名
    let receipt = core
        .schedule_send(
            ComposeInput {
                account_id: acc,
                identity_id: Some(main.id),
                to: vec!["to@example.com".into()],
                cc: vec![],
                bcc: vec![],
                subject: Some("身份签名验证".into()),
                body_text: "正文内容".into(),
                body_html: None,
                scheduled_at: Some(jmail_model::now_epoch_ms() + 600_000),
                encrypt: false,
            },
            jmail_model::now_epoch_ms() + 600_000,
        )
        .await
        .unwrap();
    assert_eq!(receipt.state, "queued");
    let mime = {
        let g = store_of(&core).lock().unwrap();
        let item = g.get_outbox(receipt.outbox_id).unwrap().expect("outbox 行");
        g.conn.query_row("SELECT 1", [], |r| r.get::<_, i64>(0)).unwrap();
        core.blob().read(&item.mime_ref).unwrap()
    };
    let mime_text = String::from_utf8_lossy(&mime).into_owned();
    assert!(mime_text.contains("Reply-To: reply2@local.test"), "{mime_text}");
    // 正文 base64 编码 → 解码后应含签名分隔与签名文本
    let body_b64 = mime_text
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with("--"))
        .collect::<String>();
    let decoded = {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(body_b64.trim())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    assert!(decoded.contains("正文内容"), "原正文保留: {decoded}");
    assert!(decoded.contains("-- \n签名乙") || decoded.contains("签名乙"), "签名拼接: {decoded}");

    // 跨账号身份不可用于发信
    let acc2 = seed_account(&core, "other@local.test", 1144).await;
    let err = core
        .schedule_send(
            ComposeInput {
                account_id: acc2,
                identity_id: Some(main.id),
                to: vec!["to@example.com".into()],
                cc: vec![],
                bcc: vec![],
                subject: Some("x".into()),
                body_text: "y".into(),
                body_html: None,
                scheduled_at: None,
                encrypt: false,
            },
            jmail_model::now_epoch_ms() + 600_000,
        )
        .await;
    assert!(err.is_err(), "跨账号身份应拒绝");

    // 删除身份
    core.delete_identity(alt.id).await.unwrap();
    assert_eq!(core.list_identities(acc).await.unwrap().len(), 1);
}

// ── ⑤ 定时发送：list + cancel（含 draft 兜底口径）──────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn scheduled_send_list_and_cancel() {
    let (core, _dir) = open_core("sched");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let when = jmail_model::now_epoch_ms() + 3_600_000;
    let r1 = core
        .schedule_send(
            ComposeInput {
                account_id: acc,
                identity_id: None,
                to: vec!["a@example.com".into()],
                cc: vec![],
                bcc: vec![],
                subject: Some("定时一".into()),
                body_text: "正文".into(),
                body_html: None,
                scheduled_at: Some(when),
                encrypt: false,
            },
            when,
        )
        .await
        .unwrap();
    let _r2 = core
        .schedule_send(
            ComposeInput {
                account_id: acc,
                identity_id: None,
                to: vec!["b@example.com".into()],
                cc: vec![],
                bcc: vec![],
                subject: Some("定时二".into()),
                body_text: "正文".into(),
                body_html: None,
                scheduled_at: Some(when + 60_000),
                encrypt: false,
            },
            when + 60_000,
        )
        .await
        .unwrap();

    let list = core.list_scheduled().await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].outbox_id, r1.outbox_id, "按 scheduled_at 升序");
    assert_eq!(list[0].recipients, vec!["a@example.com".to_string()]);
    assert_eq!(list[0].state, "queued");
    assert!(list[0].subject.is_some(), "主题从 MIME 解析");

    assert!(core.cancel_scheduled(r1.outbox_id).await.unwrap());
    assert_eq!(core.list_scheduled().await.unwrap().len(), 1);
    // P1-11：id 语义收紧为 outbox rowid —— 重复撤销 / 非 outbox id → NotFound
    //（旧实现"按账号最新一条"兜底会误删另一封，已删除）
    let err = core.cancel_scheduled(r1.outbox_id).await.expect_err("重复撤销须 NotFound");
    assert!(matches!(err, JmailError::NotFound(_)), "{err:?}");

    // 草稿 id 不再是合法的撤销键（不再有 draft 口径兜底）→ NotFound，且不影响定时项
    let draft_id = core
        .save_draft(ComposeInput {
            account_id: acc,
            identity_id: None,
            to: vec!["c@example.com".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("草稿".into()),
            body_text: "草稿正文".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .unwrap();
    let err = core.cancel_scheduled(draft_id).await.expect_err("草稿 id 不是 outbox rowid");
    assert!(matches!(err, JmailError::NotFound(_)), "{err:?}");
    assert_eq!(core.list_scheduled().await.unwrap().len(), 1, "误传 id 不得删除任何定时项");
}

// ── ⑥ 搜索字段语法（门面口径 + 错误文案）───────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn search_field_syntax_through_facade() {
    let (core, _dir) = open_core("search");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (m_att, _) = seed_message(
        &core, acc, 1, "月度报表", "alice@example.com", None, None, "附件见下", 0, FetchState::Full,
    );
    let _ = m_att;
    seed_message(
        &core, acc, 2, "闲聊", "bob@other.test", None, None, "无关内容", jmail_model::msg_flags::SEEN,
        FetchState::Full,
    );
    // 给第一封挂附件标记
    {
        let g = store_of(&core).lock().unwrap();
        g.conn
            .execute(
                "UPDATE message SET has_attachments = 1 WHERE subject = '月度报表'",
                [],
            )
            .unwrap();
    }

    // from:
    let hits = core
        .search_threads("from:alice@example.com".into(), Some(acc), 0, 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].from_text.contains("alice"));

    // to:（recipients 全部是 me@local.test）
    let hits = core
        .search_threads("to:me@local.test".into(), Some(acc), 0, 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 2);

    // subject: 列限定
    let hits = core
        .search_threads("subject:报表".into(), Some(acc), 0, 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1, "subject 列限定命中");

    // has:attachment
    let hits = core
        .search_threads("has:attachment".into(), Some(acc), 0, 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].has_attachments);

    // is:unread / is:read
    let unread = core.search_threads("is:unread".into(), Some(acc), 0, 10).await.unwrap();
    assert_eq!(unread.len(), 1, "仅未读一封");
    let read = core.search_threads("is:read".into(), Some(acc), 0, 10).await.unwrap();
    assert_eq!(read.len(), 1, "仅已读一封");

    // 组合：from + has:attachment + 自由词
    let combo = core
        .search_threads("附件 from:alice has:attachment".into(), Some(acc), 0, 10)
        .await
        .unwrap();
    assert_eq!(combo.len(), 1, "组合条件 AND");

    // count 同口径
    assert_eq!(
        core.search_threads_count("from:alice@example.com".into(), Some(acc)).await.unwrap(),
        1
    );

    // 不支持的键 → 明确错误（不静默当普通词）
    let err = core.search_threads("cc:someone".into(), Some(acc), 0, 10).await;
    match err {
        Err(JmailError::Config(msg)) => {
            assert!(msg.contains("不支持的搜索键"), "{msg}");
            assert!(msg.contains("from:"), "{msg}");
        }
        other => panic!("应为 Config 错误，得到 {other:?}"),
    }
}

// ── ⑦ 反钓鱼风险位 + auth_results 出 FFI ───────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn risk_flags_computed_on_insert_and_exposed() {
    let (core, _dir) = open_core("risk");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (clean_id, _) = seed_message(
        &core,
        acc,
        1,
        "正常邮件",
        "Alice <alice@example.com>",
        Some(r#"[{"name":"Alice","email":"alice@example.com"}]"#),
        Some("mx; spf=pass dkim=pass dmarc=pass"),
        "正文",
        0,
        FetchState::Full,
    );
    let (bad_id, _) = seed_message(
        &core,
        acc,
        2,
        "仿冒邮件",
        "paypal.com 安全中心 <notice@secure-verify.top>",
        Some(r#"[{"name":"","email":"collect@evil.top"}]"#),
        Some("mx; spf=fail; dkim=fail; dmarc=fail"),
        "正文",
        0,
        FetchState::Full,
    );
    // 危险附件（replace_attachments 补算第 ⑤ 位）
    {
        let g = store_of(&core).lock().unwrap();
        let atts = vec![jmail_mail::ExtractedAttachment {
            filename: "invoice.pdf.exe".into(),
            mime_type: "application/octet-stream".into(),
            size: 3,
            content_id: None,
            is_inline: false,
            part_path: String::new(),
            cte: String::new(),
        }];
        g.replace_attachments(bad_id, &atts).unwrap();
    }

    let clean = core.get_message(clean_id).await.unwrap();
    assert_eq!(clean.risk_flags, 0, "干净邮件不计位");
    assert!(clean.auth_results.as_deref().unwrap_or("").contains("spf=pass"));

    let bad = core.get_message(bad_id).await.unwrap();
    use jmail_mail::risk;
    assert_ne!(bad.risk_flags & risk::SPOOFED_DISPLAY, 0, "显示名仿冒");
    assert_ne!(bad.risk_flags & risk::REPLYTO_MISMATCH, 0, "Reply-To 域不一致");
    assert_ne!(bad.risk_flags & risk::AUTH_RESULTS_FAIL, 0, "认证失败");
    assert_ne!(bad.risk_flags & risk::DANGEROUS_ATTACHMENT, 0, "危险附件");
    assert!(bad.auth_results.as_deref().unwrap().contains("dmarc=fail"), "认证原文出 FFI");
}

// ── ⑧ 按需取正文：Full 直返；HeaderOnly 无 UID 明确报错 ─────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn get_message_body_full_and_header_only_paths() {
    let (core, _dir) = open_core("body");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (full_id, _) = seed_message(
        &core, acc, 1, "已有正文", "a@b.test", None, None, "完整正文内容", 0, FetchState::Full,
    );
    let (hdr_id, _) = seed_message(
        &core, acc, 0, "仅头部", "c@d.test", None, None, "", 0, FetchState::HeaderOnly,
    );

    let body = core.get_message_body(full_id).await.unwrap().expect("正文");
    assert_eq!(body.message_id, full_id);
    assert!(body.body_text.contains("完整正文内容"));
    assert_eq!(body.fetch_state, FetchState::Full);
    assert!(body.total_size > 0);

    // 不存在 → None
    assert!(core.get_message_body(999_999).await.unwrap().is_none());

    // HeaderOnly + 无服务端 UID → 明确错误（不静默返回空正文）
    let err = core.get_message_body(hdr_id).await;
    assert!(err.is_err(), "无 UID 应报错");

    // HeaderOnly + 有 UID 但服务器不可达 → 需联网错误
    let (net_id, _) = seed_message(
        &core, acc, 42, "待补拉", "e@f.test", None, None, "", 0, FetchState::HeaderOnly,
    );
    let err = core.get_message_body(net_id).await.unwrap_err();
    let text = format!("{err:?}");
    assert!(text.contains("需联网") || text.contains("Protocol"), "{text}");
}

// ── ⑨ 导出 EML / MBOX ──────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn export_eml_and_mbox() {
    let (core, dir) = open_core("export");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (m1, _) = seed_message(
        &core, acc, 1, "导出主题一", "Alice <a@b.test>", None, None, "正文甲", 0, FetchState::Full,
    );
    let (m2, _) = seed_message(
        &core, acc, 2, "导出/主题二", "c@d.test", None, None, "From 开头的行\n正文乙", 0, FetchState::Full,
    );
    // 第二封挂原始 MIME（含未编码的 `From ` 行首 → 验证 mboxrd 转义）
    {
        let raw = concat!(
            "From: c@d.test\r\n",
            "Subject: export-two\r\n",
            "Message-ID: <m2@local.test>\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n\r\n",
            "From 开头的行\r\n正文乙\r\n"
        )
        .as_bytes()
        .to_vec();
        let raw_ref = core.blob().write(acc, &raw).unwrap();
        let g = store_of(&core).lock().unwrap();
        g.conn
            .execute(
                "UPDATE message SET raw_ref = ?2 WHERE id = ?1",
                rusqlite::params![m2, raw_ref],
            )
            .unwrap();
    }

    let out_dir = std::path::Path::new(&dir).join("eml-out");
    let files = core
        .export_eml(vec![m1, m2], out_dir.to_string_lossy().into_owned())
        .await
        .unwrap();
    assert_eq!(files.len(), 2);
    for f in &files {
        let p = std::path::Path::new(f);
        assert!(p.exists(), "文件已落盘: {f}");
        let text = std::fs::read_to_string(p).unwrap();
        assert!(text.contains("From: "), "RFC822 头存在");
        assert!(text.contains("Message-ID: "), "Message-ID 存在");
    }
    // 路径分隔符被净化（主题含 / 不产生子目录）
    assert!(files[1].contains("导出_主题二"), "非法字符净化: {}", files[1]);

    // MBOX
    let mbox = std::path::Path::new(&dir).join("box.mbox");
    let n = core
        .export_mbox(
            {
                let g = store_of(&core).lock().unwrap();
                g.list_folders(acc)
                    .unwrap()
                    .into_iter()
                    .find(|f| f.remote_name == "INBOX")
                    .unwrap()
                    .id
            },
            mbox.to_string_lossy().into_owned(),
        )
        .await
        .unwrap();
    assert_eq!(n, 2);
    let text = std::fs::read_to_string(&mbox).unwrap();
    assert!(text.starts_with("From "), "MBOX From_ 行: {}", &text[..40.min(text.len())]);
    assert_eq!(text.matches("\nFrom ").count(), 1, "两封信一条 From_ 分隔");
    // mboxrd 转义：正文以 `From ` 开头的行被加 `>`
    assert!(text.contains(">From 开头的行"), "mboxrd 转义");

    // 空入参
    assert!(core.export_eml(vec![], out_dir.to_string_lossy().into_owned()).await.unwrap().is_empty());
}

// ── ⑩ 备份 / 恢复：备份 → 清库 → 恢复 → 条目数一致 ─────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn backup_restore_roundtrip() {
    let (core, dir) = open_core("backup");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (m1, _) = seed_message(
        &core, acc, 1, "备份邮件一", "a@b.test", None, None, "正文一", 0, FetchState::Full,
    );
    let (m2, _) = seed_message(
        &core, acc, 2, "备份邮件二", "c@d.test", None, None, "正文二", 0, FetchState::Full,
    );
    let _ = (m1, m2);
    let label = core.create_label(acc, "备份标签".into(), None).await.unwrap();
    core.set_message_labels(m1, vec![label.id]).await.unwrap();
    // 一个 blob（附件/HTML 之类）
    let blob_ref = core.blob().write(acc, b"blob-bytes").unwrap();

    let before = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };
    let count_of = |v: &[(String, i64)], t: &str| {
        v.iter().find(|(k, _)| k == t).map(|(_, n)| *n).unwrap_or(-1)
    };
    let messages_before = count_of(&before, "message");
    let labels_before = count_of(&before, "label");
    let assoc_before = count_of(&before, "message_label");
    assert_eq!(messages_before, 2);

    let backup_dir = std::path::Path::new(&dir).join("backups");
    let zip_path = core
        .backup(backup_dir.to_string_lossy().into_owned(), None)
        .await
        .unwrap();
    assert!(std::path::Path::new(&zip_path).exists(), "备份包落盘: {zip_path}");
    // 包内清单可读（含 schema/core/created_at/counts）
    let entries = jmail_api::__test_read_zip(std::path::Path::new(&zip_path)).unwrap();
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"manifest.json"));
    assert!(names.contains(&"jmail.db"));
    assert!(names.iter().any(|n| n.starts_with("blobs/")), "blobs 入包: {names:?}");
    let manifest: serde_json::Value = serde_json::from_slice(
        &entries.iter().find(|(n, _)| n == "manifest.json").unwrap().1,
    )
    .unwrap();
    // 清单 schema_version = 库内真实迁移版本（非 SCHEMA_VERSION 契约常量）
    let target_version = jmail_store::migration_target_version();
    assert_eq!(manifest["schema_version"], target_version);
    assert!(manifest["core_version"].as_str().is_some());
    assert!(manifest["created_at"].as_i64().unwrap() > 0);
    assert_eq!(manifest["counts"]["message"], messages_before);

    // 清库（删除全部邮件与标签 → 模拟「换机/误删」）
    {
        let g = store_of(&core).lock().unwrap();
        g.conn.execute("DELETE FROM message_label", []).unwrap();
        g.conn.execute("DELETE FROM label", []).unwrap();
        g.conn.execute("DELETE FROM message", []).unwrap();
        g.conn.execute("DELETE FROM thread", []).unwrap();
    }
    assert_eq!(
        count_of(&store_of(&core).lock().unwrap().backup_counts().unwrap(), "message"),
        0
    );

    // 恢复
    let report = core.restore(zip_path.clone(), None).await.unwrap();
    assert!(!report.rolled_back, "恢复成功不回滚");
    assert_eq!(report.messages, messages_before, "条目数一致");
    assert_eq!(report.manifest.schema_version, target_version);
    assert!(report.blobs_restored >= 1, "blob 一并恢复");
    // 恢复后库版本 = 迁移链最终版本（v7）
    {
        let g = store_of(&core).lock().unwrap();
        let v: i64 = g.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, target_version, "恢复后库版本为迁移链目标");
    }

    let after = {
        let g = store_of(&core).lock().unwrap();
        g.backup_counts().unwrap()
    };
    assert_eq!(count_of(&after, "message"), messages_before);
    assert_eq!(count_of(&after, "label"), labels_before);
    assert_eq!(count_of(&after, "message_label"), assoc_before);
    // 恢复后库可用（可读邮件行 + blob 可解）
    assert!(core.get_message(m1).await.unwrap().body_text.contains("正文一"));
    assert_eq!(core.blob().read(&blob_ref).unwrap(), b"blob-bytes");

    // schema 不匹配 → 拒绝恢复
    let bad_dir = std::path::Path::new(&dir).join("bad");
    std::fs::create_dir_all(&bad_dir).unwrap();
    let bad_zip = bad_dir.join("bad.zip");
    jmail_api::__test_write_zip(
        &bad_zip,
        &[
            ("manifest.json".to_string(), br#"{"schema_version":999,"core_version":"0","created_at":1,"counts":{}}"#.to_vec()),
            ("jmail.db".to_string(), vec![0u8; 16]),
        ],
    )
    .unwrap();
    let err = core.restore(bad_zip.to_string_lossy().into_owned(), None).await;
    assert!(err.is_err(), "schema 不匹配须拒绝");
    let msg = format!("{:?}", err.unwrap_err());
    assert!(msg.contains("schema"), "{msg}");
    // 拒绝后原库不受影响
    assert_eq!(core.get_message(m1).await.unwrap().body_text.contains("正文一"), true);

    // ── 低版本备份（v6：无 thread.snoozed_until 列）→ **接受**并在打开时自动迁移
    //（恢复路径不得因「备份版本 != 当前版本」直接拒绝；只拒绝高版本备份）
    let v6_zip = bad_dir.join("v6.zip");
    let (v6_bytes, v6_counts) = {
        let g = store_of(&core).lock().unwrap();
        g.conn
            .execute_batch(
                "DROP INDEX IF EXISTS idx_thread_snooze;
                 ALTER TABLE thread DROP COLUMN snoozed_until;
                 PRAGMA user_version = 6;",
            )
            .unwrap();
        let _ = g.checkpoint_wal_truncate();
        let counts = g.backup_counts().unwrap();
        let bytes = std::fs::read(std::path::Path::new(&dir).join("jmail.db")).unwrap();
        (bytes, counts)
    };
    let v6_manifest = serde_json::json!({
        "schema_version": 6,
        "core_version": "0.7.0",
        "created_at": jmail_model::now_epoch_ms(),
        "counts": v6_counts.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
    })
    .to_string();
    jmail_api::__test_write_zip(
        &v6_zip,
        &[
            ("manifest.json".to_string(), v6_manifest.into_bytes()),
            ("jmail.db".to_string(), v6_bytes),
        ],
    )
    .unwrap();
    let v6_report = core
        .restore(v6_zip.to_string_lossy().into_owned(), None)
        .await
        .expect("低版本备份必须接受（向前迁移）");
    assert_eq!(v6_report.manifest.schema_version, 6, "回执如实反映备份版本");
    assert!(!v6_report.rolled_back);
    assert_eq!(v6_report.messages, messages_before, "迁移后条目数不变");
    {
        let g = store_of(&core).lock().unwrap();
        let v: i64 = g.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, target_version, "打开即跑缺失迁移 → 回到目标版本");
        let has_col: i64 = g
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('thread') WHERE name = 'snoozed_until'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_col, 1, "v7 列已由迁移补回");
    }
    // 迁移后 snooze 仍可用（功能闭环）
    core.snooze_thread(1, jmail_model::now_epoch_ms() + 60_000).await.unwrap();
    core.unsnooze_thread(1).await.unwrap();
}

// ── ⑬ 附件 base64 直出 + 图片代理入参闸门 ─────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn attachment_base64_export_and_image_scheme_guard() {
    use base64::Engine as _;
    let (core, _dir) = open_core("attb64");
    let acc = seed_account(&core, "me@local.test", 1143).await;
    let (mid, _) = seed_message(
        &core, acc, 1, "带附件", "a@b.test", None, None, "正文", 0, FetchState::Full,
    );
    // 附件字节已落 blob → base64 直出走「直读优先」路径（不触网）
    let payload = b"hello-attachment";
    let blob_ref = core.blob().write(acc, payload).unwrap();
    let att_id = {
        let g = store_of(&core).lock().unwrap();
        let id = g
            .insert_attachment(mid, "报告.txt", "text/plain", payload.len() as i64, None, false, "", "")
            .unwrap();
        g.update_attachment_blob_ref(id, &blob_ref).unwrap();
        id
    };
    let json = core.get_attachment_base64(mid, att_id).await.expect("附件 base64");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["name"], "报告.txt");
    assert_eq!(v["mime"], "text/plain");
    assert_eq!(v["size"], payload.len() as i64);
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(v["base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(decoded, payload, "base64 往返字节一致");

    // 归属校验：附件不属于该邮件 → 明确错误
    let (other_mid, _) = seed_message(
        &core, acc, 2, "另一封", "c@d.test", None, None, "正文", 0, FetchState::Full,
    );
    assert!(core.get_attachment_base64(other_mid, att_id).await.is_err());
    assert!(core.get_attachment_base64(mid, 999_999).await.is_err());

    // 图片代理：非 http/https → 明确拒绝（10MB/15s 限额由 protocol 层常量+测试覆盖）
    let err = core.fetch_remote_image("file:///etc/passwd".into()).await;
    assert!(err.is_err(), "非 http(s) 地址须拒绝");
    let msg = format!("{:?}", err.unwrap_err());
    assert!(msg.contains("http"), "{msg}");
}

// ── ⑪ IDLE：start/stop/is_running（迷你 IMAP fixture）──────────────────────
#[tokio::test(flavor = "multi_thread")]
async fn idle_start_stop_with_mock_server() {
    use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, MiniImapConfig};
    let imap = spawn_mini_imap(MiniImapConfig::new(
        "me@local.test",
        "pw123",
        default_mock_messages(),
    ))
    .await;
    let (core, _dir) = open_core("idle");
    // 用真实 add_account（凭据进 keychain，imap_params 可解）
    let acc = core
        .add_account(
            AccountConfig {
                provider: Provider::Imap,
                auth_type: AuthType::AppPassword,
                email: "me@local.test".into(),
                display_name: Some("IDLE".into()),
                color: None,
                imap_host: Some("127.0.0.1".into()),
                imap_port: Some(imap.addr.port() as i64),
                imap_security: Some(Security::None),
                smtp_host: Some("127.0.0.1".into()),
                smtp_port: Some(imap.addr.port() as i64),
                smtp_security: Some(Security::None),
                pop3_host: None,
                pop3_port: None,
                pop3_security: None,
                sync_window_days: 90,
            },
            "pw123".into(),
        )
        .await
        .unwrap();

    assert!(!core.is_idle_running(acc).await.unwrap(), "初始未运行");
    assert!(core.start_idle(acc).await.unwrap(), "首次启动成功");
    assert!(!core.start_idle(acc).await.unwrap(), "重复启动返回 false");
    // 给连接/登录一点时间
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(core.is_idle_running(acc).await.unwrap(), "IDLE 通道运行中");
    assert!(core.stop_idle(acc).await.unwrap(), "停止成功");
    assert!(!core.stop_idle(acc).await.unwrap(), "重复停止返回 false");
    assert!(!core.is_idle_running(acc).await.unwrap(), "停止后不再运行");

    // 不存在的账号 → 明确错误
    assert!(core.start_idle(9_999).await.is_err());
}

// ── ⑫ T1（R-20261211-008 core 侧）：草稿箱 FFI 全链 ─────────────────────────

/// save_draft → list_drafts（正文自 blob 读回 + 收件人三态还原）→ update_draft
/// 改主题 → delete_draft 后列表为空（+ 幂等重复删除）。
#[tokio::test(flavor = "multi_thread")]
async fn drafts_ffi_list_body_recipients_update_delete() {
    let (core, _dir) = open_core("drafts");
    let acc = seed_account(&core, "me@local.test", 1143).await;

    let draft_id = core
        .save_draft(ComposeInput {
            account_id: acc,
            identity_id: None,
            to: vec!["to1@x.test".into(), "to2@x.test".into()],
            cc: vec!["cc1@x.test".into()],
            bcc: vec!["bcc1@x.test".into()],
            subject: Some("草稿主题".into()),
            body_text: "草稿正文：含中文与换行的内容。\n第二行。".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        })
        .await
        .expect("save_draft");

    // ── list_drafts：正文从 blob 读回、收件人从 JSON 还原 ──
    let drafts = core.list_drafts(acc).await.expect("list_drafts");
    assert_eq!(drafts.len(), 1, "同一账号 1 份草稿");
    let d = &drafts[0];
    assert_eq!(d.id, draft_id);
    assert_eq!(d.account_id, acc);
    assert_eq!(d.identity_id, None);
    assert_eq!(d.subject.as_deref(), Some("草稿主题"));
    assert_eq!(d.body_text, "草稿正文：含中文与换行的内容。\n第二行。", "正文须自 blob 读回");
    assert_eq!(d.to, vec!["to1@x.test".to_string(), "to2@x.test".to_string()]);
    assert_eq!(d.cc, vec!["cc1@x.test".to_string()], "cc 须自 cc_json 还原");
    assert_eq!(d.bcc, vec!["bcc1@x.test".to_string()], "bcc 须自 bcc_json 还原");
    assert!(d.updated_at > 0 && d.created_at > 0);

    // 另一账号的草稿不串号
    let acc2 = seed_account(&core, "other@local.test", 1144).await;
    assert!(core.list_drafts(acc2).await.expect("list2").is_empty(), "草稿按账号隔离");

    // ── update_draft：同 id 改主题 + 正文 + 收件人 ──
    core.update_draft(
        draft_id,
        ComposeInput {
            account_id: acc,
            identity_id: None,
            to: vec!["new@x.test".into()],
            cc: vec![],
            bcc: vec![],
            subject: Some("改后主题".into()),
            body_text: "改后正文".into(),
            body_html: None,
            scheduled_at: None,
            encrypt: false,
        },
    )
    .await
    .expect("update_draft");
    let after = core.list_drafts(acc).await.expect("list after update");
    assert_eq!(after.len(), 1, "更新是同 id 覆盖，不新增行");
    assert_eq!(after[0].id, draft_id);
    assert_eq!(after[0].subject.as_deref(), Some("改后主题"));
    assert_eq!(after[0].body_text, "改后正文");
    assert_eq!(after[0].to, vec!["new@x.test".to_string()]);
    assert!(after[0].cc.is_empty() && after[0].bcc.is_empty());

    // ── delete_draft：列表为空；重复删除幂等（不报错）──
    core.delete_draft(draft_id).await.expect("delete_draft");
    assert!(core.list_drafts(acc).await.expect("list after delete").is_empty());
    core.delete_draft(draft_id).await.expect("重复删除幂等");
    assert!(core.list_drafts(acc).await.expect("list after delete2").is_empty());
}

// ── ⑬ T4（R-20261211-019）：标签账号归属校验 ────────────────────────────────

/// 跨账号标签关联被 store/api 拒绝（错误原文上浮）；同账号照常；不存在标签/邮件
/// 明确报错；拒绝时不留半写（原有标签集不变）。
#[tokio::test(flavor = "multi_thread")]
async fn set_message_labels_rejects_cross_account_label() {
    let (core, _dir) = open_core("labelown");
    let acc_a = seed_account(&core, "a@local.test", 1143).await;
    let acc_b = seed_account(&core, "b@local.test", 1144).await;
    let (mid, _) = seed_message(
        &core, acc_a, 1, "甲账号邮件", "x@y.test", None, None, "正文", 0, FetchState::Full,
    );
    let lab_a = core.create_label(acc_a, "甲标签".into(), None).await.unwrap();
    let lab_b = core.create_label(acc_b, "乙标签".into(), None).await.unwrap();

    // 同账号：正常写入
    assert_eq!(core.set_message_labels(mid, vec![lab_a.id]).await.unwrap(), 1);

    // 跨账号：拒绝（中文原文上浮，不出现「存储层:」双层前缀）
    let err = core.set_message_labels(mid, vec![lab_b.id]).await.expect_err("跨账号标签须拒绝");
    let msg = err.to_string();
    assert!(msg.contains("不一致"), "须说明归属不一致: {msg}");
    assert!(msg.contains(&lab_b.id.to_string()) && msg.contains(&mid.to_string()), "{msg}");
    assert!(!msg.contains("存储层"), "业务拒绝不套存储层前缀: {msg}");
    // 拒绝不留半写：原标签集保持
    assert_eq!(core.message_labels(mid).await.unwrap(), vec![lab_a.id]);

    // 混合（合法 + 越权）也整体拒绝（校验先于事务）
    let err2 = core
        .set_message_labels(mid, vec![lab_a.id, lab_b.id])
        .await
        .expect_err("含越权项须整体拒绝");
    assert!(err2.to_string().contains("不一致"));
    assert_eq!(core.message_labels(mid).await.unwrap(), vec![lab_a.id]);

    // 不存在的标签 / 邮件：明确 NotFound（不是静默成功）
    let bad_label = core.set_message_labels(mid, vec![9_999]).await.expect_err("标签不存在");
    assert!(bad_label.to_string().contains("9999"), "{bad_label}");
    let bad_msg = core.set_message_labels(9_999, vec![lab_a.id]).await.expect_err("邮件不存在");
    assert!(bad_msg.to_string().contains("9999"), "{bad_msg}");

    // 清空（空集）仍可用
    assert_eq!(core.set_message_labels(mid, vec![]).await.unwrap(), 0);
    assert!(core.message_labels(mid).await.unwrap().is_empty());
}
