//! W25 v1.1 / R-052 P3⑦ 完整端到端链路集成测试：
//! ①联系人公钥关联（contact 表 + 双写钥匙环）；②加密发送（RFC 3156 多收件人 + 缺钥策略）；
//! ③解密阅读（get_message 自动解密 + 签名徽章 + 口令解锁通道）；④错误私钥/口令拒绝。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security, SpecialUse};
use jmail_protocol::testmock::spawn_mini_smtp;
use std::sync::Mutex;

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w26_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(smtp_port: u16) -> AccountConfig {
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
        smtp_port: Some(smtp_port as i64),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

fn compose(account_id: i64, to: &str, subject: &str, encrypt: bool) -> ComposeInput {
    ComposeInput {
        account_id,
        identity_id: None,
        to: vec![to.into()],
        cc: vec![],
        bcc: vec![],
        subject: Some(subject.into()),
        body_text: "端到端链路正文：机密内容 12345。".into(),
        body_html: None,
        scheduled_at: None,
        encrypt,
    }
}

/// 模拟收件入库（INBOX upsert + raw 密文 blob + message 行）。
fn insert_incoming(core: &JmailCore, account_id: i64, uid: i64, message_id: &str, raw: &[u8]) -> i64 {
    let db = core.db();
    let s = db.lock().unwrap();
    let folder_id = s
        .upsert_folder(account_id, "INBOX", "INBOX", Some(SpecialUse::Inbox), 0)
        .expect("upsert INBOX");
    let blob = core.blob();
    let raw_ref = blob.write(account_id, raw).expect("blob write");
    let new_msg = jmail_store::NewMessage {
        uuid: jmail_model::new_ulid(),
        account_id,
        folder_id,
        uid,
        uidvalidity: 1,
        message_id: message_id.into(),
        subject: Some("机密报价".into()),
        from_text: "Bob <bob@local.test>".into(),
        recipients: "me <me@local.test>".into(),
        body_text: String::new(),
        raw_ref: Some(raw_ref),
        sent_at: Some(jmail_model::now_epoch_ms()),
        received_at: jmail_model::now_epoch_ms(),
        flags: 0,
        fetch_state: jmail_model::FetchState::Full,
        ..Default::default()
    };
    match s.insert_message(&new_msg).expect("insert") {
        jmail_store::InsertOutcome::Inserted(i) => i,
        jmail_store::InsertOutcome::DedupFlagsUpdated(i) => i,
    }
}

/// ①联系人公钥关联：upsert_contact/set_contact_pgp_key（armor 校验+规范化+双写钥匙环）/list 徽章。
#[tokio::test(flavor = "multi_thread")]
async fn w26_contact_pgp_key_linking() {
    let dir = temp_dir("contact");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");
    let account_id = core.add_account(account_cfg(1), "pw".into()).await.expect("add");

    // 联系人 CRUD
    let c = core
        .upsert_contact(account_id, "Bob@Example.COM".into(), Some("Bob 小 bob".into()))
        .await
        .expect("upsert");
    assert_eq!(c.email, "bob@example.com", "邮箱小写规范化");
    assert!(!c.has_pgp_key);
    // 非法邮箱拒绝
    assert!(core.upsert_contact(account_id, "not-an-email".into(), None).await.is_err());

    // 录入公钥（粘贴 .asc 文本形态）
    let key_b = core
        .pgp_generate_keypair("bob@example.com".into(), "Bob".into(), String::new())
        .expect("gen B");
    let c2 = core.set_contact_pgp_key(c.id, key_b.public_armored.clone()).await.expect("set key");
    assert!(c2.has_pgp_key, "徽章点亮");
    assert_eq!(c2.pgp_fingerprint.as_deref(), Some(key_b.fingerprint.as_str()));
    // 畸形 armor 拒绝
    assert!(core.set_contact_pgp_key(c.id, "garbage".into()).await.is_err());
    // 钥匙环双写生效（加密匹配通道：按邮箱查）
    let check = core
        .check_recipients_encryptable(account_id, vec!["BOB@example.com".into()])
        .await
        .expect("check");
    assert!(check.all_covered, "联系人录入后收件人可加密（大小写不敏感）");
    // 清单
    let list = core.list_contacts(account_id).await.expect("list");
    assert_eq!(list.len(), 1);
    assert!(list[0].has_pgp_key);
    // 删除
    core.delete_contact(c.id).await.expect("delete");
    assert!(core.list_contacts(account_id).await.unwrap().is_empty());
    assert!(core.delete_contact(c.id).await.is_err(), "重复删除 NotFound");
    let _ = Mutex::new(());
}

/// ②加密发送：自发自收（给自己发=有自己公钥）→ RFC 3156 密文 + 自动随签；
/// 无公钥收件人 → allow_plaintext 明文 / reject 拒绝；check_recipients 预检口径一致。
#[tokio::test(flavor = "multi_thread")]
async fn w26_encrypted_send_and_policy() {
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("send");
    let core = JmailCore::new(
        std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned(),
        dir.clone(),
        Some("主密码".into()),
    )
    .expect("new core");
    let account_id = core.add_account(account_cfg(smtp.addr.port()), "pw123".into()).await.expect("add");

    // 自建密钥对 + 私钥入库（无口令 → 自动随签）+ 自己入联系人
    let key_me = core
        .pgp_generate_keypair("me@local.test".into(), "测试人".into(), String::new())
        .expect("gen me");
    core.pgp_store_secret_key("me@local.test".into(), key_me.secret_armored.clone()).await.expect("store secret");
    let me_contact = core
        .upsert_contact(account_id, "me@local.test".into(), Some("我".into()))
        .await
        .expect("contact me");
    core.set_contact_pgp_key(me_contact.id, key_me.public_armored.clone()).await.expect("link key");

    // 加密自发自收 → sent；回执标注加密+签名
    let r = core.send_mail(compose(account_id, "me@local.test", "加密自发自收", true)).await.expect("send enc");
    assert_eq!(r.state, "sent", "detail: {} {}", r.detail, r.state);
    assert!(r.detail.contains("端到端加密"), "回执标注加密: {}", r.detail);
    assert!(r.detail.contains("已随附签名"), "无口令私钥自动签名: {}", r.detail);
    let item = core.get_outbox_item(r.outbox_id).await.expect("item");
    assert_eq!(item.state, "sent");

    // 发送产物（outbox MIME）确为 RFC 3156 multipart/encrypted + 内层 Message-ID 保留
    {
        let db = core.db();
        let s = db.lock().unwrap();
        let o = s.get_outbox(r.outbox_id).unwrap().expect("outbox row");
        let mime = String::from_utf8_lossy(&core.blob().read(&o.mime_ref).unwrap()).into_owned();
        assert!(mime.contains("multipart/encrypted"), "外层形态: {mime}");
        assert!(mime.contains("application/pgp-encrypted"));
        assert!(mime.contains("BEGIN PGP MESSAGE"));
        assert!(jmail_crypto::pgp::looks_like_pgp_message(&mime));
    }

    // 无公钥收件人：默认 allow_plaintext → 明文发送
    assert_eq!(core.get_pgp_missing_key_policy().await.unwrap(), "allow_plaintext");
    let r2 = core
        .send_mail(compose(account_id, "nobody@x.test", "缺钥明文", true))
        .await
        .expect("send plaintext fallback");
    assert_eq!(r2.state, "sent");
    assert!(r2.detail.contains("明文发送") && r2.detail.contains("nobody@x.test"), "回执注明缺钥: {}", r2.detail);
    // 策略 reject → 拒绝
    core.set_pgp_missing_key_policy("reject".into()).await.expect("policy");
    assert!(core.send_mail(compose(account_id, "nobody@x.test", "被拒", true)).await.is_err());
    core.set_pgp_missing_key_policy("allow_plaintext".into()).await.expect("policy back");

    // check_recipients 预检口径（混合：1 有 1 无）
    let check = core
        .check_recipients_encryptable(account_id, vec!["me@local.test".into(), "ghost@y.z".into()])
        .await
        .expect("check mixed");
    assert!(!check.all_covered);
    assert_eq!(check.covered, vec!["me@local.test".to_string()]);
    assert_eq!(check.missing, vec!["ghost@y.z".to_string()]);

    // 导出/导入往返指纹一致（验收③ core 侧锚定）
    let exported = core.pgp_export_public_key("me@local.test".into()).await.expect("export");
    assert_eq!(exported.fingerprint, key_me.fingerprint);
    let (norm, fp2) = jmail_crypto::pgp::import_public_key_normalized(&exported.key_armored).unwrap();
    assert_eq!(fp2, key_me.fingerprint);
    assert_eq!(norm, exported.key_armored);
}

const INNER_MIME: &str = "From: Bob <bob@local.test>\r\nTo: me <me@local.test>\r\nSubject: 机密报价\r\nMessage-ID: <w26@local.test>\r\n\r\n机密正文内容 hello secret 42.";

/// ③解密阅读：模拟收件入库加密邮件 → get_message 自动解密正文可见 + 签名徽章 verified；
/// 口令保护私钥 → pgp_locked → decrypt_message(口令) 解锁；④错误私钥/口令拒绝。
#[tokio::test(flavor = "multi_thread")]
async fn w26_decrypt_read_and_badges() {
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir("read");
    let core = JmailCore::new(
        std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned(),
        dir.clone(),
        Some("主密码".into()),
    )
    .expect("new core");
    let account_id = core.add_account(account_cfg(smtp.addr.port()), "pw123".into()).await.expect("add");

    let key_me = core
        .pgp_generate_keypair("me@local.test".into(), "测试人".into(), String::new())
        .expect("gen me");
    core.pgp_store_secret_key("me@local.test".into(), key_me.secret_armored).await.expect("store");

    // 口令保护发件方（Bob）+ 公钥入我联系人
    let key_bob = core
        .pgp_generate_keypair("bob@local.test".into(), "Bob".into(), "bobpw".into())
        .expect("gen bob");
    let bob_contact = core
        .upsert_contact(account_id, "bob@local.test".into(), Some("Bob".into()))
        .await
        .expect("contact");
    core.set_contact_pgp_key(bob_contact.id, key_bob.public_armored.clone()).await.expect("link");

    // Bob → 我：加密+签名（无口令收件私钥 → 打开自动解密）
    let armor = jmail_crypto::pgp::encrypt_text_multi(
        &[key_me.public_armored.clone()],
        INNER_MIME,
        Some(&key_bob.secret_armored),
        "bobpw",
    )
    .expect("encrypt");
    let outer = jmail_crypto::pgp::wrap_rfc3156_multipart(INNER_MIME, &armor);
    let msg_id = insert_incoming(&core, account_id, 1001, "<w26@local.test>", &outer);

    // 打开即自动解密（正文可见 + 签名徽章 verified ✓）
    let detail = core.get_message(msg_id).await.expect("get_message");
    assert!(detail.is_encrypted, "加密标记");
    assert!(!detail.pgp_locked, "无口令私钥自动解锁");
    let body = detail.pgp_body_text.as_deref().expect("自动解密正文可见");
    assert!(body.contains("机密正文内容 hello secret 42."), "解密正文: {body}");
    assert_eq!(detail.pgp_signature_state.as_deref(), Some("verified"), "签名徽章 ✓");
    assert!(detail.pgp_signer_fingerprint.is_some());

    // 显式 decrypt_message 通道一致
    let dec = core.decrypt_message(msg_id, String::new()).await.expect("decrypt_message");
    assert_eq!(dec.signature_state, "verified");
    assert!(dec.body_text.contains("hello secret 42."));
    assert_eq!(dec.subject.as_deref(), Some("机密报价"));

    // 错误私钥拒绝（验收④）：me@local.test 行的私钥换成 Carol 的 → 与密文不匹配 → 拒绝
    let key_c = core
        .pgp_generate_keypair("carol@local.test".into(), "Carol".into(), String::new())
        .expect("gen carol");
    core.pgp_store_secret_key("me@local.test".into(), key_c.secret_armored).await.expect("swap wrong key");
    assert!(core.decrypt_message(msg_id, String::new()).await.is_err(), "错误私钥必须拒绝");

    // 口令保护收件私钥 → pgp_locked → 正确口令解锁 + 徽章 ✓；错口令拒绝
    let key_p = core
        .pgp_generate_keypair("me@local.test".into(), "测试人 P".into(), "mypass".into())
        .expect("gen locked me");
    core.pgp_store_secret_key("me@local.test".into(), key_p.secret_armored).await.expect("store locked");
    let armor2 = jmail_crypto::pgp::encrypt_text_multi(
        &[key_p.public_armored.clone()],
        INNER_MIME,
        Some(&key_bob.secret_armored),
        "bobpw",
    )
    .expect("enc2");
    let outer2 = jmail_crypto::pgp::wrap_rfc3156_multipart(INNER_MIME, &armor2);
    let msg2 = insert_incoming(&core, account_id, 1002, "<w26b@local.test>", &outer2);
    let locked = core.get_message(msg2).await.expect("get locked");
    assert!(locked.is_encrypted && locked.pgp_locked, "口令保护 → 锁定态");
    assert!(locked.pgp_body_text.is_none());
    assert!(core.decrypt_message(msg2, "wrong".into()).await.is_err(), "错口令必须拒绝");
    let unlocked = core.decrypt_message(msg2, "mypass".into()).await.expect("unlock");
    assert!(unlocked.body_text.contains("hello secret 42."));
    assert_eq!(unlocked.signature_state, "verified", "口令解锁后徽章仍 ✓");

    // 无私钥 → 明确报错（绝不静默明文展示）——清空钥匙环私钥后再解即失败
    let key_x = core
        .pgp_generate_keypair("temp@local.test".into(), "T".into(), String::new())
        .expect("gen temp");
    core.pgp_store_secret_key("me@local.test".into(), key_x.secret_armored).await.expect("swap temp key");
    assert!(core.decrypt_message(msg_id, String::new()).await.is_err(), "换钥后旧密文必须拒绝");
    let _ = smtp;
}
