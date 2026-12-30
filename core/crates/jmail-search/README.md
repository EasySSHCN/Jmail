# jmail-search

**职责**：FTS5 查询语法解析与搜索入口——用户查询 → 安全 MATCH 表达式编译（防语法注入）、字段语法（`from:` / `subject:`，开发阶段）、`SearchHit` 列表投影。搜索走 `message_fts` 外部内容表（02 §5.1）。

**边界**：
- 依赖 `jmail-model` + `jmail-store`（拿连接与 FTS 表 DDL）；分词器 `jmail`（jieba + bigram 兜底）开发阶段 注册（07 §12）。
- 指标门禁：10 万封索引 ≤300MB、查询 P95 ≤100ms（设计决策；加密开启同门槛，07 §10.3）。

**不得做什么**（规范）：
- 不得把用户输入原样拼进 MATCH（必须经编译器转义/包裹，防 FTS5 语法注入）。
- 不得自建倒排索引绕开 FTS5（单一索引真源，设计决策）。
- 不得在搜索路径读 raw MIME blobs（只查 FTS 列 + snippet；正文按需经 `jmail-api`）。
