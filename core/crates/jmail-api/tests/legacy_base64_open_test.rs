//! R-20261219（项目负责人 0.8.17 现场）：升级后只打开应用（不点「收取」/不跑 full_sync）
//! 时，存量裸 base64 正文本应由 core 打开迁移链离线修复。
//!
//! 复现 项目负责人 现场两封同款形态（cto@6xm.net INBOX UID 626/627）：
//! ① 长中文简报 base64（76 列 CRLF 折行）② 48 字符单行自寄件 base64。
//! 0.8.17：`JmailCore::new` 只跑 migrate_legacy_bodies/css_residue → 正文仍 base64（FAIL）。
//! 修复后：`JmailCore::new` 跑 migrate_legacy_base64_bodies → 正文解码（PASS）。
use base64::Engine as _;
use jmail_api::JmailCore;
use jmail_crypto::keystore::PortableStore;
use jmail_model::{AuthType, FetchState, Provider, Security};
use jmail_store::{InsertOutcome, NewAccountInput, NewMessage, Store};

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_b64_open_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

#[test]
fn reopen_core_heals_legacy_base64_bodies_without_sync() {
    let dir = temp_dir("lb_fixture");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let pw = "主密码-b64-rc";
    // 首次打开：建库 + secrets.enc（0.8.17 状态）
    {
        let core = JmailCore::new(db_path.clone(), dir.clone(), Some(pw.into())).expect("new core");
        drop(core);
    }
    let key = PortableStore::unlock(&dir, pw).expect("unlock secrets").db_key().expect("db key");
    let key_hex = hex::encode(&key);

    // ① 长中文正文 base64，76 列 CRLF 折行（项目负责人 现场 UID 626 形态）
    let mut raw = String::new();
    for i in 0..40 {
        raw.push_str(&format!("【每日简报 {i}】会话数 51 个，计费口径合计 7,407 tokens。\n"));
    }
    let one = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
    let wrapped: String = one
        .as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join("\r\n");
    // ② 项目负责人 现场 UID 627 同款自寄件
    let selfsend = "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=".to_string();

    let (m1, m2) = {
        let store = Store::open(std::path::Path::new(&db_path), &key_hex).expect("open store");
        let acc = store
            .insert_account(&NewAccountInput {
                uuid: jmail_model::new_ulid(),
                provider: Provider::Imap,
                auth_type: AuthType::Password,
                email: "cto@local.test".into(),
                imap_host: Some("IMAP_HOST".into()),
                imap_port: Some(993),
                imap_security: Some(Security::None),
                cred_ref: "cred:cto".into(),
                sync_window_days: 90,
                ..Default::default()
            })
            .expect("account");
        let inbox = store
            .upsert_folder(acc, "INBOX", "收件箱", Some(jmail_model::SpecialUse::Inbox), 0)
            .unwrap();
        let mut ids = Vec::new();
        for (i, body) in [wrapped.clone(), selfsend.clone()].iter().enumerate() {
            let m = NewMessage {
                uuid: jmail_model::new_ulid(),
                account_id: acc,
                folder_id: inbox,
                uid: 626 + i as i64,
                uidvalidity: 1,
                message_id: format!("<lb-b64-{i}@local.test>"),
                subject: Some(format!("项目负责人 现场形态 {i}")),
                from_text: "ad@local.test".into(),
                body_text: body.clone(),
                fetch_state: FetchState::Full,
                ..Default::default()
            };
            match store.insert_message(&m).unwrap() {
                InsertOutcome::Inserted(id) => ids.push(id),
                other => panic!("期望新插入，得到 {other:?}"),
            }
        }
        (ids[0], ids[1])
    };

    // 模拟 项目负责人 0.8.17 旧库状态：旧版从未写过 `legacy_base64_local_decode` 键
    // （首次建库 open 时新迁移已空跑置 v1，这里删键还原升级前库形态）。
    {
        let conn = jmail_store::open_encrypted(std::path::Path::new(&db_path), &key_hex).expect("raw open");
        let n = conn
            .execute("DELETE FROM meta WHERE key = 'legacy_base64_local_decode'", [])
            .expect("delete new meta");
        assert_eq!(n, 1, "测试前置：旧库不应有 legacy_base64_local_decode");
    }

    // 模拟 项目负责人 0.8.17：升级后重新打开 core（不点收取/不跑 full_sync）
    {
        let core = JmailCore::new(db_path.clone(), dir.clone(), Some(pw.into())).expect("reopen core");
        drop(core);
    }

    // 回读 DB：两封都应已离线解码
    let store = Store::open(std::path::Path::new(&db_path), &key_hex).expect("open store after");
    let got1 = store.get_message(m1).unwrap().unwrap();
    assert_eq!(got1.body_text, raw, "UID626 形态长中文 base64 应在 core 打开时解码");
    assert!(got1.snippet_text.contains("每日简报"), "snippet 应重算: {}", got1.snippet_text);
    let got2 = store.get_message(m2).unwrap().unwrap();
    assert_eq!(
        got2.body_text, "worker6 self-send verification body",
        "UID627 形态自寄件应在 core 打开时解码"
    );
    assert!(got2.snippet_text.contains("worker6 self-send"));
    assert!(store
        .list_legacy_base64_body_candidates(got1.account_id)
        .unwrap()
        .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
