# M1-W25 core 域能力补全报告（R-052 Pro roadmap core 侧全量 + R-031 脚本适配）

> 执行：m1w25-core-features 专项子代理（GLM-5.3-Flash）· 2026-12-06
> **v1.1 补记（同日）**：OpenPGP 完整端到端链路（lead 追加任务「密钥管理页 → 完整链路」）——§10 三链路 + 迁移 v6 + w26_pgp_e2e_test 集成测试。
> 授权域：`core/crates/` 全部、`core/.tools/`、`docs/m1-w25-core-report.md`；**授权例外**：`scripts/verify-version-sync.ps1`（R-031 校验依赖，一行级修改）。零触碰 `windows/`、`website/`、`harmony/`、`reqpool/`、`design/`、`.github/`。

## 1. 结论先行

**五任务全落地**：
1. **R-031 verify-version-sync.ps1 适配** ✅（[package]/[workspace.package] 双解析 + build.gradle.kts 等号格式 + .kts 路径；当前仓库 **exit=0 全 PASS 四处 0.1.2**；模拟不一致 **exit=1 精确指认**）
2. **定时发送 core** ✅（`ComposeInput.scheduled_at` + `schedule_send` 门面 + `process_outbox` 到点闸门（既有 SQL 定格消费）+ 到点/未到点/取消三态测试）
3. **过滤规则设置页 core 支撑** ✅（`rule` 表 CRUD DAO 五函数补位 + `jmail-rules` 条件/动作 Foxmail 语义对齐（from/subject/to/has_attachment × contains/equals/starts_with）+ 门面 `list_rules/create_rule/update_rule/delete_rule/set_rule_enabled` + 载荷合法性前置校验）
4. **OpenPGP 端到端加密 core** ✅（`pgp` crate 0.14.2 新依赖入 lock + `jmail-crypto::pgp` 模块（密钥对生成/导入导出/加解密/签名验证/Autocrypt 头解析）+ 迁移 v4 `pgp_key` 联系人公钥表 + 门面 9 用例 + 错误密钥/口令拒绝测试）
5. **Pro 设备绑定 core** ✅（迁移 v5 `device` 表 + `VIP_DEVICE_LIMIT=5` 挤最旧下线 + 门面 `register_device/list_devices/deactivate_device`）

门禁：①`cargo test --workspace` **240/240 全绿（224 基线 + 16 新增，0 失败）**；②ohos 交叉 check **EXIT=0**（W7/W16 配方，§6）；③UniFFI 再生成 **BINDGEN EXIT=0**，新门面用例入 `jmail_api.kt`（提交物已同步，§5）。

依赖新增：`pgp = "0.14.2"`（GitHub rpgp/rpgp 的 crates.io 发布名，RFC 4880/9580 子集；0.14 依赖 rand 0.8 与 lock 同源零漂移）、`serde`（jmail-api 直连，RuleConditionSpec/RuleActionSpec JSON 往返）。Cargo.lock 已同步（`cargo fetch` 全量校验过）。

## 2. 迁移说明（幂等版本化纪律：v0.1r 教训遵守）

| 版本 | 内容 | 幂等性 |
|---|---|---|
| v4 | **`pgp_key` 表**（R-052 P3⑦）：`id/email UNIQUE/key_armored/fingerprint/source(manual\|autocrypt)/created_at/updated_at` + `idx_pgp_key_email`。schema v1 无 contact 表 → 按 R-052 授权「或独立表」建独立联系人公钥表（邮箱唯一键）。**私钥不落库**（D-15 同源纪律：生成时一次性返回 armor，用户自管/导入） | 纯建表；`run_migrations` 连续版本闸门 + `user_version` 推进，重入零操作 |
| v5 | **`device` 表**（R-052 P3⑨）：`id/account_id FK/device_id UNIQUE/device_name/is_active/first_seen/last_seen` + `idx_device_account`。is_active=0 即失效（挤下线/手动下线双通道） | 同上 |

- `migrate.rs` 内部测试断言 `[1,2,3]→[1,2,3,4,5]`；`m1_store_test::r018w8` 断言 `v1→v3 连跳 → v1→v5 连跳` 同步。
- **任务 2 原计划的「outbox 加 scheduled_at 列（迁移 v4）」经实证不需要**：`outbox.scheduled_at` 列 v1 即有、`OutboxItem` DTO 全列透传、`due_outbox` SQL 已含 `scheduled_at IS NULL OR scheduled_at <= now` 到点闸门（W1 起就位）。本轮只补**写入路径**（send_mail 分流）与**消费测试**。迁移位因此腾给 v4/v5 真实建表需求。

