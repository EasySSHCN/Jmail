# jmail-protocol

**职责**：协议适配器 trait 层——`MailProvider`（资源 + 变更流 + 批量变更语义，设计决策）、能力位（CONDSTORE/QRESYNC/IDLE/SPECIAL-USE/UTF8=ACCEPT，设计决策）、UID 窗口拉取形状。IMAP/POP3/SMTP/Gmail API 为现有适配器；JMAP 走 feature gate 预留。

**边界**：
- 只依赖 `jmail-model`；开发阶段 起接入 `imap-proto` / `async-imap`（自建客户端状态机）、`lettre`（SMTP）、`reqwest`(rustls)（02 §1.1）。
- MIME 细节解析归 `jmail-mail`；本 crate 只产出原始信封/UID 元数据。

**不得做什么**（规范）：
- 不得在任何适配器里落库（数据回流只经 `jmail-sync`/`jmail-api`）。
- 不得使用系统 OpenSSL / 平台 TLS 栈——TLS 一律 rustls（设计决策，单一实现）。
- 不得把适配器实例暴露给 UI 层（UI → `jmail-api` 门面，架构规范）。
- JMAP 代码不得无 feature gate 编译进默认构建（设计决策 预留不露出）。
