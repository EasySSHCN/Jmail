//! M1-W25 / R-052 Pro 能力 roadmap core 侧集成测试：
//! ①定时发送（到点才发/未到点不发/取消定时）；②过滤规则 CRUD + 载荷校验；
//! ③OpenPGP 门面（密钥对/导入导出/加解密验签/Autocrypt）；④Pro 设备绑定（≤5 台挤最旧）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::spawn_mini_smtp;

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w25_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg() -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("测试人".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(1),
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

fn compose(account_id: i64, subject: &str) -> ComposeInput {
    ComposeInput {
        account_id,
        identity_id: None,
        to: vec!["to@x.test".into()],
        cc: vec![],
        bcc: vec![],
        subject: Some(subject.into()),
        body_text: "定时发送正文".into(),
        body_html: None,
        scheduled_at: None,
        encrypt: false,
    }
}

// ── ①定时发送（R-052 P1①）─────────────────────────────────────────────

/// 到点才发：未来时刻 → queued 且 process_outbox 0 条；过去时刻 → process_outbox 即投递 sent。
#[tokio::test(flavor = "multi_thread")]
async fn w25_scheduled_send_due_gate_and_dispatch() {
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("sched");
    let core = JmailCore::new(
        std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned(),
        dir,
        Some("主密码".into()),
    )
    .expect("new core");
    let account_id = core
        .add_account(
            AccountConfig { imap_port: Some(1), smtp_port: Some(smtp.addr.port() as i64), ..account_cfg() },
            "pw123".into(),
        )
        .await
        .expect("add");

    // 未到点：+1h 定时 → 只入队不投递
    let now = jmail_model::now_epoch_ms();
    let future = now + 3_600_000;
    let r1 = core.schedule_send(compose(account_id, "一小时后"), future).await.expect("schedule future");
    assert_eq!(r1.state, "queued", "detail: {}", r1.detail);
    assert!(r1.message_row_id < 0, "定时项无 Sent 副本");
    let item = core.get_outbox_item(r1.outbox_id).await.expect("item");
    assert_eq!(item.state, "queued");
    assert_eq!(item.scheduled_at, Some(future));
    // 未到点 process_outbox：0 条（scheduled_at > now 闸门）
    let processed = core.process_outbox(account_id, 10).await.expect("process future");
    assert_eq!(processed, 0, "未到点不发");
    let still = core.get_outbox_item(r1.outbox_id).await.expect("item still");
    assert_eq!(still.state, "queued", "仍在队列等待到点");

    // 取消定时（cancel_outbox_item 通道；queued 可取消）
    core.cancel_outbox_item(r1.outbox_id).await.expect("取消定时");
    let cancelled = core.get_outbox_item(r1.outbox_id).await.expect("item cancelled");
    assert_eq!(cancelled.state, "failed");
    assert!(cancelled.last_error.unwrap_or_default().contains("用户取消"));

    // 到点：过去时刻 → process_outbox 立即投递 sent
    let r2 = core
        .schedule_send(compose(account_id, "已到点"), now - 1_000)
        .await
        .expect("schedule past");
    assert_eq!(r2.state, "queued");
    let processed2 = core.process_outbox(account_id, 10).await.expect("process due");
    assert_eq!(processed2, 1, "到点投递");
    let sent_item = core.get_outbox_item(r2.outbox_id).await.expect("sent item");
    assert_eq!(sent_item.state, "sent", "detail: {:?}", sent_item.last_error);
    // send_mail 带 scheduled_at 的分流与 schedule_send 一致
    let r3 = core
        .send_mail(ComposeInput { scheduled_at: Some(now + 7_200_000), ..compose(account_id, "两小时后") })
        .await
        .expect("send_mail scheduled");
    assert_eq!(r3.state, "queued");
}

// ── ②过滤规则 CRUD（R-052 P1②）───────────────────────────────────────

fn rule_input(account_id: i64) -> RuleInput {
    RuleInput {
        account_id: Some(account_id),
        name: "老板邮件进工作夹".into(),
        priority: 1,
        trigger: "incoming".into(),
        conditions: vec![
            RuleConditionSpec { field: "from".into(), op: "contains".into(), value: Some("boss@corp.com".into()) },
            RuleConditionSpec { field: "has_attachment".into(), op: "equals".into(), value: Some("true".into()) },
        ],
        actions: vec![
            RuleActionSpec { kind: "move_to_folder".into(), param: Some("42".into()) },
            RuleActionSpec { kind: "mark_read".into(), param: None },
        ],
        stop_processing: true,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn w25_rule_crud_and_payload_validation() {
    let dir = temp_dir("rules");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");
    let account_id = core.add_account(account_cfg(), "pw123".into()).await.expect("add");

    // 创建 → 投影往返
    let created = core.create_rule(rule_input(account_id)).await.expect("create");
    assert!(created.id > 0);
    assert!(created.enabled, "新建默认启用");
    assert_eq!(created.conditions.len(), 2);
    assert_eq!(created.actions[0].kind, "move_to_folder");
    // 清单
    let list = core.list_rules(Some(account_id)).await.expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, created.id);
    // 更新（enabled 保留现值；字段覆盖）
    let updated = core
        .update_rule(created.id, RuleInput { name: "改名".into(), priority: 9, ..rule_input(account_id) })
        .await
        .expect("update");
    assert_eq!(updated.name, "改名");
    assert_eq!(updated.priority, 9);
    assert!(updated.enabled);
    // 开关
    core.set_rule_enabled(created.id, false).await.expect("disable");
    let off = core.list_rules(Some(account_id)).await.unwrap().remove(0);
    assert!(!off.enabled, "停用规则永不命中（引擎契约）");
    core.set_rule_enabled(created.id, true).await.expect("enable");
    // 删除 + 幂等护栏
    core.delete_rule(created.id).await.expect("delete");
    assert!(core.list_rules(Some(account_id)).await.unwrap().is_empty());
    assert!(core.delete_rule(created.id).await.is_err(), "重复删除 NotFound");

    // 载荷校验（非法 field/op/kind/空条件/空动作/trigger）
    let mut bad_field = rule_input(account_id);
    bad_field.conditions[0].field = "body".into();
    assert!(core.create_rule(bad_field).await.is_err(), "非法条件字段");
    let mut bad_op = rule_input(account_id);
    bad_op.conditions[0].op = "regex".into();
    assert!(core.create_rule(bad_op).await.is_err(), "非法匹配方式");
    let mut bad_kind = rule_input(account_id);
    bad_kind.actions[0].kind = "self_destruct".into();
    assert!(core.create_rule(bad_kind).await.is_err(), "非法动作");
    let mut no_cond = rule_input(account_id);
    no_cond.conditions = vec![];
    assert!(core.create_rule(no_cond).await.is_err(), "空条件拒绝");
    let mut no_action = rule_input(account_id);
    no_action.actions = vec![];
    assert!(core.create_rule(no_action).await.is_err(), "空动作拒绝");
    let mut no_param = rule_input(account_id);
    no_param.actions[0].param = None;
    assert!(core.create_rule(no_param).await.is_err(), "move_to_folder 缺目标");
    let mut bad_trigger = rule_input(account_id);
    bad_trigger.trigger = "sometimes".into();
    assert!(core.create_rule(bad_trigger).await.is_err(), "非法 trigger");
    // 不存在规则更新/删除/开关 → NotFound
    assert!(core.update_rule(99_999, rule_input(account_id)).await.is_err());
    assert!(core.set_rule_enabled(99_999, true).await.is_err());
}

// ── ③OpenPGP 门面（R-052 P3⑦）────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn w25_pgp_facade_keypair_import_export_roundtrip() {
    let dir = temp_dir("pgp");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");

    // 密钥对生成（A 发件方带口令；B 收件方无口令）
    let a = core
        .pgp_generate_keypair("alice@jmail.cn".into(), "Alice 张".into(), "apass".into())
        .expect("gen A");
    let b = core
        .pgp_generate_keypair("bob@jmail.cn".into(), String::new(), String::new())
        .expect("gen B");
    assert_eq!(a.fingerprint.len(), 40);
    assert!(a.public_armored.contains("BEGIN PGP PUBLIC KEY BLOCK"));
    assert!(a.secret_armored.contains("BEGIN PGP PRIVATE KEY BLOCK"));
    // 无显示名 → user id 即邮箱（armor 内 base64 体不可见 → 经导入回读指纹校验）
    assert_ne!(a.fingerprint, b.fingerprint);

    // 导入 A 公钥（manual）→ 再以 autocrypt 源重导入（TOFU 更新 replaced=true）
    let imp1 = core
        .pgp_import_public_key("Alice@Jmail.CN".into(), a.public_armored.clone(), "manual".into())
        .await
        .expect("import 1");
    assert!(!imp1.replaced);
    assert_eq!(imp1.email, "alice@jmail.cn", "邮箱小写规范化");
    let imp2 = core
        .pgp_import_public_key("alice@jmail.cn".into(), a.public_armored.clone(), "autocrypt".into())
        .await
        .expect("import 2");
    assert!(imp2.replaced, "同邮箱重导入 = 更新");
    assert_eq!(imp2.source, "autocrypt");
    assert!(core.pgp_import_public_key("x@y.z".into(), "garbage".into(), "manual".into()).await.is_err(), "畸形 armor 拒绝");
    assert!(core.pgp_import_public_key("x@y.z".into(), a.public_armored.clone(), "foo".into()).await.is_err(), "非法 source 拒绝");

    // 导出 / 清单 / 删除
    let exported = core.pgp_export_public_key("ALICE@jmail.cn".into()).await.expect("export");
    assert_eq!(exported.fingerprint, a.fingerprint);
    assert_eq!(exported.key_armored, a.public_armored, "armor 规范化后幂等");
    assert_eq!(core.pgp_list_keys().await.unwrap().len(), 1);
    assert!(core.pgp_export_public_key("nobody@x.z".into()).await.is_err());

    // 加密往返：A 加密给 B + A 签名 → B 解密验签 verified
    let cipher = core
        .pgp_encrypt_text(b.public_armored.clone(), "端到端 hello ✉".into(), Some(a.secret_armored.clone()), "apass".into())
        .expect("encrypt");
    let dec = core
        .pgp_decrypt_text(b.secret_armored.clone(), String::new(), cipher.clone(), Some(a.public_armored.clone()))
        .expect("decrypt+verify");
    assert_eq!(dec.content, "端到端 hello ✉");
    assert_eq!(dec.signature_state, "verified");
    assert!(dec.signer_fingerprint.is_some());
    // 无发件人公钥 → unverified
    let dec2 = core
        .pgp_decrypt_text(b.secret_armored.clone(), String::new(), cipher.clone(), None)
        .expect("decrypt no sender key");
    assert_eq!(dec2.signature_state, "unverified");
    // 错误私钥拒绝（A 私钥解 B 的密文）
    let cipher_b = core
        .pgp_encrypt_text(b.public_armored.clone(), "for bob".into(), None, String::new())
        .expect("encrypt for b");
    assert!(
        core.pgp_decrypt_text(a.secret_armored.clone(), "apass".into(), cipher_b.clone(), None).is_err(),
        "A 私钥解 B 密文必须失败"
    );
    // 错误口令拒绝
    assert!(
        core.pgp_decrypt_text(a.secret_armored.clone(), "wrong".into(), cipher, None).is_err(),
        "错口令必须失败"
    );

    // Autocrypt 头解析 + 一键入联系人（addr/keydata/prefer-encrypt）
    let b64: String = b
        .public_armored
        .lines()
        .filter(|l| !l.starts_with("-----") && !l.starts_with("Version:") && !l.starts_with("Comment:") && !l.starts_with('='))
        .collect::<Vec<_>>()
        .join("");
    let header = format!("addr=Bob@Example.com; prefer-encrypt=mutual; keydata={b64}");
    let ac = core.pgp_parse_autocrypt(header).expect("autocrypt");
    assert_eq!(ac.addr, "bob@example.com");
    assert_eq!(ac.prefer_encrypt, "mutual");
    assert_eq!(ac.key_fingerprint, b.fingerprint);
    assert!(core.pgp_parse_autocrypt("addr=x@y.z".into()).is_err(), "缺 keydata 拒绝");
    // 删除公钥
    core.pgp_delete_key("alice@jmail.cn".into()).await.expect("delete key");
    assert!(core.pgp_list_keys().await.unwrap().is_empty());
}

// ── ④Pro 设备绑定（R-052 P3⑨）────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn w25_device_register_limit_and_eviction() {
    let dir = temp_dir("device");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");
    let account_id = core.add_account(account_cfg(), "pw123".into()).await.expect("add");

    // 5 台以内全部活跃（VIP 上限常量 = 5）
    assert_eq!(jmail_api::VIP_DEVICE_LIMIT, 5);
    for i in 1..=5 {
        let rep = core
            .register_device(account_id, format!("device-{i}"), format!("设备{i}"))
            .await
            .expect("register");
        assert!(!rep.revoked_any, "第 {i} 台不触发挤下线");
        assert_eq!(rep.active_count, i);
    }
    // 第 6 台 → 挤最旧（device-1，last_seen 最小）
    let rep6 = core
        .register_device(account_id, "device-6".into(), "新手机".into())
        .await
        .expect("register 6th");
    assert!(rep6.revoked_any, "第 6 台触发挤下线");
    assert_eq!(rep6.revoked_device_id.as_deref(), Some("device-1"), "挤 last_seen 最旧");
    assert_eq!(rep6.active_count, 5, "活跃数守住上限");
    let devices = core.list_devices(account_id).await.expect("list");
    assert_eq!(devices.len(), 6, "失效设备保留可见（设置页展示）");
    let d1 = devices.iter().find(|d| d.device_id == "device-1").unwrap();
    assert!(!d1.is_active, "device-1 已失效");
    assert!(devices.iter().filter(|d| d.is_active).count() == 5);

    // 同设备重注册 = 复激活 + 刷新 last_seen；活跃数 6 超限 → 挤当前最旧（device-2，
    // device-1 刚刷新 last_seen=now 不再是最旧）
    let react = core
        .register_device(account_id, "device-1".into(), "老手机回归".into())
        .await
        .expect("re-register");
    assert!(react.revoked_any, "复激活使活跃数超限 → 挤下线");
    assert_eq!(react.revoked_device_id.as_deref(), Some("device-2"), "挤当前 last_seen 最旧");
    assert_eq!(react.active_count, 5);

    // 手动下线 + 未注册设备报错
    core.deactivate_device("device-3".into()).await.expect("deactivate");
    assert!(core.list_devices(account_id).await.unwrap().iter().all(|d| d.device_id != "device-3" || !d.is_active));
    assert!(core.deactivate_device("ghost".into()).await.is_err());
    assert!(core.register_device(account_id, "  ".into(), String::new()).await.is_err(), "空 device_id 拒绝");
    // 空账户设备隔离
    let account2 = core.add_account(account_cfg(), "pw".into()).await.expect("add 2");
    assert!(core.list_devices(account2).await.unwrap().is_empty());
}