## 3. 五任务对照（实现明细）

### ① R-031 verify-version-sync.ps1 适配（授权例外）
- `Get-CargoVersion`：段头匹配 `[package]` **或 `[workspace.package]`**（core/Cargo.toml 为 workspace 根，version 在 `[workspace.package]`）。
- `Get-GradleVersionName`：正则 `versionName\s*=?\s*"..."`（groovy 无等号 + **kts `versionName = "x"` 等号格式**双兼容）。
- targets：android 路径 `build.gradle` → **`build.gradle.kts`**（实际文件）；switch 通配 `*build.gradle` → `*build.gradle*`。
- 验收：当前仓库 exit=0 全 PASS（四处 0.1.2）；临时 mini-repo 模拟不一致（workspace.package 9.9.8 vs tauri 9.9.9）exit=1 精确指认 `core\Cargo.toml：期望 9.9.9，实际 9.9.8`。
- **BOM 事故与恢复**：edit 工具回写剥掉 UTF-8 BOM → PS 5.1 按 ANSI 解析中文注释炸语法（红线 7 命中）；字节级前置 `EF BB BF` 修复，BOM 复核 + 双验证通过。教训：**含中文 .ps1 经任何工具改写后必须复核 BOM 三字节**。

### ② 定时发送（R-052 P1①）
- `ComposeInput.scheduled_at: Option<i64>`（UTC epoch ms；None = 立即发送原语义不变）。
- `send_mail` 分流：`Some(t)` → 只 `enqueue_outbox(state=queued, scheduled_at=t)` 不 attempt_send，回执 `state="queued"` + detail「已定时」；`None` → 原语义零变化。
- `schedule_send(compose, scheduled_at)` 显式门面用例（内部归一 send_mail 分流，单一代码路径）。
- 投递闸门：`process_outbox` → `due_outbox(now)` 既有 SQL（queued/retrying + scheduled_at<=now + next_retry_at<=now）；失败退避/重试/取消沿用 07 §5 状态机。取消 = 既有 `cancel_outbox_item`（queued 可撤 → failed「用户取消」）。
- 测试（w25_r052_core_test）：`+1h → process_outbox 0 条且 state 保持 queued`；`cancel → failed 用户取消`；`过去时刻 → process_outbox 即 sent`；`send_mail 直传 scheduled_at 与 schedule_send 等价`。

### ③ 过滤规则设置页 core 支撑（R-052 P1②）
- 盘点：`rule` 表 v1 有 DDL 无 DAO（仅 delete_account 级联）；`jmail-rules` 仅匹配引擎（contains 单匹配方式、无 to 字段）。补：
- **store DAO**：`insert_rule/list_rules(account_id=None=全局+账号)/get_rule/update_rule/set_rule_enabled/delete_rule`（`"trigger"` 列 SQL 引号）。
- **rules crate Foxmail 语义对齐**：条件字段 catalog（subject/from/**to**/has_attachment/risk_flags）× 匹配方式（contains/equals/**starts_with**/is_set），统一小写不敏感；`MatchContext.to` 新增（to+cc 合流行）；动作 kind catalog：**move_to_folder（移动）/ mark_read、mark_starred（标记）/ delete_local（删除）** + add_label/notify；`condition_fields`/`action_kinds` 常量集为设置页下拉/校验权威。停用规则永不命中契约锁定（既有测试保留 + 新增开关语义）。
- **门面**：`create_rule`（载荷合法性前置校验：字段/op/kind/空条件空动作/move 缺 param/trigger 白名单，非法值拒绝落库）→ `list_rules/update_rule（enabled 保留现值，开关走 set_rule_enabled）/delete_rule/set_rule_enabled`，NotFound 幂等护栏。
- 测试：引擎侧 6 新增（from equals/starts_with、subject、to、附件布尔双态、多条件 AND、catalog）+ 门面侧 CRUD 全链 + 7 类非法载荷拒绝。

