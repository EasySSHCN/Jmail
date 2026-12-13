//! R-20261213-001：免费档规则上限 = **全局（跨账户累计）**计数（api 门面接线段）。
//!
//! 行为判据（验收口径）：3 个账户各建 3 条（共 9，逐账户看都远未到 10）→ 第 10 条允许
//! → 第 11 条被拒，且拒绝文案指明"总数上限 / 含所有账户"。
//! 旧实现用 `list_rules(account_id).len()` 判界，本用例前 9 条之后每账户仍只有 3 条，
//! 会一路放行到第 12 条——本用例即为该绕过路径的回归锁。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_r001_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(email: &str) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: email.into(),
        display_name: Some("规则上限测试".into()),
        color: None,
        imap_host: Some("IMAP_HOST".into()),
        imap_port: Some(1),
        imap_security: Some(Security::None),
        smtp_host: Some("SMTP_HOST".into()),
        smtp_port: Some(1),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

fn rule_input(account_id: i64, name: &str) -> RuleInput {
    RuleInput {
        account_id: Some(account_id),
        name: name.into(),
        priority: 1,
        trigger: "incoming".into(),
        conditions: vec![RuleConditionSpec {
            field: "from".into(),
            op: "contains".into(),
            value: Some("boss@corp.com".into()),
        }],
        actions: vec![RuleActionSpec { kind: "mark_read".into(), param: None }],
        stop_processing: false,
    }
}

/// 3 账户 × 3 条 = 9 → 第 10 条允许 → 第 11 条被拒（跨账户累计生效）。
#[tokio::test(flavor = "multi_thread")]
async fn rule_limit_counts_rules_across_all_accounts() {
    let dir = temp_dir("limit");
    let core = JmailCore::new_ephemeral(dir).expect("ephemeral core");

    let mut accs = Vec::new();
    for i in 0..3 {
        let acc = core
            .add_account(account_cfg(&format!("u{i}@local.test")), "pw123".into())
            .await
            .expect("add_account");
        accs.push(acc);
    }

    // 免费档上限 = 10（常量同源；若被改则用例失败，与 jmail-rules 门禁对齐）
    let limit = core.effective_rule_limit().await;
    assert_eq!(limit, jmail_rules::FREE_RULE_LIMIT, "免费档上限取常量 {limit}");
    assert_eq!(limit, 10);

    // ① 3 账户各 3 条 = 9：全部允许（旧按账户实现同样允许——这正是绕过的前提）
    for (i, acc) in accs.iter().enumerate() {
        for n in 0..3 {
            core.create_rule(rule_input(*acc, &format!("acc{i}-rule{n}")))
                .await
                .unwrap_or_else(|e| panic!("前 9 条应全部允许（acc{i} rule{n}）：{e}"));
        }
        // 单账户口径仍是 3 条（每账户单独看均"未越界"）
        assert_eq!(core.list_rules(Some(*acc)).await.unwrap().len(), 3);
    }

    // ② 第 10 条：全局 9 < 10 → 允许（挂在第 2 个账户上）
    let tenth = core
        .create_rule(rule_input(accs[1], "第 10 条"))
        .await
        .expect("全局第 10 条应允许");
    assert!(tenth.id > 0);

    // ③ 第 11 条：全局 10 ≥ 10 → 拒绝（换到第 3 个账户也拒，证明不再按账户判界）
    let err = core
        .create_rule(rule_input(accs[2], "第 11 条"))
        .await
        .expect_err("全局第 11 条必须被拒");
    let msg = err.to_string();
    assert!(msg.contains("免费版规则总数上限"), "文案须点明总数上限：{msg}");
    assert!(msg.contains("含所有账户"), "文案须点明跨账户口径：{msg}");
    assert!(msg.contains("10"), "文案含上限数值：{msg}");
    assert!(msg.contains("激活 VIP"), "文案含解除路径：{msg}");
    // 拒绝时未落库：全局仍是 10 条、第 3 账户仍是 3 条
    assert_eq!(core.list_rules(Some(accs[2])).await.unwrap().len(), 3);
    assert_eq!(core.list_rules(None).await.unwrap().len(), 0, "全局规则行为 0（未误建）");
}
