# M1-W26 接线收口与合并终版报告（R-20261204-052 收口：core↔前端互连 + UI 补全 + 出包）

> 波次：M1-W26 · 执行：m1w26-wiring（GLM-5.3-Flash 执行档）· 日期：2026-12-06
> 范围：`windows/` 全部（前端 + 壳侧）+ `core/crates/jmail-api/`（门面最小侵入）+ `core/crates/jmail-sync/`（事件面最小侵入）+ `core/.tools/`（perl env 配方复用）+ 本报告；core 其余 crates / reqpool / .github / design 零触碰。
> 输入：m1-w25-core-report.md §7 前端接线接口清单 + m1-w25-ui-report.md §3 待接线清单五项。

## 1. 门禁证据（全绿）

| 门禁项 | 结果 | 证据 |
|---|---|---|
| core cargo test --workspace | ✅ **244/244 全绿**（240 基线 + W26 新增 4） | `WORKSPACE_TEST_EXIT=0`，零 FAILED；新增测试 `w26_actions_mark_read_and_move` / `w26_delete_local_trash_then_fallback` / `w26_actions_guardrails` / `w26_incoming_trigger_filter_via_json_roundtrip`（jmail-api lib tests） |
| 壳 cargo check | ✅ EXIT=0 | 含 windows 0.61.3（WinRT UserConsentVerifier）新依赖编译通过 |
| 壳 cargo test | ✅ 11/11 | `TEST_EXIT=0`（W13 首纳基线全数保持） |
| tsc 零错误 / npm build | ✅ | `tsc && vite build` exit 0；82 modules；`main-k7qdgLM4.js 243.60KB (gzip 70.35KB)` + `core-Cc_fUDFR.js 226.84KB` |
| UniFFI | ✅ 无需再生成 | 门面 FFI 面零新增（规则引擎辅助为独立普通 impl 私有方法——`#[uniffi::export]` 块内私有方法亦被导出，本轮编译实证后移出；`SyncEvent.message_id` 为 jmail-sync 内部类型非 FFI 面）；`core/bindings/android/` 与 W25 提交物完全一致 |
| 合并终版出包 | ✅ **BUILD_EXIT=0**（增量复核轮） | `node …/tauri.js build`（CI=true + Strawberry perl env 配方 core/.tools：OPENSSL_SRC_PERL + PATH 双层 perl\perl\bin + perl\c\bin + rustup 工具链 bin 前置）；首轮 10m34s 全量（pgp 新链入壳 target），复核轮 2.57s 增量 exit 0（首轮 shell 侧 exit 1 = PS5.1 stderr 流 NativeCommandError 包装伪象，W10 坑③同源，非构建失败——落盘日志复跑实证） |
| dist 冒烟断言 | ✅ **16/16** | W26 标记（hello_unlock/hello_probe/rules_toggle/rules_create/pgp_generate_keypair/pgp_import_public_key/register_device/list_devices/deactivate_device/schedule_send/datetime-local/write_text_file/read_text_file/sync-all-state/devices.current/pgp.myFingerprint）在 dist 产物逐一命中 |
| 启动冒烟 | ✅ | 部署副本 C:\jmail-demo\Jmail.exe 启动 6s 进程存活（零 crash 退场），测试进程已清理 |

## 2. 接线五项对照（ui-report §3 逐条核销）

### ① ComposeDto.scheduled_at（R-052 P1① 定时发送全链）✅

- **壳侧** `commands.rs`：`ComposeDto` + `scheduled_at: Option<i64>`（serde camelCase 缺省容忍）+ `into_core()` 补一行 `scheduled_at: self.scheduled_at`；新增 `schedule_send` 壳命令（显式定时用例，门面五用例面完整）。
- **前端**：`types.ts` `ComposeDto.scheduledAt?: number | null` + `SendReceiptDto.state` 增 `"queued"`；`ComposeWindow` 新增「⏰ 定时」按钮 + 原生 `datetime-local` 选择行 +「定时发送」确认（`send_mail` 分流——core 到点 `process_outbox` 投递）；过期时刻前端拦截 toast。
- **outbox 页**：定时项 ⏰ 徽标（`scheduledAt` 非空即显示，§7.1 UI 消费点）。

