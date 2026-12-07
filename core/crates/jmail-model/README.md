# jmail-model

**职责**：DTO、枚举、`SCHEMA_VERSION` 与时间/ULID 基础函数——三端唯一字段定义源（D-01、D-24）。绑定层（UniFFI Kotlin / NAPI ArkTS）由本 crate 类型推导生成，任何跨端字段变更必须先改这里。

**边界**：
- 只依赖 `serde` / `serde_json` / `ulid`（纯数据层，无 IO、无协议、无加密）。
- 被 workspace 其余 9 个 crate 依赖；自身不依赖任何兄弟 crate。

**不得做什么**（红线）：
- 不得 import IMAP/SMTP/SQL/网络相关代码（UI → core 单向依赖的起点）。
- 不得出现平台分支（Windows/Android/鸿蒙差异一律走 `jmail-platform` trait 注入，D-02）。
- 不得绕开 D-24 口径：时间非 UTC epoch ms、ID 用字符串主键、枚举非 TEXT，均视为违反。
- 会话命名禁止 `sessions`（统一 `thread`，D-24）。