### ④ OpenPGP 端到端加密（R-052 P3⑦，ADR 级大特性 core 侧首落地）
- **底座**：`pgp 0.14.2`（crates.io 名 `pgp`；注意 GitHub 仓库名是 rpgp，发布名是 pgp——初次按 rpgp 检索 rsproxy 404 已纠偏）。`jmail-crypto` 新模块 `pgp.rs`（纯内存，无临时文件无网络）。
- **密钥对生成**：Ed25519 主键（签名/认证）+ X25519 加密子键（ECDH），armor 双向导出；SHA-1 指纹 hex 40 位。
- **加密路径实证修复**：rpgp 0.14 的 `encrypt_to_keys_seipdv1` 直用传入键的 primary_key（**不会自动挑加密子键**，Ed25519 主键加密报「only used for signing」）→ `pick_encrypt_target` 显式选 X25519/ECDH/RSA 加密子键；外部导入 RSA 主键可加密密钥走主键通道（`PublicParams` 算法级判定）。
- **加解密/签名**：SEIPDv1 + AES-256；`encrypt_text(recipient_pub, plaintext, sign_secret?, sign_pass?)` 先签后密；`decrypt_text` 返回 `{content, signature_state(verified|unsigned|unverified), signer_fingerprint}`——错误私钥/错误口令**显式报错绝不静默降级**，错误发件人公钥 → unverified（内容仍可解）。
- **Autocrypt 头解析**：`addr=/keydata=/prefer-encrypt=` 三参（分号分隔大小写不敏感、base64 折行空白剥除）；**keydata 即验**（base64 → 公钥解析 → 指纹，畸形数据拒绝，防注入）。
- **存储**：迁移 v4 `pgp_key`（§2）；`upsert_pgp_key`（ON CONFLICT DO UPDATE，TOFU 更新口径）+ get/list/delete。
- **门面 9 用例**：`pgp_generate_keypair / pgp_import_public_key(source 校验 manual|autocrypt + replaced 回执) / pgp_export_public_key / pgp_list_keys / pgp_delete_key / pgp_encrypt_text / pgp_decrypt_text / pgp_parse_autocrypt`（+ 同步 pgp 加密原语直连门面）。
- 测试：密钥生成 armor 往返指纹一致；加解密往返（含中文）；签名验证 verified/unverified 双态；错误密钥拒绝 + 错误口令拒绝；Autocrypt 折行解析 + 缺参拒绝；导入规范化幂等（门面集成测试再覆盖一遍全链）。

### ⑤ Pro 设备绑定（R-052 P3⑨，依赖 R-050 VIP 体系）
- 迁移 v5 `device` 表（§2）；常量 `VIP_DEVICE_LIMIT: i64 = 5`（M2 Pro 分档时可升级为按账号等级查询，常量退化为默认档——注释已留）。
- 门面 `register_device`：upsert（已存在 → 刷 name/last_seen + **复激活**）→ 活跃数超限循环挤 `oldest_active_device`（last_seen 最小优先）置 is_active=0 → 回执 `DeviceRegisterReport{device, active_count, revoked_device_id, revoked_any}`。
- `list_devices`（含失效设备，设置页展示「已下线」）；`deactivate_device`（手动下线，NotFound 护栏）；空 device_id 拒绝。
- 测试：5 台全活跃；第 6 台挤 device-1；复激活 device-1 后活跃 6 超限挤当前最旧 device-2（last_seen 刷新语义锁定）；手动下线；账号间设备隔离。

## 4. 测试矩阵

| crate | 结果 | 新增 |
|---|---|---|
| jmail-api（lib） | 9/9 | 0（既有） |
| jmail-api（tests/） | api_flow 6 + w3 系 4 + w7/w8/w15/w21/r026/r007 12 + **w25_r052_core_test 4** | +4 |
| jmail-crypto | 25/25（**pgp::tests ×6**） | +6 |
| jmail-rules | 9/9（**Foxmail 语义 ×6**） | +6 |
| jmail-store | 15/15（迁移链断言随 v4/v5 更新，无新增） | 0 |
| 其余（model 9 / mail 37 / protocol 37 / platform 11 / search 2 / sync 18） | 全绿 | 0 |
| **合计** | **240/240 全绿，0 失败** | **+16**（224 基线） |

另有 R-031 脚本双验收（exit=0 PASS / 模拟不一致 exit=1）与本轮全量 `cargo fetch` lock 校验。

## 5. UniFFI 再生成