### ② 规则 CRUD invoke（R-052 P1②）✅

- **壳侧** 新增五命令（对应 core 门面五用例签名逐一对接，m1-w25-core-report §7.2）：
  `rules_list(accountId?)` → `list_rules` · `rules_create(input)` → `create_rule` · `rules_update(ruleId, input)` → `update_rule` · `rules_delete(ruleId)` → `delete_rule` · `rules_toggle(ruleId, enabled)` → `set_rule_enabled`；镜像 DTO `RuleRecordDto/RuleInputDto/RuleConditionDto/RuleActionDto`（门面 Record 未派生 serde，桥接层转换口径与既有惯例一致）。
- **前端** `client.ts` 增 `rulesList/rulesCreate/rulesUpdate/rulesDelete/rulesToggle`；`types.ts` 换门面镜像类型 `RuleRecord/RuleInput/RuleConditionSpec/RuleActionSpec`（W25 `MailRule` mock 模型退役）；`store.ts` CRUD 全部切换 `rules_*` invoke（乐观开关 + 失败回滚；`loadRules` init 即载）；`RulesView` 重写为门面 spec 表单（from/subject/hasAttachment 三条件 → spec 投影；单动作 move/read/star/delete → `move_to_folder(param=folderId)/mark_read/mark_starred/delete_local`）；`rules.pendingCore` 占位提示移除，i18n 三语补 `rules.savedToast`。
- **数据迁移口径**：W25 存于 ui-config.json 的 mock 规则不再解析迁移（W25 管理面为演示口径；真实数据真源 = core 规则表）——报告如实标注。

### ③ 规则执行引擎挂收信链 ✅（core 域最小侵入）

- **触发点**：`jmail-api::sync_account` 收尾——jmail-sync 逐封新邮件 rowid 上行 → 评估 → 动作执行。
- **jmail-sync**（最小侵入 2 处）：`SyncEvent` + `message_id: Option<i64>` 内部字段（非 FFI 面）；`full_sync` 与 `idle_step` 的 `InsertOutcome::Inserted` 分支新增逐封 `MessageFetched` 事件（`emit_new_message`，正文/附件就绪后发出）。
- **jmail-api**：`apply_rules_to_new_mail`（私有普通 impl，**不得**并入 uniffi 导出块——本轮编译实证：导出块内私有方法亦被宏绑定，`usize`/`LoadedRule` 非法 FFI 报错）+ `load_incoming_rules`（trigger ∈ {incoming, both} 且 enabled；非法 JSON 行丢弃）+ `execute_rule_actions`（store 单锁内顺序执行）。
- **动作语义**（D-01 本地先行）：`move_to_folder` 本地迁移（跨账号目标夹跳过）· `mark_read`/`mark_starred` 位集 + sync_op Flags 入队（W15 STORE 回放上行）· `delete_local` \Trash 本地移入、无 \Trash 回退 DELETED 软删位（与壳侧批量删除同口径）· `add_label`/`notify` 收信链 no-op（设置页动作源未提供；通知由前端 sync 链承担）。单封/单动作失败跳过不上抛（不阻断同步主流程）。
- **附带修复**：W25 通知计数在 full_sync 链恒为 0（此前 full_sync 不发逐封 MessageFetched）——本轮逐封事件补齐后，通知与计数在全量/IDLE 双链真实生效。

### ④ hello_unlock 壳命令（R-052 P3⑧）✅

