# jmail-mail

**职责**：MIME 解析/编码（`mail-parser`，开发阶段 接入）、HTML 净化（`ammonia` 白名单管线，开发阶段 接入；净化产物仅进 sandbox iframe）、会话归并（norm_subject + participants_hash）、反钓鱼信号提取（07 §12：仿冒/Reply-To 不一致/SPF-DKIM-DMARC/链接不一致/危险附件 → `risk_flags` 位）。

**边界**：
- 只依赖 `jmail-model`（M0）；开发阶段 接入 `mail-parser` + `ammonia`（02 §1.1）。
- 输入为原始 MIME 字节/头部集合（来自 `jmail-protocol`），输出为结构化消息字段与风险位。

**不得做什么**（规范）：
- 净化输出不得含 `<script>`、事件属性、`allow-scripts`/`allow-same-origin` 的可执行面（设计决策 安全契约）。
- 远程图片引用不得被净化器直接放行——统一改写 `jmail-img://` 代理协议且默认不加载（02 §2.2 / 07 §13）。
- 不得在解析器里对网络发起任何请求（纯内存解析）。
- 风险判定不得静默丢弃——未识别信号保持 0 位并留 开发阶段 扩展位。
