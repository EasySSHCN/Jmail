# ADR v0.3a：跨端备份互导（D-23）暂缓 —— 当前仅同机恢复

> 状态：**暂缓（Deferred · 2026-12-11）**· 触发原因：独立安全复审 P1-5（备份包不含 db_key）
> 影响面：`core/crates/jmail-api`（backup/restore 门面）· 关联决策：docs/02 **D-23**（三端同一 schema / 互导）
> 登记：docs/02 §9.2 ADR 表（建议由 lead 补登一行）

## 1. 缺陷事实（复审 P1-5）

- `backup()` 打包 `jmail.db` + `blobs/` + `manifest.json`，**不含 db_key**。
- `jmail.db` 是 SQLCipher 全库加密，密钥 = 本机 `db_key`（Android/鸿蒙/Windows 各自独立生成；DPAPI 档还额外被平台密钥包装）。
- `restore()` 用**本机** `db_key` 打开源库 → 跨端备份（另一台设备/另一个平台产出的包）必然打不开。
- 旧实现的表现最差：先写库、再重开、重开失败才回滚 —— 用户只看到一句 SQLCipher 报错（"file is not a database"），既没说清是跨端问题，还白走一遍换库/回滚。

结论：docs/02 D-23 承诺的「Windows / Android / 鸿蒙互导」**当前不成立**，属于文档与实现不一致。

## 2. 为何不在本波硬做

正确实现的最小闭环是：

1. `backup` 时把 `db_key` 用**备份时主密码**经现有 KDF（Argon2id）派生的 KEK 加密，写成包内 `db_key.wrapped`；
2. `restore` 时用**当前主密码**解封源 `db_key`，打开源库，再 `PRAGMA rekey` 成**本机** `db_key` 后落位。

卡点不在算法，而在**导出面**：

- `backup(dir)` / `restore(zipPath)` 的签名里**没有主密码**。主密码只在 `JmailCore::new(db_path, data_dir, master_password)` 构造期出现一次，之后不驻留（便携档 `PortableStore` 只持有由主密码派生的 KEK，不持有主密码本身）。
- 因此「备份时主密码」这个输入**在现有方法内部拿不到**。硬做的唯一办法是给 `backup`/`restore` 加 `master_password` 参数 —— 这是导出面签名变更（UniFFI/NAPI/Kotlin/ArkTS 全链重生成），本波明确禁止（由 lead 统一改）。
- 另一条路（把 db_key 用本机 db_key 自封）在跨端场景无意义：对方没有这把钥匙。

## 3. 本波实际交付（最低正确行为）

`restore()` 在**触碰任何本地文件之前**做预检：把包内 `jmail.db` 写到临时目录，用本机 `db_key` 试开。

- 打不开 → 直接返回 `RestoreReport`，其中：
  - `error_code = "cross_device_unsupported"`
  - `error_message` = 人读文案（说明疑似来自另一台设备/平台、当前仅支持同机恢复、本地库未做任何改动）
  - `rolled_back = false`（未进入换库流程，也就无需回滚）
- 这样调用方（Kotlin/ArkTS/Windows UI）可以按 `errorCode` 精确分支，而不是解析一句 SQLCipher 原文；本地库**零改动**（旧实现会先写库再回滚）。

代码位置：`core/crates/jmail-api/src/lib.rs::restore_impl`（预检段 `RESTORE_ERR_CROSS_DEVICE`）。

## 4. 待办（解除暂缓的条件）

| # | 事项 | 归属 |
|---|---|---|
| 1 | `backup(dir, master_password?)` / `restore(zip_path, master_password?)` 导出面扩参（可选参，保持向后兼容） | lead（导出面） |
| 2 | 包内 `db_key.wrapped`（KEK = 主密码 Argon2id 派生；`secrets.enc` v1 同源 KDF 参数） | core |
| 3 | `restore` 侧 `PRAGMA rekey` 到本机 db_key 后再落位（`EphemeralStore`/`PortableStore` 两条路径都要覆盖） | core |
| 4 | 跨端 e2e：Android 备份 → Windows 恢复 → 邮件/附件/标签全量可用 | 双端联调 |
| 5 | 回写 docs/02 D-23 状态（由「已实现」改为「同机恢复已实现，跨端待 v0.3a 落地」） | lead |

> 在此之前：UI 侧「恢复备份」入口应把 `cross_device_unsupported` 展示为明确提示，而不是通用失败 toast。
