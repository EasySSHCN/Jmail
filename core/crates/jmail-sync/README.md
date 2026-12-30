# jmail-sync

**职责**：同步引擎——增量同步主循环（CONDSTORE/QRESYNC 优先，退化 UID 窗口 + 标志校正，设计决策）、`sync_op` 队列回放、IDLE 实时通道（29 分钟主动重连）、UIDVALIDITY generation 切换（旧代只读 30 天）、冲突策略落地（设计决策）、退避与批次控制。

**边界**：
- 只依赖 `jmail-model`（M0）；开发阶段 起经 `jmail-protocol::MailProvider` 上推、经 `jmail-store` 落库，tokio 运行时核心自管（02 §1.1）。
- 每账户单飞行互斥；批次 500；重试 ≤5 次后进 failed 队列。

**不得做什么**（规范）：
- 不得直连网络（协议细节全在 `jmail-protocol`）。
- 不得写 SQL（存储细节全在 `jmail-store`）。
- 草稿冲突禁止自动覆盖——保留双份并标记"冲突副本"（设计决策）。
- 不得跳过 `sync_op` 先落队列再上推的顺序（断线可恢复，借鉴 03⑦-6）。