- **实现通道评估**：tauri-plugin-authenticator（重，引入 plugin 生态）vs Win32 Security API（NTLM 系，交互形态不符）→ **选定 WinRT `UserConsentVerifier`（Windows Security 认证中心统一弹窗，零第三方依赖）**——`windows` crate 0.61（default-features 关闭，仅 `Foundation`/`Security_Credentials_UI`/`Win32_Foundation` 三特性）。
- **`hello_probe`**：`CheckAvailabilityAsync` → 布尔（任何错误形态一律 false——探测语义不打扰用户）；`SecurityCard` 探测链升级：壳侧 WinRT 权威探测优先，WebAuthn 平台认证器兜底。
- **`hello_unlock`**：`RequestVerificationAsync`（spawn_blocking，防 UI/async worker 阻塞）→ Verified 后按会话态完成解锁链（核心已就绪 / 会话记住主密码 → 关解锁窗建主窗；**便携主密码模式首次解锁仍需主密码**——数据密钥由主密码派生，生物特征只证明「本人在场」，密码不可替代解密，命令返回明确提示、unlock 窗内联展示）。unlock 窗高度随 Hello 偏好自适应（210→310）。

### ⑤ pulledNew 精确计数 ✅

- 壳侧 `sync-all-state` 事件 `done` 态本就携带 `SyncReport.pulledNew` 权威值（壳命令 `sync_account` 返回值同源）——本轮补前端消费：store init 订阅 `sync-all-state`，`done` 态累加 `pendingPulledNew`（cancelled 清零）；`syncAccount`/`syncAllAccounts` 通知计数改用精确值（W25 MessageFetched 事件计数近似口径退役）。

## 3. UI 补全（core 数据面已就绪三项）

### ⑥ OpenPGP 管理页 ✅（设置→安全 Tab 扩展）

- `PgpCard`：密钥对生成表单（邮箱预填当前账号/姓名/保护口令 ≥8）→ `pgp_generate_keypair`（spawn_blocking，CPU 密集不堵 worker）→ **公钥自动入库**（`pgp_import_public_key(email, pub, "manual")` TOFU upsert，保证「我的指纹」跨会话可显）→ 私钥 `.asc` 保存对话框自动弹出（core 不落库私钥，仅本次返回——立即备份引导）；「我的密钥指纹」40hex 4 字分组等宽展示；联系人公钥导入（粘贴 armor + 邮箱）；已存公钥表（邮箱/指纹/source/updated）+ 导出 `.asc`（复用 attachment_save_path + 新增 `write_text_file`）+ 两击确认删除；联系人↔密钥自动关联（Autocrypt 链路）页内标注待扩展（`pgp.pendingContactLink`）。

### ⑦ 设备管理页 ✅（设置→安全 Tab 扩展）

- `DevicesCard`：进入即 `register_device`（upsert 心跳：刷 last_seen + 复激活；超限挤最旧 → `revokedAny` toast，含「本设备被挤下线」特化文案）；设备清单（名称/最近活跃时间/状态）；`deviceId` = localStorage 持久化 26 位 ULID 形态（`getDeviceId`，core 权威来源）；当前设备徽章 + 已下线灰显；手动下线按钮（两击确认 → `deactivate_device` → 重载）；上限口径「VIP 账号最多 5 台」（`VIP_DEVICE_LIMIT` 与 core 常量一致展示）。

### ⑧ 定时发送选择器 ✅（并入 ①：ComposeWindow「⏰ 定时」+ datetime-local + 定时发送确认，§2①）

## 4. 合并终版出包

