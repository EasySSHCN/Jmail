//! `jmail` 分词器（D-04 / 07 §12 分词方案，M1-W1 落地为**入库前预分词**）：
//!
//! - **索引侧** `tokenize_index`：ASCII 连续字母数字词（小写）+ CJK jieba 切词 + 相邻二元
//!   bigram（子串召回兜底）；
//! - **查询侧** `tokenize_query`：ASCII 词 + CJK **仅 bigram**（单字 run 取该字）——
//!   jieba 切词粒度随上下文漂移，查询侧若含词典词会与索引侧词形不一致导致漏召回；
//!   bigram 是上下文无关的连续子串指纹：文档含查询子串 ⇔ 查询全部 bigram 命中（AND 语义）；
//! - 输出：token 空格拼接进 `message.fts_tokens`（FTS5 unicode61 直读）；
//!   查询：短语引号包裹 + AND 组合（无语法注入面）。
//!
//! 选型注：rusqlite 0.32.1 无 FTS5 扩展 API（源码树无 fts5 模块），原生注册 tokenizer
//! 不可行；预分词方案 DDL 保持 `tokenize='unicode61'`，无需按连接注册、SQLCipher/ohos
//! 路径行为完全一致。已记录已知取舍：单字 CJK 查询依赖词典词命中；跨位置 bigram 偶发
//! 假阳性（罕见，可接受）；详见 docs/m1-core-report.md。

use jieba_rs::Jieba;
use once_cell::sync::Lazy;

static JIEBA: Lazy<Jieba> = Lazy::new(Jieba::new);

/// CJK 表意/音节文字范围（汉字扩展 A/B、兼容表意、假名、谚文）。
fn is_cjk(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x3400..=0x4DBF      // CJK 扩展 A
        | 0x4E00..=0x9FFF    // CJK 基本
        | 0xF900..=0xFAFF    // CJK 兼容表意
        | 0x3040..=0x30FF    // 平假名/片假名
        | 0xAC00..=0xD7AF    // 谚文音节
        | 0x20000..=0x2A6DF  // CJK 扩展 B
    )
}

fn flush_ascii(out: &mut Vec<String>, run: &mut String) {
    if !run.is_empty() {
        out.push(std::mem::take(run));
    }
}

/// CJK run → jieba 词 + bigram（索引侧）。
fn flush_cjk_index(out: &mut Vec<String>, run: &mut String) {
    if run.is_empty() {
        return;
    }
    for w in JIEBA.cut(run, false) {
        let w = w.trim();
        if !w.is_empty() {
            out.push(w.to_string());
        }
    }
    push_bigrams(out, &run.chars().collect::<Vec<_>>());
    run.clear();
}

/// CJK run → bigram（单字 run 取该字）（查询侧）。
fn flush_cjk_query(out: &mut Vec<String>, run: &mut String) {
    if run.is_empty() {
        return;
    }
    let chars: Vec<char> = run.chars().collect();
    if chars.len() == 1 {
        out.push(chars[0].to_string());
    } else {
        push_bigrams(out, &chars);
    }
    run.clear();
}

fn push_bigrams(out: &mut Vec<String>, chars: &[char]) {
    for i in 0..chars.len().saturating_sub(1) {
        let mut bg = String::with_capacity(2);
        bg.push(chars[i]);
        bg.push(chars[i + 1]);
        out.push(bg);
    }
}

/// 文本 → (ascii run / cjk run) 扫描 + 指定 CJK 刷出策略。
fn tokenize_with(text: &str, flush_cjk: fn(&mut Vec<String>, &mut String)) -> Vec<String> {
    let mut out = Vec::new();
    let mut ascii = String::new();
    let mut cjk = String::new();
    for c in text.chars() {
        if is_cjk(c) {
            flush_ascii(&mut out, &mut ascii);
            cjk.push(c);
        } else if c.is_ascii_alphanumeric() {
            flush_cjk(&mut out, &mut cjk);
            ascii.push(c.to_ascii_lowercase());
        } else {
            flush_cjk(&mut out, &mut cjk);
            flush_ascii(&mut out, &mut ascii);
        }
    }
    flush_cjk(&mut out, &mut cjk);
    flush_ascii(&mut out, &mut ascii);
    out
}

/// 索引侧分词：ASCII 词 + jieba 词 + bigram（顺序保持，可含重复）。
pub fn tokenize_index(text: &str) -> Vec<String> {
    tokenize_with(text, flush_cjk_index)
}

/// 查询侧分词：ASCII 词 + bigram（单字 run 取字）。
pub fn tokenize_query(text: &str) -> Vec<String> {
    tokenize_with(text, flush_cjk_query)
}

