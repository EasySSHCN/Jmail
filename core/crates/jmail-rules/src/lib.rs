//! # jmail-rules
//!
//! 规则/过滤器引擎（02 §5.1 `rule` 表）：优先级排序、条件匹配、动作执行、
//! `stop_processing` 短路；trigger ∈ {incoming, manual, both}。纯本地数据，无冲突（冲突回放）。
//!
//! 相关改进 P1②（开发阶段）：过滤规则设置页 core 支撑——条件/动作集合对齐 Foxmail 语义：
//! - 条件：**发件人**（from）、**主题**（subject）、**收件人**（to）、**附件**（has_attachment）、
//!   风险位（risk_flags）；匹配方式 contains / equals / starts_with / is_set；
//! - 动作：**移动**（move_to_folder）、**标记**（mark_read/mark_starred）、**删除**（delete_local）、
//!   加标签（add_label）、通知（notify）——kind 常量见 [`action_kinds`]；
//! - 停用规则永不命中（`enabled=false` → `rule_matches` 恒 false，设置页开关语义锁定）；
//! - 命中后按动作序执行（`stop_processing` 短路后续规则）。
//! 条件/动作 JSON 载荷由 `jmail-api` 门面层序列化（`RuleConditionSpec`/`RuleActionSpec`）。

use serde::{Deserialize, Serialize};

/// 条件字段（conditions_json 数组元素）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleCondition {
    /// 匹配字段：subject | from | to | has_attachment | risk_flags
    pub field: String,
    /// 匹配方式：contains | equals | starts_with | is_set
    pub op: String,
    pub value: Option<String>,
}

/// 动作（actions_json 数组元素）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleAction {
    /// 见 [`action_kinds`] 常量。
    pub kind: String,
    /// 动作参数（如目标 folder id）。
    pub param: Option<String>,
}

/// 合法动作 kind 常量（Foxmail 语义对齐；设置页下拉/校验共用）。
pub mod action_kinds {
    /// 移动到文件夹（param = folder rowid 字符串）。
    pub const MOVE_TO_FOLDER: &str = "move_to_folder";
    /// 标记已读。
    pub const MARK_READ: &str = "mark_read";
    /// 标记星标。
    pub const MARK_STARRED: &str = "mark_starred";
    /// 加标签（param = label id）。
    pub const ADD_LABEL: &str = "add_label";
    /// 本地删除（进回收站语义，远端留待 sync_op 回放）。
    pub const DELETE_LOCAL: &str = "delete_local";
    /// 新邮件通知。
    pub const NOTIFY: &str = "notify";

    /// 设置页合法集合（校验用）。
    pub const ALL: [&str; 6] = [
        MOVE_TO_FOLDER,
        MARK_READ,
        MARK_STARRED,
        ADD_LABEL,
        DELETE_LOCAL,
        NOTIFY,
    ];
}

/// 合法条件字段/op 集合（设置页校验用）。
pub mod condition_fields {
    pub const SUBJECT: &str = "subject";
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
    pub const HAS_ATTACHMENT: &str = "has_attachment";
    pub const RISK_FLAGS: &str = "risk_flags";
    pub const ALL: [&str; 5] = [SUBJECT, FROM, TO, HAS_ATTACHMENT, RISK_FLAGS];
    /// 文本字段（contains/equals/starts_with 适用）。
    pub const TEXT_FIELDS: [&str; 3] = [SUBJECT, FROM, TO];
    /// 布尔字段（equals "true"/"false"）。
    pub const BOOL_FIELDS: [&str; 1] = [HAS_ATTACHMENT];
    /// 位集字段（is_set）。
    pub const FLAG_FIELDS: [&str; 1] = [RISK_FLAGS];
    /// 合法 op 全集。
    pub const OPS: [&str; 4] = ["contains", "equals", "starts_with", "is_set"];
}

/// 待执行规则包（经 `jmail-api` 从 store 读出后进入本引擎）。
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedRule {
    pub id: i64,
    pub priority: i64,
    pub enabled: bool,
    pub stop_processing: bool,
    pub conditions: Vec<RuleCondition>,
    pub actions: Vec<RuleAction>,
}

/// 匹配上下文（来自已解析消息的最小投影）。
#[derive(Debug, Clone, Default)]
pub struct MatchContext {
    pub subject: Option<String>,
    pub from: Option<String>,
    /// 收件人行（to + cc 展示串；Foxmail「收件人包含」语义）。
    pub to: Option<String>,
    pub has_attachments: bool,
    pub risk_flags: i64,
}

/// 文本条件匹配（contains/equals/starts_with 统一小写不敏感）。
fn text_matches(op: &str, actual: Option<&str>, expect: Option<&str>) -> bool {
    let Some(actual) = actual else { return false };
    let expect = expect.unwrap_or("");
    if expect.is_empty() {
        return false;
    }
    let a = actual.to_lowercase();
    let e = expect.to_lowercase();
    match op {
        "contains" => a.contains(&e),
        "equals" => a == e,
        "starts_with" => a.starts_with(&e),
        _ => false,
    }
}