- 配方：`CI=true` + `OPENSSL_SRC_PERL=core\.tools\perl\perl\bin\perl.exe` + PATH 前置（perl 双层 `perl\perl\bin` + `perl\c\bin`；**rustup 工具链 bin**——本会话 `.cargo\bin` shim 集被外部清除，只剩 rustup.exe，改前置 `~\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin`，报告如实记录）+ `node src/node_modules/@tauri-apps/cli/tauri.js build`（**cwd = windows/**——CLI 需在 src-tauri 上层目录发现 tauri.conf.json；beforeBuildCommand 空，dist 为本波前端构建产物）。
- 产物：`windows/src-tauri/target/release/Jmail.exe`
- 体积：**20,446,208 bytes（19.50 MB，≤25MB 门禁内；较 W24 基线 18,426,880B +1.94MB = W25 core PGP 链 + 本波接线代码）**
- **SHA256：`67B63CCC84C6022F8C476582C3B0F5901116695DEC1CD2A0BED80FD9627C81E8`**

## 5. 部署（C:\jmail-demo 覆盖）

- `C:\jmail-demo\Jmail.exe` 已由本波构建产物覆盖（原 W24 基线 8CDB1354… 18,426,880B 被替换）；**部署副本 SHA256 与构建产物一致**（HASH_MATCH=True）；demo data 目录保留（升级自然走 schema v1 迁移链，零 schema 变更）；启动冒烟 6s 存活零 crash。

## 6. 自测指引清单（lead Windows CLI 自测执行——每项操作 + 断言）

> 环境准备：`C:\jmail-demo\Jmail.exe`（本波合并终版）；带真实可收信账号 ≥1；录屏/截图留证可选用 `core\.tools\m1w20` 系脚本。

| # | 能力 | 操作 | 断言（PASS 判据） |
|---|---|---|---|
| T1 | 定时发送全链 | 撰写 → 填收件人 → 点「⏰ 定时」→ datetime-local 选 +3 分钟 →「定时发送」 | ①出现 `已定时#N` chip；②outbox 页该条状态「排队中」+ ⏰ 时间徽标；③到点后（点击收取或等自动）状态变「已发送」，收件方收到 |
| T1b | 定时取消 | 对上条 queued 项点「✕ 取消」 | 状态变「失败」detail=用户取消；到点不投递 |
| T1c | 过期拦截 | 定时选择过去时刻确认 | toast「定时时刻已过期」，不发不关窗 |
| T2 | 规则 CRUD 全链 | 设置→过滤规则→新建规则（发件人包含 `<关键词>` → 移动到文件夹 X）→保存 | 列表出现该规则（条件摘要+动作摘要+文件夹名实时解析）；编辑改条件保存生效；开关切换刷新后保持；两击删除消失 |
| T2b | 规则持久化 | 重启 Jmail 再开过滤规则页 | 规则清单与重启前一致（core 规则表真源） |
| T3 | 规则执行（收信链） | 保持 T2 规则启用 → 用匹配关键词的发件人投递一封新邮件 → 点击收取 | 收取完成后：该邮件出现在文件夹 X（或已读/星标/删除按动作）；outbox/列表无异常；再收一轮不重复执行 |
| T3b | 规则停用语义 | 关闭 T2 规则开关 → 再投递一封匹配邮件 → 收取 | 邮件留在 INBOX 不被动作处理（停用规则永不命中） |
| T4 | 智能通知精确计数 | 开启设置→智能通知 → 投递 2 封新邮件 → 收取 | 系统通知正文「收到 2 封新邮件」（n 与实收一致，非事件近似）；点击通知主窗聚焦 |
| T5 | PGP 管理页 | 设置→安全→OpenPGP：邮箱=当前账号、口令≥8 → 生成 | ①弹出私钥 .asc 保存框（保存成功）；②「我的密钥指纹」出现 4 字分组 40hex；③已存公钥表出现该邮箱（手动导入）|
| T5b | PGP 导入/导出 | 对任意联系人邮箱粘贴其公钥 armor 导入；对本条点「导出」 | 导入后表内新增（指纹非空）；导出 .asc 文件内容为 `-----BEGIN PGP PUBLIC KEY BLOCK-----` 开头 |
| T5c | PGP 删除 | 两击删除测试公钥 | 表内消失 |
| T6 | 设备管理页 | 设置→安全→设备管理 | 出现「当前设备」徽章行（名称=Jmail Win ·<平台>）；最近活跃时间为刚刚 |
| T6b | 设备下线 | 手动下线另一测试设备（或先注册第二条再下线） | 行状态变「已下线」灰显；刷新保持 |
| T7 | Hello 探测 | 设置→安全→Windows Hello 卡 | 已配置 Hello 机器：显示「已检测到平台认证器」且开关可开；未配置机器：不可用文案（非崩溃） |
| T7b | Hello 解锁（便携主密码模式） | 开启 Hello 偏好 → 重启进解锁窗 → 点「🔑 使用 Windows Hello 解锁」 | 弹 Windows Security 认证框；验证通过后：无会话密码时提示「首次解锁仍需主密码」（内联展示不崩窗）；同会话二次锁场景直接建主窗 |
| T8 | 回归冒烟 | 收取全部/打开阅读/附件下载/撰写发送/outbox 页/设置七 Tab | 全部与 W24 基线行为一致；状态栏同步事件可见「新邮件落库 #N」逐封事件 |

## 7. 遗留与边界（如实标注）

1. **Hello 语义边界**：便携主密码模式下生物特征仅做在场验证，数据解密仍需主密码；跨重启「Hello 直解」需 DPAPI 委托存储派生密钥（安全设计评审项，M2 评估）。
2. **规则动作远端镜像**：move/delete 仅本地先行（D-01）；远端 MOVE/\Deleted 上行列后续波次（sync_op Append 通道扩展）。
3. **PGP 发送/解密链**：本轮交付管理面（生成/导入/导出/指纹/删除）；加密发送与阅读窗解密（`pgp_encrypt_text/pgp_decrypt_text` 门面用例已在 core）待下一波 UI 编排（撰写窗加密开关 + 阅读窗解密卡）。
4. **ui-config 遗留 mock 规则**：不再解析迁移（§2② 口径）。
5. **cargo shim 外部变更**：`.cargo\bin` 下 cargo.exe 等被外部清除（会话中途实证）；本波全部 Rust 门禁改走 rustup 工具链绝对路径，结论不受影响；建议 YG 侧核查环境清理脚本是否误删（`rustup` 自身可一键恢复 shim）。
6. **git**：按约束零 commit/push。

## 8. 变更清单

| 文件 | 变更 |
|---|---|
| `core/crates/jmail-sync/src/engine.rs` | SyncEvent+message_id；full_sync/idle_step 逐封新邮件事件（W26 规则链触发源） |
| `core/crates/jmail-api/src/lib.rs` | sync_account 收集新邮件 id + 规则应用挂接；独立普通 impl（apply_rules_to_new_mail/load_incoming_rules）+ execute_rule_actions 自由函数；W26 单元测试 ×4 |
| `windows/src-tauri/Cargo.toml` | +windows 0.61（WinRT Hello 三特性，default-features off） |
| `windows/src-tauri/src/commands.rs` | ComposeDto.scheduled_at + into_core + schedule_send；规则五命令+DTO；PGP 五命令+DTO；设备三命令+DTO；hello_probe/hello_unlock；write/read_text_file |
| `windows/src-tauri/src/main.rs` | generate_handler +18 命令；解锁窗高度随 Hello 偏好自适应 |
| `windows/src/src/api/types.ts` | ComposeDto.scheduledAt；SendReceipt state+queued；规则/PGP/设备门面镜像类型；SyncAllStateDto |
| `windows/src/src/api/client.ts` | scheduleSend/rules_*/pgp_*/register/list/deactivateDevice/helloProbe/helloUnlock/write/readTextFile |
| `windows/src/src/store.ts` | 规则 CRUD 切门面 + loadRules/init 载入；PGP keys；设备 load/deactivate；sync-all-state 精确计数订阅；getDeviceId/getDeviceName |
| `windows/src/src/components/RulesView.tsx` | 重写为门面 DTO 模型（spec 投影/解析） |
| `windows/src/src/components/ComposeWindow.tsx` | 定时发送 UI（⏰ 按钮 + datetime-local + 确认/过期拦截） |
| `windows/src/src/components/SettingsView.tsx` | SecurityCard 接壳探测；+PgpCard/+DevicesCard；安全 Tab 三卡渲染 |
| `windows/src/src/components/OutboxView.tsx` | 定时项 ⏰ 徽标 |
| `windows/src/src/src-unlock/unlock.tsx` | hello_unlock 接线文案与全链口径 |
| `windows/src/src/i18n.ts` | 三语各 +38 条 W26 词条（sched/pgp/devices/rules.savedToast/hello.boundaryNote 等） |
| `windows/src/src/styles.css` | .pgp-fingerprint/.sched-row（var(--c-*) 纪律） |
| `windows/src/dist/*` | 本波前端构建产物（非手改） |
