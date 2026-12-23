# jmail-api

**职责**：三端唯一门面（D-01/D-02）——账户/文件夹/邮件/搜索/撰写发送/规则/备份的 async 用例 + 变更事件流；UniFFI 导出面（Android Kotlin，05 §3.1）；`api_version` + `schema_version` 防错配校验（D-23）。Windows 侧以 staticlib 同进程直链（04 §2.1）。

**边界**：
- 组装层：调用 store/sync/search/rules/mail/protocol 完成用例；自身不实现协议与存储细节。
- `crate-type = ["lib", "cdylib"]`：Windows 目标后续加 staticlib 特性直链；cdylib 供绑定生成与移动端 so。
- 绑定生成：`cargo run -p jmail-api --bin uniffi-bindgen -- generate --library <cdylib> --language kotlin --out-dir bindings/android`；生成物提交 `core/bindings/`（08 §1：CI 校验同步）。

**不得做什么**（红线）：
- 不得绕过门面暴露 `jmail-store` 的 `Connection` 或任何 SQL 接口给 UI（架构红线）。
- 不得在此写平台分支（Windows/Android/鸿蒙差异在壳层，D-02）。
- ID 口径严格遵守 D-24：UniFFI 侧 i64 rowid；仅跨端持久引用用 ULID 字符串。
- 会话列表 API 统一命名 `thread`（`list_threads`），禁止 `sessions`（D-24）。