/// 单条件匹配。
fn condition_matches(c: &RuleCondition, ctx: &MatchContext) -> bool {
    match (c.field.as_str(), c.op.as_str()) {
        (f, "contains") if f == condition_fields::SUBJECT => {
            text_matches("contains", ctx.subject.as_deref(), c.value.as_deref())
        }
        (f, "contains") if f == condition_fields::FROM => {
            text_matches("contains", ctx.from.as_deref(), c.value.as_deref())
        }
        (f, "contains") if f == condition_fields::TO => {
            text_matches("contains", ctx.to.as_deref(), c.value.as_deref())
        }
        (f, "equals") if condition_fields::TEXT_FIELDS.contains(&f) => {
            let actual = match f {
                condition_fields::SUBJECT => ctx.subject.as_deref(),
                condition_fields::FROM => ctx.from.as_deref(),
                _ => ctx.to.as_deref(),
            };
            text_matches("equals", actual, c.value.as_deref())
        }
        (f, "starts_with") if condition_fields::TEXT_FIELDS.contains(&f) => {
            let actual = match f {
                condition_fields::SUBJECT => ctx.subject.as_deref(),
                condition_fields::FROM => ctx.from.as_deref(),
                _ => ctx.to.as_deref(),
            };
            text_matches("starts_with", actual, c.value.as_deref())
        }
        ("has_attachment", "equals") => {
            ctx.has_attachments == (c.value.as_deref().map(str::trim) == Some("true"))
        }
        ("risk_flags", "is_set") => ctx.risk_flags != 0,
        _ => false, // 未知条件不匹配（宁缺勿滥）
    }
}

/// 评估单条规则是否命中（全部条件 AND）。
pub fn rule_matches(rule: &LoadedRule, ctx: &MatchContext) -> bool {
    rule.enabled && rule.conditions.iter().all(|c| condition_matches(c, ctx))
}

/// 按优先级（数值小者先）排序并依序评估，返回命中规则的 id 序列；
/// `stop_processing` 命中后短路。
pub fn evaluate(rules: &mut [LoadedRule], ctx: &MatchContext) -> Vec<i64> {
    rules.sort_by_key(|r| r.priority);
    let mut hit = Vec::new();
    for r in rules.iter() {
        if rule_matches(r, ctx) {
            hit.push(r.id);
            if r.stop_processing {
                break;
            }
        }
    }
    hit
}

/// 免费档**规则条数**上限（01 §4.1「规则：10 条、单条件单动作」——把商业边界落成 core 常量，
/// 使"免费 10 条"可判定、可测试；VIP → 不限）。
///
/// 计数口径：**全局（跨账户累计）**——判界取 `jmail-store::count_rules_all()`（全库 `COUNT(*)`），
/// 多账户不能逐账户绕过（相关改进 已实施；此前"按账户计数"的口径缺口已闭合）。
/// 注意 `jmail-store::list_rules(account_id)` 是**单账户清单**口径，仅供设置页展示，勿用于判界。
pub const FREE_RULE_LIMIT: i64 = 10;

/// 有效规则上限：VIP → `-1`（不限），否则 `free_limit`。
///
/// 与账户上限（`jmail-api::effective_account_limit`）同构：`-1` 是"不限"哨兵值，
/// 因此调用方必须用 [`exceeds_rule_limit`] 判界，不要直接比大小。
pub fn effective_rule_limit(is_vip: bool, free_limit: i64) -> i64 {
    if is_vip {
        -1
    } else {
        free_limit
    }
}