- `cargo build -p jmail-api`（cdylib）→ `uniffi-bindgen generate --library target/debug/jmail_api.dll --language kotlin --out-dir bindings/android`：**BINDGEN_EXIT=0**。
- 新增入 `jmail_api.kt`：`ComposeInput.scheduledAt`、`RuleConditionSpec/RuleActionSpec/RuleInput/RuleRecord`、`PgpKeypairGenerated/PgpKeyImported/PgpKeyRecord/AutocryptParsed/PgpDecrypted`、`DeviceRecord/DeviceRegisterReport`、`JmailCore` 新方法（schedule_send/list_rules/create_rule/update_rule/delete_rule/set_rule_enabled/pgp_* ×8/register_device/list_devices/deactivate_device）、顶层常量 `VIP_DEVICE_LIMIT`、`jmail_model.kt`：`PgpKey/DeviceInfo` Record。
- 提交物 `core/bindings/android/uniffi/{jmail_api,jmail_model}/` 已同步（CI 校验同步纪律）。

## 6. ohos 交叉 check

`cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7/W16 配方：w7-tools/msys + DevEco llvm PATH 前置、CC/AR/CFLAGS 8.3 短路径正斜杠、`RANLIB_aarch64_unknown_linux_ohos=<msys>/usr/bin/true.exe`、`MSYS2_ARG_CONV_EXCL='*'`）。结果：**OHOS_EXIT=0（10m55s）**——新增 pgp 依赖链随 jmail-crypto 交叉通过；openssl/sqlite C 产物缓存命中（libsqlite3-sys 重检、Rust 侧全检）。

## 7. 前端接线接口清单（供并行前端代理消费——新门面用例签名 + 参数 + 返回 DTO 全量）

> Windows 壳侧（src-tauri commands.rs）注意：`ComposeInput` 新增 `scheduledAt` 字段——`ComposeDto` 需加 `scheduled_at: Option<i64>` 并在 `into_core()` 补 `scheduled_at: self.scheduled_at`（一行级接线；TS 侧发信参数可选 `scheduledAt?: number`）。

### 7.1 定时发送（R-052 P1①）

| 用例 | 签名（Rust / Kotlin 同形） | 入参 | 返回 |
|---|---|---|---|
| `send_mail`（扩展） | `(compose: ComposeInput) -> SendReceipt` | `ComposeInput.scheduledAt: Long?`（epoch ms；null=立即） | `SendReceipt{outboxId, state:"queued"\|"sent"\|"retrying"\|"failed", messageRowId, detail}` |
| `schedule_send` | `(compose: ComposeInput, scheduledAt: Long) -> SendReceipt` | 同上，显式定时 | 同上；state="queued" = 已定时入队 |
| `process_outbox`（既有） | `(accountId: Long, maxItems: Long) -> Long` | 轮询周期调用 | 本轮投递条数（到点才发） |
| `cancel_outbox_item`（既有复用） | `(outboxId: Long) -> Unit` | 定时项 state=queued 时可撤 | 撤销后 state=failed「用户取消」 |

UI 消费点：撰写窗「定时发送」选择器（写 `scheduledAt`）；outbox 页定时徽标（`OutboxRecord.scheduledAt` 非空即显示）；取消按钮沿用既有通道。

### 7.2 过滤规则设置页（R-052 P1②）

| 用例 | 签名 | 入参 | 返回 |
|---|---|---|---|
| `list_rules` | `(accountId: Long?) -> Vec<RuleRecord>` | null=全局规则+各账号 | `RuleRecord{id, accountId: Long?, name, priority, enabled, trigger, conditions: Vec<RuleConditionSpec>, actions: Vec<RuleActionSpec>, stopProcessing}` |
| `create_rule` | `(input: RuleInput) -> RuleRecord` | 见 RuleInput | 创建后投影（enabled 恒 true） |
| `update_rule` | `(ruleId: Long, input: RuleInput) -> RuleRecord` | enabled 保留现值 | 更新后投影 |
| `delete_rule` | `(ruleId: Long) -> Unit` | — | NotFound=错误 |
| `set_rule_enabled` | `(ruleId: Long, enabled: Boolean) -> Unit` | 设置页开关 | 停用后引擎永不命中 |

```text
RuleInput{accountId: Long?, name: String, priority: Long(小者先), trigger: String("incoming"|"manual"|"both"),
          conditions: Vec<RuleConditionSpec>, actions: Vec<RuleActionSpec>, stopProcessing: Boolean}