/// 多字段索引 token 列（空格拼接；供 `message.fts_tokens`）。
pub fn build_fts_tokens(fields: &[&str]) -> String {
    let mut all = Vec::new();
    for f in fields {
        all.extend(tokenize_index(f));
    }
    all.join(" ")
}

/// 用户查询 → FTS5 MATCH 表达式：token 短语引号包裹 AND 组合。
/// W21 R-20261204-063：ASCII token 加 FTS5 前缀限定 `"tok"*`——索引侧英文按
/// 连续字母数字整词切（namepool 是一个 token），精确短语 `"name"` 永不命中；
/// 前缀语义（以 name 开头的 token）补齐英文子串召回（name→namepool/namespace），
/// 走 FTS 索引不破 P95 门禁（LIKE '%name%' 是全表扫正文，弃用）。CJK token
/// 保持精确短语（bigram 已是上下文无关子串指纹，前缀反而破坏 AND 语义）。
/// 空/全空白查询 → None（调用方按空结果处理）。
pub fn compile_match_query(raw: &str) -> Option<String> {
    let toks = tokenize_query(raw);
    if toks.is_empty() {
        return None;
    }
    Some(token_clause(&toks))
}

/// token 表 → FTS5 布尔子句（ASCII 前缀短语 / CJK 精确短语，AND 连接）。
fn token_clause(toks: &[String]) -> String {
    toks.iter()
        .map(|t| {
            if t.chars().all(|c| c.is_ascii()) {
                format!("\"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}

// ── 搜索字段语法（from:/to:/subject:/has:/is:）──────────────────────────────
//
// 列形状遵守 ADR v0.1d/v0.1f（六列：subject / from_text UNINDEXED / recipients
// UNINDEXED / body_text UNINDEXED / snippet_text / fts_tokens）：
// - `subject:` / `from:` / `to:` 统一走「FTS 收窄候选 + 行级精确过滤」两段式：
//   ① token 子句进 MATCH（`subject`/`from_text`/`recipients` 的文本同时被预分词
//     进 `fts_tokens`，走索引不破 P95）；
//   ② 原始值保留给 store 层做行级精确判定（`listing` 语义 ⊆ 目标列）。
//   为何不用 FTS5 列限定 `subject : (…)`：`subject` 列由 unicode61 直接索引原始
//   主题文本，CJK 整段是**单个 token**（`月度报表`），而查询侧按 bigram 切
//   （`报表`/`月度`…）→ 列限定永远不命中（本仓 CJK 召回唯一正确形状是
//   `fts_tokens` 上的 bigram AND）。行级过滤补齐了「限定在 subject 列」的语义，
//   且 ASCII/CJK 行为一致。
// - `has:attachment` / `is:unread` 等 → 结构化谓词，由 store 层拼 SQL（不进 MATCH）。
//
// 未知键**必须显式报错**（需求：不得静默当普通词），错误文案携带合法键清单。

/// 搜索字段语法错误（门面映射为 JmailError::Config，文案直接示前端）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchQueryError {
    /// 查询为空（无自由词亦无字段）。
    Empty,
    /// 未知字段键（如 `cc:`、`foo:`）。
    UnsupportedKey(String),
    /// 已知键但取值非法/缺失（如 `has:`、`is:maybe`）。
    UnsupportedValue(String, String),
}

impl std::fmt::Display for SearchQueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchQueryError::Empty => write!(f, "空查询"),
            SearchQueryError::UnsupportedKey(k) => write!(
                f,
                "不支持的搜索键 {k:?}（支持: from: / to: / subject: / has:attachment / is:unread）"
            ),
            SearchQueryError::UnsupportedValue(k, v) => {
                write!(f, "搜索键 {k:?} 的取值 {v:?} 不支持")
            }
        }
    }
}

impl std::error::Error for SearchQueryError {}

/// 合法字段键（含别名）。
const KEY_FROM: &str = "from";
const KEY_TO: &str = "to";
const KEY_SUBJECT: &str = "subject";
const KEY_HAS: &str = "has";
const KEY_IS: &str = "is";

    /// 编译后的搜索查询：MATCH 表达式 + 行级过滤谓词。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompiledSearch {
    /// FTS5 MATCH 表达式（None = 纯谓词查询，无全文条件）。
    pub match_expr: Option<String>,
    /// `from:` 原始值（小写；store 层对 from_text 做行级精确包含判定）。
    pub from_terms: Vec<String>,
    /// `to:` 原始值（小写；对 recipients 行级判定）。
    pub to_terms: Vec<String>,
    /// `subject:` 原始值（store 层对 subject 列做行级精确包含判定）。
    pub subject_terms: Vec<String>,
    /// `has:attachment` / `has:none`（None = 不过滤）。
    pub has_attachment: Option<bool>,
    /// `is:unread` → true；`is:read` → false；None = 不过滤。
    pub unread_only: Option<bool>,
}