/// 越界判定：`limit < 0` 表示不限，恒不越界；否则"已有条数 ≥ 上限"即越界。
pub fn exceeds_rule_limit(existing: i64, limit: i64) -> bool {
    limit >= 0 && existing >= limit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: i64, prio: i64, cond_field: &str, value: Option<&str>) -> LoadedRule {
        LoadedRule {
            id,
            priority: prio,
            enabled: true,
            stop_processing: false,
            conditions: vec![RuleCondition {
                field: cond_field.into(),
                op: "contains".into(),
                value: value.map(Into::into),
            }],
            actions: vec![RuleAction { kind: "mark_read".into(), param: None }],
        }
    }

    #[test]
    fn contains_is_case_insensitive() {
        let ctx = MatchContext {
            subject: Some("发票 INVOICE 2026".into()),
            ..Default::default()
        };
        assert!(rule_matches(&rule(1, 1, "subject", Some("invoice")), &ctx));
    }

    #[test]
    fn priority_order_and_short_circuit() {
        let mut rules = vec![rule(2, 5, "subject", Some("zzz")), rule(1, 1, "subject", Some("发票"))];
        rules[0].stop_processing = false;
        let ctx = MatchContext { subject: Some("发票".into()), ..Default::default() };
        assert_eq!(evaluate(&mut rules, &ctx), vec![1]);
    }

    #[test]
    fn disabled_rule_never_matches() {
        let mut r = rule(9, 0, "from", Some("a@b.c"));
        r.enabled = false;
        let ctx = MatchContext { from: Some("a@b.c".into()), ..Default::default() };
        assert!(!rule_matches(&r, &ctx));
    }

    // ── 相关改进 P1②：Foxmail 语义补全 ────────────────────────────────

    /// 发件人 equals/starts_with（设置页条件下拉三方式）。
    #[test]
    fn from_equals_and_starts_with() {
        let ctx = MatchContext { from: Some("张三 <zhangsan@example.test>".into()), ..Default::default() };
        let mut r = rule(1, 1, "from", Some("zhangsan@example.test"));
        r.conditions[0].op = "equals".into();
        assert!(!rule_matches(&r, &ctx), "equals 是全串等值（展示串≠地址）");
        r.conditions[0].value = Some("张三 <zhangsan@example.test>".into());
        assert!(rule_matches(&r, &ctx));
        r.conditions[0].op = "starts_with".into();
        r.conditions[0].value = Some("张三".into());
        assert!(rule_matches(&r, &ctx));
    }

    /// 主题 equals/starts_with。
    #[test]
    fn subject_equals_and_starts_with() {
        let ctx = MatchContext { subject: Some("Re: 报价单".into()), ..Default::default() };
        let mut r = rule(1, 1, "subject", Some("Re:"));
        r.conditions[0].op = "starts_with".into();
        assert!(rule_matches(&r, &ctx));
        r.conditions[0].op = "equals".into();
        assert!(!rule_matches(&r, &ctx));
        r.conditions[0].value = Some("RE: 报价单".into());
        assert!(rule_matches(&r, &ctx), "equals 小写不敏感");
    }

    /// 收件人条件（to + cc 合流展示串）。
    #[test]
    fn to_contains_matches_recipient_line() {
        let ctx = MatchContext { to: Some("a@x.com, b@y.cn".into()), ..Default::default() };
        assert!(rule_matches(&rule(1, 1, "to", Some("b@y.cn")), &ctx));
        assert!(!rule_matches(&rule(2, 1, "to", Some("c@z.com")), &ctx));
    }

    /// 附件布尔条件 true/false 双态 + 空值不匹配。
    #[test]
    fn has_attachment_true_false_and_empty() {
        let eq = |v: Option<&str>| {
            let mut r = rule(1, 1, "has_attachment", v);
            r.conditions[0].op = "equals".into();
            r
        };
        let with = MatchContext { has_attachments: true, ..Default::default() };
        let without = MatchContext { has_attachments: false, ..Default::default() };
        assert!(rule_matches(&eq(Some("true")), &with));
        assert!(!rule_matches(&eq(Some("true")), &without));
        assert!(rule_matches(&eq(Some("false")), &without));
        let mut empty = eq(None);
        empty.conditions[0].value = Some("  ".into());
        assert!(!rule_matches(&empty, &with));
    }

    /// 多条件 AND（发件人 + 附件）。
    #[test]
    fn multiple_conditions_are_and() {
        let mut r = rule(1, 1, "from", Some("boss@corp.com"));
        r.conditions.push(RuleCondition {
            field: "has_attachment".into(),
            op: "equals".into(),
            value: Some("true".into()),
        });
        let hit = MatchContext { from: Some("boss@corp.com".into()), has_attachments: true, ..Default::default() };
        let miss = MatchContext { from: Some("boss@corp.com".into()), has_attachments: false, ..Default::default() };
        assert!(rule_matches(&r, &hit));
        assert!(!rule_matches(&r, &miss));
    }

    /// 动作/条件常量集（设置页校验契约）。
    #[test]
    fn action_and_condition_catalogs() {
        assert_eq!(action_kinds::ALL.len(), 6);
        assert_eq!(condition_fields::ALL.len(), 5);
        assert_eq!(condition_fields::TEXT_FIELDS.len(), 3);
        assert_eq!(condition_fields::OPS.len(), 4);
    }

    /// 商业边界门禁：常量值 + 三态判定（01 §4.1 免费 10 条 / VIP 不限）。
    #[test]
    fn free_rule_limit_gate() {
        // 常量口径：免费 10 条（改值必须同步方案 §4.1 与核实表）
        assert_eq!(FREE_RULE_LIMIT, 10);
        // 免费：0..9 允许，10 起越界
        assert!(!exceeds_rule_limit(0, FREE_RULE_LIMIT));
        assert!(!exceeds_rule_limit(9, FREE_RULE_LIMIT));
        assert!(exceeds_rule_limit(10, FREE_RULE_LIMIT));
        assert!(exceeds_rule_limit(11, FREE_RULE_LIMIT));
        // VIP：-1 哨兵 = 不限
        assert_eq!(effective_rule_limit(true, FREE_RULE_LIMIT), -1);
        assert!(!exceeds_rule_limit(0, -1));
        assert!(!exceeds_rule_limit(9_999, -1));
        // 免费档返回值直通
        assert_eq!(effective_rule_limit(false, FREE_RULE_LIMIT), FREE_RULE_LIMIT);
    }
}