/// P0（2026-12-23）：同一 device_id 在另一账号登记（跨账号唯一键冲突）时，
/// upsert 必须把绑定改归当前账号——否则 register_device 回查当前账号找不到记录，
/// 抛 StoreError::NotFound("device <id>")（「存储层: not found: device ...」），
/// 设置→安全页一进即弹错误框。修复后：不报错、当前账号可见、旧账号不再保留该行。
#[tokio::test(flavor = "multi_thread")]
async fn w25_device_reregister_other_account_moves_binding() {
    let dir = temp_dir("device_acct");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");
    let account_a = core.add_account(account_cfg(), "pw123".into()).await.expect("add A");
    let account_b = core
        .add_account(
            AccountConfig { email: "other@local.test".into(), ..account_cfg() },
            "pw123".into(),
        )
        .await
        .expect("add B");
    let dev_id = "TZ6BRVEZ13E49VKTZ6BRVEZ1";

    let rep_a = core
        .register_device(account_a, dev_id.into(), "Jmail Win · Win32".into())
        .await
        .expect("register under A");
    assert_eq!(rep_a.device.account_id, account_a);

    // 同设备在 B 账号登记：不得 NotFound；绑定归 B（跨账号冲突被消解）
    let rep_b = core
        .register_device(account_b, dev_id.into(), "Jmail Win · Win32".into())
        .await
        .expect("register under B must not be NotFound");
    assert_eq!(rep_b.device.account_id, account_b);
    assert_eq!(rep_b.device.device_id, dev_id);
    assert_eq!(core.list_devices(account_b).await.unwrap().len(), 1, "B 可见当前设备");
    assert!(core.list_devices(account_a).await.unwrap().is_empty(), "A 不再保留悬空绑定");
}