impl CompiledSearch {
    /// 是否含行级过滤谓词（store 层需要后置过滤）。
    pub fn needs_row_filter(&self) -> bool {
        !self.from_terms.is_empty()
            || !self.to_terms.is_empty()
            || !self.subject_terms.is_empty()
            || self.has_attachment.is_some()
            || self.unread_only.is_some()
    }
}

/// 查询串扫描：按空白切词，双引号内保留空格（`from:"alice smith"`）。
fn split_query_terms(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for c in raw.chars() {
        match c {
            '"' => in_quote = !in_quote,
            c if c.is_whitespace() && !in_quote => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 词 → (键, 值)；非 `key:value` 形态返回 None。
/// 判定从严：键必须是纯 ASCII 字母且长度 ≤ 16；值以 `//` 开头（`https://…`）
/// 的一律当普通词——避免 URL 被误判为键。`alice@example.com` 不含冒号，天然
/// 走普通词分支；`from:alice@example.com` 的 `@` 在值里，不影响键识别。
fn split_key_value(term: &str) -> Option<(&str, &str)> {
    let (k, v) = term.split_once(':')?;
    if k.is_empty() || k.len() > 16 || !k.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if v.starts_with("//") {
        return None;
    }
    Some((k, v))
}

/// 用户查询 → 编译结果（字段语法 + 自由词）。
///
/// 空查询 → `Err(Empty)`；未知键 → `Err(UnsupportedKey)`；已知键非法取值 →
/// `Err(UnsupportedValue)`（**不静默降级为普通词**）。
pub fn compile_search_query(raw: &str) -> Result<CompiledSearch, SearchQueryError> {
    let terms = split_query_terms(raw);
    let mut free: Vec<String> = Vec::new();
    let mut compiled = CompiledSearch::default();
    let mut any = false;
    for t in terms {
        let Some((key, value)) = split_key_value(&t) else {
            free.push(t);
            continue;
        };
        let key_l = key.to_ascii_lowercase();
        let value_trim = value.trim();
        match key_l.as_str() {
            KEY_FROM => {
                if value_trim.is_empty() {
                    return Err(SearchQueryError::UnsupportedValue(key_l, value.into()));
                }
                compiled.from_terms.push(value_trim.to_ascii_lowercase());
                any = true;
            }
            KEY_TO => {
                if value_trim.is_empty() {
                    return Err(SearchQueryError::UnsupportedValue(key_l, value.into()));
                }
                compiled.to_terms.push(value_trim.to_ascii_lowercase());
                any = true;
            }
            KEY_SUBJECT => {
                if value_trim.is_empty() {
                    return Err(SearchQueryError::UnsupportedValue(key_l, value.into()));
                }
                compiled.subject_terms.push(value_trim.to_string());
                any = true;
            }
            KEY_HAS => match value_trim.to_ascii_lowercase().as_str() {
                "attachment" | "attachments" => {
                    compiled.has_attachment = Some(true);
                    any = true;
                }
                "none" | "noattachment" => {
                    compiled.has_attachment = Some(false);
                    any = true;
                }
                other => return Err(SearchQueryError::UnsupportedValue(key_l, other.into())),
            },
            KEY_IS => match value_trim.to_ascii_lowercase().as_str() {
                "unread" => {
                    compiled.unread_only = Some(true);
                    any = true;
                }
                "read" => {
                    compiled.unread_only = Some(false);
                    any = true;
                }
                other => return Err(SearchQueryError::UnsupportedValue(key_l, other.into())),
            },
            _ => return Err(SearchQueryError::UnsupportedKey(key_l)),
        }
    }
    if !any && free.is_empty() {
        return Err(SearchQueryError::Empty);
    }
    // 子句装配：自由词 AND from/to/subject 的 token 宽匹配（行级精确过滤在 store 层）
    let mut clauses: Vec<String> = Vec::new();
    if !free.is_empty() {
        let toks = tokenize_query(&free.join(" "));
        if !toks.is_empty() {
            clauses.push(token_clause(&toks));
        }
    }
    for term in compiled
        .from_terms
        .iter()
        .chain(compiled.to_terms.iter())
        .chain(compiled.subject_terms.iter())
    {
        let toks = tokenize_query(term);
        if !toks.is_empty() {
            clauses.push(token_clause(&toks));
        }
    }
    compiled.match_expr = if clauses.is_empty() {
        None
    } else {
        Some(clauses.join(" AND "))
    };
    Ok(compiled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_words_lowercased() {
        assert_eq!(tokenize_index("Hello Jmail 2026!"), vec!["hello", "jmail", "2026"]);
        assert_eq!(tokenize_query("Hello Jmail"), vec!["hello", "jmail"]);
    }

    #[test]
    fn cjk_index_has_words_and_bigrams() {
        let toks = tokenize_index("验证码");
        assert!(toks.contains(&"验证".to_string()), "{toks:?}");
        assert!(toks.contains(&"证码".to_string()), "{toks:?}");
    }

    #[test]
    fn cjk_query_is_bigram_only() {
        let toks = tokenize_query("验证码");
        // 只允许 bigram（上下文无关召回）
        assert_eq!(toks, vec!["验证".to_string(), "证码".to_string()], "{toks:?}");
        assert_eq!(tokenize_query("查"), vec!["查".to_string()]);
    }

    #[test]
    fn substring_semantics_contiguous_only() {
        let doc = build_fts_tokens(&["验证代码"]);
        let q = compile_match_query("验证码").unwrap();
        let doc_has = |t: &str| doc.split(' ').any(|tok| tok == t);
        // 文档 token 无 '证码' → 不命中（正确的非子串负例）
        assert!(!doc_has("证码"), "{doc:?}");
        assert!(q.contains("\"证码\""), "{q:?}");
        // 命中正例：文档含 '验证码' → 全部 query bigram 存在
        let doc2 = build_fts_tokens(&["您的验证码是482913"]);
        let has = |t: &str| doc2.split(' ').any(|tok| tok == t);
        assert!(has("验证") && has("证码"), "{doc2:?}");
    }

    #[test]
    fn mixed_text_tokenized() {
        let toks = tokenize_index("您的 invoice 已开票");
        assert!(toks.contains(&"invoice".to_string()));
        assert!(toks.iter().any(|t| t.contains('开')));
    }

    #[test]
    fn empty_query_yields_none() {
        assert!(compile_match_query("").is_none());
        assert!(compile_match_query("   !!!").is_none());
    }

    #[test]
    fn tokens_never_contain_quote() {
        let toks = tokenize_index("a\"b 引\"号");
        assert!(toks.iter().all(|t| !t.contains('"')));
    }

    #[test]
    fn build_fts_tokens_joins_fields() {
        let s = build_fts_tokens(&["欢迎", "hello"]);
        assert!(s.contains("hello"));
        assert!(s.split(' ').count() >= 3, "{s:?}");
    }

    // ── W21（R-20261204-063）：英文前缀查询 ─────────────────────────────────

    /// ASCII token → 前缀短语；CJK token → 精确短语；多词 AND 保持。
    #[test]
    fn r063_ascii_tokens_are_prefix_queries() {
        assert_eq!(compile_match_query("name").unwrap(), "\"name\"*");
        assert_eq!(
            compile_match_query("name pool").unwrap(),
            "\"name\"* AND \"pool\"*"
        );
        // CJK 不变（bigram 精确短语）
        assert_eq!(compile_match_query("验证码").unwrap(), "\"验证\" AND \"证码\"");
        // 中英混合：各自策略
        assert_eq!(
            compile_match_query("name 验证").unwrap(),
            "\"name\"* AND \"验证\""
        );
    }

    /// 子串语义（FTS5 层）：文档 token namepool 被前缀查询 name 命中（内存 FTS
    /// 真库验证，行为等价于快照库实证 `"name"*=1 / `"name"`=0）。
    #[test]
    fn r063_prefix_matches_word_prefix_token_in_fts() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(body, tokenize='unicode61');
             INSERT INTO t(rowid, body) VALUES (1, 'namepool');",
        )
        .unwrap();
        let exact: i64 = conn
            .query_row("SELECT COUNT(*) FROM t WHERE t MATCH ?1", ["\"name\""], |r| r.get(0))
            .unwrap();
        let prefix: i64 = conn
            .query_row("SELECT COUNT(*) FROM t WHERE t MATCH ?1", ["\"name\"*"], |r| r.get(0))
            .unwrap();
        assert_eq!(exact, 0, "精确短语不命中整词 token（缺陷复现）");
        assert_eq!(prefix, 1, "前缀查询命中 namepool（修复语义）");
    }

    // ── 搜索字段语法（from:/to:/subject:/has:/is:）────────────────────────────

    /// `subject:` 走「token 收窄 + 行级 subject 限定」（CJK 列限定的正确形状）。
    #[test]
    fn search_subject_scopes_to_subject_column() {
        let q = compile_search_query("发票 subject:报销").unwrap();
        let expr = q.match_expr.clone().expect("expr");
        assert!(expr.contains("\"报销\""), "主题词进 MATCH: {expr}");
        assert!(!expr.contains("subject :"), "不依赖 FTS 列限定（CJK 不命中）: {expr}");
        assert!(expr.starts_with("\"发票\""), "自由词先行: {expr}");
        assert_eq!(q.subject_terms, vec!["报销".to_string()]);
        assert!(q.needs_row_filter(), "subject 需行级列限定");
    }

    /// `from:` / `to:` 既进 MATCH（fts_tokens 宽匹配）又保留原始值供行级精确过滤。
    #[test]
    fn search_from_to_keep_raw_terms_for_row_filter() {
        let q = compile_search_query("from:alice@example.com to:bob subject:报表").unwrap();
        assert!(q.needs_row_filter());
        assert_eq!(q.from_terms, vec!["alice@example.com".to_string()]);
        assert_eq!(q.to_terms, vec!["bob".to_string()]);
        let expr = q.match_expr.expect("expr");
        assert!(expr.contains("\"alice\"*"), "from token 进 MATCH: {expr}");
        assert!(expr.contains("\"bob\"*"), "to token 进 MATCH: {expr}");
        // 邮箱不被误判为 key（含 @ 的词一律普通词）
        let q2 = compile_search_query("alice@example.com").unwrap();
        assert!(q2.from_terms.is_empty());
        assert_eq!(q2.match_expr.as_deref(), Some("\"alice\"* AND \"example\"* AND \"com\"*"));
    }

    /// `has:attachment` / `has:none` / `is:unread` / `is:read` → 结构化谓词（不进 MATCH）。
    #[test]
    fn search_has_and_is_compile_to_predicates() {
        let q = compile_search_query("has:attachment").unwrap();
        assert_eq!(q.has_attachment, Some(true));
        assert!(q.match_expr.is_none(), "纯谓词查询无 MATCH: {:?}", q.match_expr);

        let q = compile_search_query("is:unread 报告").unwrap();
        assert_eq!(q.unread_only, Some(true));
        assert_eq!(q.match_expr.as_deref(), Some("\"报告\""));

        assert_eq!(compile_search_query("has:none").unwrap().has_attachment, Some(false));
        assert_eq!(compile_search_query("is:read").unwrap().unread_only, Some(false));
    }

    /// 未知键**显式报错**（不静默当普通词）；已知键非法取值同样报错。
    #[test]
    fn search_unsupported_keys_error_explicitly() {
        match compile_search_query("cc:someone") {
            Err(SearchQueryError::UnsupportedKey(k)) => assert_eq!(k, "cc"),
            other => panic!("应为 UnsupportedKey，得到 {other:?}"),
        }
        assert!(matches!(
            compile_search_query("foo:bar"),
            Err(SearchQueryError::UnsupportedKey(_))
        ));
        assert!(matches!(
            compile_search_query("has:maybe"),
            Err(SearchQueryError::UnsupportedValue(_, _))
        ));
        assert!(matches!(
            compile_search_query("is:spam"),
            Err(SearchQueryError::UnsupportedValue(_, _))
        ));
        // 错误文案带合法键清单（前端可直接展示）
        let msg = compile_search_query("cc:x").unwrap_err().to_string();
        assert!(msg.contains("from:") && msg.contains("subject:"), "{msg}");
    }

    /// 空查询 → Err(Empty)；引号值保留空格；纯空白不多算。
    #[test]
    fn search_empty_and_quoted_values() {
        assert!(matches!(compile_search_query("   "), Err(SearchQueryError::Empty)));
        assert!(matches!(compile_search_query(""), Err(SearchQueryError::Empty)));
        let q = compile_search_query("from:\"alice smith\"").unwrap();
        assert_eq!(q.from_terms, vec!["alice smith".to_string()]);
    }

    /// 兼容性：纯自由词查询与 compile_match_query 结果一致（既有行为零漂移）。
    #[test]
    fn search_free_text_matches_legacy_compilation() {
        for raw in ["name", "验证码", "name 验证"] {
            let legacy = compile_match_query(raw).unwrap();
            let compiled = compile_search_query(raw).unwrap();
            assert_eq!(compiled.match_expr.as_deref(), Some(legacy.as_str()), "raw={raw}");
            assert!(!compiled.needs_row_filter());
        }
    }
}
