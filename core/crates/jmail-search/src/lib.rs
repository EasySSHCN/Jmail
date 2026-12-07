//! # jmail-search
//!
//! FTS5 查询语法解析与搜索入口（D-04）：把用户查询编译为 FTS5 MATCH 表达式。
//! 性能门禁：10 万封搜索 P95 ≤ 100ms（01 M1 硬指标；SQLCipher 开启同门槛，07 §10.3）。
//!
//! 分词器：`jmail` 自定义分词器（ASCII unicode61 规则 + CJK jieba 切词 + bigram 兜底）
//! 于 M1 注册（07 §12），M0 验证 FTS5 模块在 SQLCipher 构建中可用（见 jmail-store 测试）。

/// 一次搜索命中（列表投影；正文命中给 snippet）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub message_id: i64,
    pub thread_id: i64,
    pub subject: Option<String>,
    pub snippet: Option<String>,
    pub received_at: i64,
}

use serde::{Deserialize, Serialize};

/// 用户查询 → FTS5 MATCH 片段的编译器（M0：引号包裹 + 转义；M1：字段语法 `from:xx subject:yy`）。
pub struct QueryCompiler;

impl QueryCompiler {
    /// 把裸词编译成安全的 FTS5 字符串短语（防语法注入：双引号转义 + 整体引号包裹）。
    pub fn compile_phrase(raw: &str) -> String {
        let escaped = raw.replace('"', "\"\"");
        format!("\"{}\"", escaped)
    }

    /// 多词 AND 组合（空格分隔 → AND 语义）。
    pub fn compile_and(raw_terms: &[&str]) -> String {
        raw_terms
            .iter()
            .filter(|t| !t.is_empty())
            .map(|t| Self::compile_phrase(t))
            .collect::<Vec<_>>()
            .join(" AND ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_escapes_quotes() {
        assert_eq!(QueryCompiler::compile_phrase("invoi\"ce"), "\"invoi\"\"ce\"");
    }

    #[test]
    fn and_combination() {
        let q = QueryCompiler::compile_and(&["发票", "2026"]);
        assert_eq!(q, "\"发票\" AND \"2026\"");
        assert_eq!(QueryCompiler::compile_and(&["", "x"]), "\"x\"");
    }
}
