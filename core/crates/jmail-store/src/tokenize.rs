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
    // token 只含字母数字/CJK，引号包裹即安全短语
    Some(
        toks.iter()
            .map(|t| {
                if t.chars().all(|c| c.is_ascii()) {
                    format!("\"{t}\"*")
                } else {
                    format!("\"{t}\"")
                }
            })
            .collect::<Vec<_>>()
            .join(" AND "),
    )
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
}
