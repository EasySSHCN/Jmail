//! R-20261213-001：免费档规则上限改为**全局（跨账户累计）**计数。
//!
//! store 层判据：`count_rules_all()` 无视 account_id 维度聚合全库规则行——
//! 3 个账户各 3 条 → 9；再加全局规则行（`account_id IS NULL`）→ 一并计入；
//! 同时证明 `list_rules(Some(acc))` 仍是**单账户**口径（3 条），二者不可互替。

use jmail_model::*;
use jmail_store::{generate_db_key_hex, NewAccountInput, Store};

fn test_store() -> Store {
    Store::open_memory(&generate_db_key_hex()).expect("加密内存库")
}

fn new_account(s: &Store, email: &str) -> i64 {
    s.insert_account(&NewAccountInput {
        uuid: new_ulid(),
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: email.to_string(),
        display_name: Some("测试账户".into()),
        imap_host: Some("IMAP_HOST".into()),
        imap_port: Some(993),
        imap_security: Some(Security::Tls),
        smtp_host: Some("SMTP_HOST".into()),
        smtp_port: Some(465),
        smtp_security: Some(Security::Tls),
        cred_ref: format!("cred:{email}"),
        sync_window_days: 90,
        ..Default::default()
    })
    .expect("insert_account")
}

fn add_rule(s: &Store, account_id: Option<i64>, name: &str) {
    s.insert_rule(
        account_id,
        name,
        1,
        true,
        "incoming",
        r#"[{"field":"from","op":"contains","value":"boss@corp.com"}]"#,
        r#"[{"kind":"mark_read","param":null}]"#,
        false,
    )
    .expect("insert_rule");
}

/// 跨账户累计：3 账户 × 3 条 = 9；`count_rules_all` = 9 而单账户口径仍是 3。
#[test]
fn count_rules_all_across_accounts() {
    let s = test_store();
    assert_eq!(s.count_rules_all().unwrap(), 0, "空库 0 条");

    let accs = [
        new_account(&s, "a1@example.test"),
        new_account(&s, "a2@example.test"),
        new_account(&s, "a3@example.test"),
    ];
    for (i, acc) in accs.iter().enumerate() {
        for n in 0..3 {
            add_rule(&s, Some(*acc), &format!("a{i}-r{n}"));
        }
    }

    // 全局口径：跨账户累计 9 条（旧"按账户"口径在此最多只看到 3 条）
    assert_eq!(s.count_rules_all().unwrap(), 9, "3 账户各 3 条 → 全局 9 条");
    // 单账户清单口径未被改变：每账户 3 条
    for acc in accs {
        assert_eq!(s.list_rules(Some(acc)).unwrap().len(), 3, "单账户仍是 3 条");
    }

    // 全局规则行（account_id IS NULL）同样计入全局计数
    add_rule(&s, None, "全局规则");
    assert_eq!(s.count_rules_all().unwrap(), 10, "全局行 +1 → 10 条");
    // 单账户清单含全局行（list_rules 语义：account_id IS NULL OR = 该账户）→ 4 条
    assert_eq!(s.list_rules(Some(accs[2])).unwrap().len(), 4, "单账户清单 = 3 本账户 + 1 全局行");
    assert_eq!(s.list_rules(None).unwrap().len(), 1, "None 只命中全局行");
}