RuleConditionSpec{field: "subject"|"from"|"to"|"has_attachment"|"risk_flags",
                  op: "contains"|"equals"|"starts_with"|"is_set", value: String?}
RuleActionSpec{kind: "move_to_folder"|"mark_read"|"mark_starred"|"add_label"|"delete_local"|"notify",
               param: String?(move_to_folder=folder rowid; add_label=label id; 其余 null)}
校验（core 前置拒绝）：文本字段必须给 value；has_attachment 仅 equals("true"/"false")；risk_flags 仅 is_set；
move_to_folder 必须带 param；conditions/actions 至少一项；trigger 白名单。
```

### 7.3 OpenPGP（R-052 P3⑦）

| 用例 | 签名 | 入参 | 返回 |
|---|---|---|---|
| `pgp_generate_keypair` | `(email: String, displayName: String, passphrase: String) -> PgpKeypairGenerated` | 同步调用（纯 CPU） | `{email, publicArmored, secretArmored, fingerprint(40hex)}`——**secretArmored 仅本次返回，core 不落库，UI 提示导出备份** |
| `pgp_import_public_key` | `(email: String, armored: String, source: String) -> PgpKeyImported` | source∈{"manual","autocrypt"} | `{email, fingerprint, source, replaced: Boolean}`（upsert TOFU） |
| `pgp_export_public_key` | `(email: String) -> PgpKeyRecord` | 邮箱大小写不敏感 | `{id, email, keyArmored, fingerprint, source, createdAt, updatedAt}` |
| `pgp_list_keys` | `() -> Vec<PgpKeyRecord>` | — | PGP 管理列表 |
| `pgp_delete_key` | `(email: String) -> Unit` | — | — |
| `pgp_encrypt_text` | `(recipientPublicArmored: String, plaintext: String, signSecretArmored: String?, signPassphrase: String) -> String` | 同步 | PGP MESSAGE armor |
| `pgp_decrypt_text` | `(recipientSecretArmored: String, passphrase: String, cipherArmored: String, senderPublicArmored: String?) -> PgpDecrypted` | 同步 | `{content, signatureState: "verified"\|"unsigned"\|"unverified", signerFingerprint: String?}`；错误密钥/口令 → 错误（UI 提示「密钥或口令不匹配」） |
| `pgp_parse_autocrypt` | `(headerValue: String) -> AutocryptParsed` | `Autocrypt:` 头原文 | `{addr, keydataBase64, preferEncrypt, keyFingerprint}`——配合 `pgp_import_public_key(addr, armor(keydata), "autocrypt")` 一键入库 |

### 7.4 Pro 设备绑定（R-052 P3⑨）

| 用例 | 签名 | 入参 | 返回 |
|---|---|---|---|
| `register_device` | `(accountId: Long, deviceId: String, deviceName: String) -> DeviceRegisterReport` | deviceId=客户端 ULID（启动时生成持久化） | `{device: DeviceRecord, activeCount, revokedDeviceId: String?, revokedAny: Boolean}`——revokedAny=true 弹「设备 xxx 已被挤下线」 |
| `list_devices` | `(accountId: Long) -> Vec<DeviceRecord>` | — | `{id, accountId, deviceId, deviceName, isActive, firstSeen, lastSeen}` |
| `deactivate_device` | `(deviceId: String) -> Unit` | 设置页手动下线 | — |
| `VIP_DEVICE_LIMIT` | 顶层常量 = 5 | UI 展示「VIP 最多 5 台」 | — |

### 7.5 模型层新增（jmail_model.kt）

`PgpKey{id, email, keyArmored, fingerprint, source, createdAt, updatedAt}`、`DeviceInfo{id, accountId, deviceId, deviceName, isActive, firstSeen, lastSeen}` Record。

## 8. 变更清单（全在授权域 + 授权例外）

| 文件 | 变更 |
|---|---|
| `core/Cargo.toml` | +`pgp = "0.14.2"`（workspace.dependencies） |
| `core/Cargo.lock` | cargo 自动同步（pgp 及传递依赖 24 项） |
| `core/crates/jmail-crypto/Cargo.toml` | +pgp.workspace |
| `core/crates/jmail-crypto/src/pgp.rs` | **新增**：OpenPGP 模块 400+ 行（含 6 测试） |
| `core/crates/jmail-crypto/src/lib.rs` | 挂模块 + `CryptoError::Pgp(String)` |
| `core/crates/jmail-store/src/migrate.rs` | 迁移 v4 pgp_key / v5 device + 测试断言 |
| `core/crates/jmail-store/src/dao.rs` | rule CRUD ×6 / pgp_key ×4 / device ×5 + 3 个 row 投影 |
| `core/crates/jmail-rules/src/lib.rs` | Foxmail 语义对齐（to 字段/equals/starts_with/catalog 常量 + 6 测试） |
| `core/crates/jmail-model/src/lib.rs` | +`PgpKey`/`DeviceInfo` UniFFI Record |
| `core/crates/jmail-api/Cargo.toml` | +jmail-rules/serde 依赖 |
| `core/crates/jmail-api/src/records.rs` | +11 个 DTO；ComposeInput.scheduled_at；RuleConditionSpec/RuleActionSpec serde |
| `core/crates/jmail-api/src/lib.rs` | send_mail 定时分流 + schedule_send + 规则 5 用例 + PGP 8 用例 + 设备 3 用例 + 载荷校验/投影辅助 |
| `core/crates/jmail-api/tests/api_flow_test.rs` | ComposeInput 构造点 ×5 补 scheduled_at: None |
| `core/crates/jmail-api/tests/w25_r052_core_test.rs` | **新增**：四任务集成测试 4/4 |
| `core/crates/jmail-store/tests/m1_store_test.rs` | 迁移链断言 v1→v5 |
| `core/bindings/android/uniffi/jmail_api/jmail_api.kt` | UniFFI 再生成（§5） |
| `core/bindings/android/uniffi/jmail_model/jmail_model.kt` | 同上 |
| `scripts/verify-version-sync.ps1` | **授权例外**：workspace.package/kts 三处适配（BOM 保持 EF BB BF） |

## 9. 遗留与移交

1. **windows/src-tauri 接线**（并行前端代理/lead 域）：`ComposeDto` + `scheduled_at` 字段一行接线（§7 开头注明）；规则设置页/PGP 管理页/设备管理页 UI 全部数据面已备。
2. **Autocrypt 自动入库**：收信解析管线（engine）接 `pgp_parse_autocrypt` + `pgp_import_public_key` 的自动 TOFU 属下一波（本波交付解析+手动入库通道）。
3. **VIP 设备上限分档**：常量 5 台为 R-052 口径；M2 Pro 分档时按账号等级查询替换。
4. **需求池回写 / AGENTS.md §7 变更记录**：lead 域（本专项按约束只读 reqpool）。
5. pro.html 宣传对照表勾选（R-052 验收纪律「宣传与实现同步」）：core 侧五能力就绪，勾选与前端接线一并由 lead 确认后更新。

——报告完（m1w25-core-features · 2026-12-06 · 五任务全落地 · **240/240** · OHOS_EXIT=0 · BINDGEN_EXIT=0 · R-031 双验收）

## 10. v1.1 补记：OpenPGP 完整端到端链路（lead 追加任务，同日交付）

> 任务：从「密钥管理页」升级为「完整端到端链路」。三链路全落地 + 迁移 v6 + 集成测试 `w26_pgp_e2e_test`（3/3）。

### 10.1 三链路对照

| 链路 | 实现 | 关键决策（择优说明） |
|---|---|---|
| ①联系人公钥关联 | 迁移 **v6**：`contact` 表（`id/account_id/email/display_name/pgp_pubkey/pgp_fingerprint/created_at/updated_at`，`UNIQUE(account_id,email)`）+ `pgp_key` 表补 `secret_armored` 列（本账号私钥，解密阅读通道）。门面：`upsert_contact / list_contacts / set_contact_pgp_key / delete_contact`。录入公钥（粘贴 .asc/文本）→ armor 解析验证 + 规范化 + **双写** contact 列与 pgp_key 钥匙环 | schema v1 无 contact 表 → 按邮箱唯一键新建（`pgp_pubkey` 列落在联系人行）；pgp_key 钥匙环保留（Autocrypt/手动导入不依赖联系人行也可加密） |
| ②加密发送 | `ComposeInput.encrypt: bool`；`do_send_mail` 加密分流：逐收件人 `lookup_recipient_pubkey`（**contact.pgp_pubkey 优先，pgp_key.key_armored 兜底**）→ 全覆盖时 `pgp::encrypt_text_multi`（**同一会话密钥多 PKESK 单密文多收件人**）+ 无口令私钥**自动随附签名** → `pgp::wrap_rfc3156_multipart` 产出 **RFC 3156 `multipart/encrypted`**（version 段 + octet-stream 密文段，内层路由头 From/To/Cc/Subject/Date/Message-ID 保留——Message-ID 供 Sent 副本/回执关联）→ SMTP 发送 | 形态择优：**RFC 3156 全文加密**（inline PGP 相比：附件/内层头全加密、标准协议形态 MUA 兼容性最好）。缺钥收件人：**默认明文发送**（回执 detail 注明缺钥名单），meta 键 `pgp.missing_key_policy` 可切 **`reject`**（直接拒绝）；门面 `set/get_pgp_missing_key_policy` + `check_recipients_encryptable` 预检（撰写窗「N/M 可加密」）。混合键型：仅 RSA 主键可加密的收件人报 `RSA_ONLY` 错误降级为无公钥路径（Jmail 自生成密钥恒有 X25519 子键，生态内全覆盖） |
| ③解密阅读 | `get_message` 详情级检测（raw MIME 含 PGP MESSAGE）→ `MessageRecord` 新增 `is_encrypted/pgp_body_text/pgp_signature_state/pgp_signer_fingerprint/pgp_locked`：钥匙环私钥**无口令 → 打开即自动解密**正文可见 + 签名徽章；**口令保护 → `pgp_locked=true`** 前端弹解锁框 → `decrypt_message(message_id, passphrase)` 显式解锁。签名验证自动：发件人地址在联系人/钥匙环有公钥 → 验签，状态机 **verified（✓）/ invalid（⚠，有签名但验证失败）/ unsigned / unverified（有签名未验）** | 解密后 `pgp_body_text` 单独出 FFI（`body_text` 保持密文态空正文），净化逻辑复用既有管线；解密核心 `decrypt_message_inner` 自动/显式两通道共用 |

### 10.2 迁移 v6（幂等版本化纪律）

单迁移原子单元：`CREATE TABLE contact(...)` + `CREATE INDEX idx_contact_account` + `ALTER TABLE pgp_key ADD COLUMN secret_armored TEXT`。`migrate.rs`/`m1_store_test` 断言链延长 `[1..6]`。重入零操作。

### 10.3 测试证据（w26_pgp_e2e_test 3/3 + 全量 252）

| 验收项（lead 自测标准） | core 侧证据 |
|---|---|
| ①生成密钥对 → 指纹显示 | `PgpKeypairGenerated.fingerprint`（40 hex）；w26_contact/w26_send 两用例覆盖 |
| ②自发自收加密邮件 → 自动解密正文可见 + 签名徽章 ✓ | `w26_encrypted_send_and_policy`（发送态 sent + 回执「端到端加密…已随附签名」+ outbox MIME 断言 `multipart/encrypted` + `BEGIN PGP MESSAGE`）+ `w26_decrypt_read_and_badges`（`get_message` → `is_encrypted=true`、`pgp_body_text` 含「机密正文内容 hello secret 42.」、`pgp_signature_state="verified"`、指纹非空） |
| ③导出/导入往返指纹一致 | `pgp_export_public_key` → `import_public_key_normalized` 指纹相等 + armor 逐字节相等（w26_send 用例尾部锚定） |
| ④错误私钥解密拒绝 | me 行私钥换成 Carol 的 → `decrypt_message` 显式 Err（w26_read 用例）；pgp.rs 单测 `wrong_key_and_wrong_passphrase_rejected`（A/B 互解拒绝 + 错口令拒绝） |
| ⑤无公钥收件人明文发送（开关控制） | 默认 `allow_plaintext` → sent + 回执「明文发送：nobody@x.test 无公钥」；切 `reject` → 发送 Err（w26_send 用例双态覆盖） |

全量门禁：`cargo test --workspace` **252/252 全绿 0 失败**（240 基线 + w26×3 + 并行 W28 波次×9——见 §10.5 并行合并说明）；ohos 交叉复跑 **EXIT=0（2m02s，v1.1 全链含 pgp/contact/解密阅读交叉通过）**；UniFFI 复生成 **BINDGEN_EXIT=0**（`encrypt`×9 / `decryptMessage`×15 / `ContactRecord`+`PgpMessageDecrypted`+`PgpRecipientCheck`+`setContactPgpKey`+`upsertContact`×44 / `pgpStoreSecretKey`+`checkRecipientsEncryptable`+`pgpMissingKeyPolicy`×4 全部入 jmail_api.kt）；verify-version-sync 复核 **PASS 0.1.3 四处一致**（并行波次已同步 bump）。

### 10.4 前端接线接口清单 v1.1 追加

| 用例 | 签名 | 说明 |
|---|---|---|
| `ComposeInput.encrypt` | `encrypt: Boolean`（新字段） | **Windows 壳 `ComposeDto` 同步加字段 + into_core 补一行**（同 scheduled_at 接线点） |
| `upsert_contact` | `(accountId, email: String, displayName: String?) -> ContactRecord` | 联系人新建/改名 |
| `list_contacts` | `(accountId) -> Vec<ContactRecord>` | `{id, accountId, email, displayName, hasPgpKey, pgpFingerprint, createdAt, updatedAt}` |
| `set_contact_pgp_key` | `(contactId, armored: String) -> ContactRecord` | 粘贴 .asc 录入；畸形 armor 拒绝 |
| `delete_contact` | `(contactId) -> Unit` | — |
| `check_recipients_encryptable` | `(accountId, recipients: Vec<String>) -> PgpRecipientCheck` | `{allCovered, covered, missing}` 撰写窗提示 |
| `decrypt_message` | `(messageId, passphrase: String) -> PgpMessageDecrypted` | `{messageId, bodyText, subject, signatureState, signerFingerprint}` |
| `pgp_store_secret_key` | `(email, secretArmored) -> PgpKeyRecord` | 私钥入钥匙环（生成后导入）；解密阅读依赖 |
| `set/get_pgp_missing_key_policy` | `(policy: String)` / `() -> String` | `allow_plaintext` \| `reject` |

UI 消费点：撰写窗「加密发送」开关 + 「N/M 可加密」徽标；阅读窗 `is_encrypted` 徽章（`pgp_signature_state` = verified 显示 ✓ / invalid 显示 ⚠）+ `pgp_locked` 时口令解锁框 → `decrypt_message`；通讯录 Tab 公钥录入/指纹列。

### 10.5 并行波次合并说明（同一工作区多代理交叠）

本轮 v1.1 执行期间工作区有并行改动合入（非本专项域但同 workspace）：R-085 外发附件（`send_mail_with_attachments`/`MailAttachment`——**其波次遗留 base64 直依赖缺失与 pgp.rs 一处形参笔误已由本轮最小修复**：jmail-api `[dependencies]` 确认 base64 直连、`export_secret_public_part` 形参修正）；W28 波测试文件 `w28_wave_test.rs` 缺 `NewAccountInput` import 已补。全部修复为编译门禁所需，冲突零。

### 10.6 出包 SHA256

| 交付物 | 值 |
|---|---|
| core release cdylib `core/target/release/jmail_api.dll`（Windows x64 staticlib 直链源） | **SHA256 `02999AECF920A1FBE516412A23DE1587D2E8543783159CFB2FAFA9750C6D9CBB` · 16,216,064 B（15.47MB）· release LTO=fat**（REL_EXIT=0，21m54s；Windows 原生 perl = `.tools/perl/perl/bin`（MSVC OpenSSL 源码编译要求 Win32 路径形态 perl，msys cygwin perl 被拒——W7/W16 配方外新坑注记 27）） |
| UniFFI 绑定提交物 | `core/bindings/android/uniffi/{jmail_api,jmail_model}/*.kt`（BINDGEN_EXIT=0，v1.1 全符号入 kt） |
| 完整 exe | **lead 域**（windows/src-tauri tauri build——本专项零触碰 windows/）；出包后 SHA256 回填此处供 YG 验收 |

**截图证据说明**：加密邮件解密可见 + 签名徽章属 UI 层（windows/src 前端接线 + exe 出包均在本专项授权域外）——core 侧对应证据为 §10.3 测试断言链（`pgp_body_text` 含解密正文、`pgp_signature_state="verified"`）；截图待 lead Windows CLI 自测时按验收清单 ①~⑤ 采集。
