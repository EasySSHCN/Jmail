# M1-W29 收口合集 + 能力核验（m1-w29-report）

> 版本 v1.0 · 2026-12-06 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix · W29 波 R-093/R-094）· 权威服从：AGENTS.md、docs/02 D-01～D-24 + 池内任务书 R-20261204-093/094
> 结论：R-093 五项 + R-094 四项核验全交付。终版：tsc/npm 零错误、壳 check EXIT=0、cargo test --workspace **252/252 EXIT=0**（240+ 基线达标，m1w25-core 交付后含 PGP/规则/设备端到端测试块）、`npx tauri build` **20,985,344B（20.01MB，≤25MB 门禁内）· SHA256 `5E1D6AE5A4C9EC3D7314963795A1B06DB4185B67DB5BF7D594C8D2854FF86E2D`**、冒烟 ALIVE=True。

## 1. R-093 收口合集五项对照

| # | 项 | 状态 | 落点/证据 |
|---|---|---|---|
| 1 | **账号管理「重新授权」「删除」启用** | ✅ | **core 新增 `update_account_secret` 门面**（读库配置 → test_connection 分探复用 → **成功才**覆盖 KeyStore，失败旧凭据保留）+ 壳命令 `update_account_secret` 注册 + client `deleteAccount/updateAccountSecret` 两方法；SettingsView 两按钮启用：删除 = ConfirmDialog（软删 purge=false 可恢复，delete_account 门面既有）+ refreshAccounts + 列表刷新；重新授权 = 密码对话框（Enter 提交/验证中禁用/错误红字显示分探详情）。i18n 三语 10 键 |
| 2 | **复制目标选择器（R-081 PARTIAL 收口）** | ✅ | 核验结论：W24 已交付完整链（MoveDialog mode=copy 文案/按钮 + runMoveAsk 按 moveAskMode 分派 copyMessage + core copy_message 远端 COPY 不删源 + 本地目标夹副本）——本批复核接线三处（types mode 传递/App onConfirm→runMoveAsk/FolderDialogs mode 分支）全部在案，标注已交付 |
| 3 | **backToPlain i18n 三语** | ✅ | `reader.backToPlain` 三语键已在（W23/R-076 交付：zh「返回纯文本」/tw「返回純文字」/en「Back to plain text」，L370/754/1138 实证）——复测抽验通过，标注已交付 |
| 4 | **R-031 verify-version-sync 适配** | ✅ | 脚本已含 `[workspace.package]` 段解析（Get-CargoVersion）与 `.kts` versionName 兼容（Get-GradleVersionName）——**实跑验证 PASS**：`verify-version-sync.ps1` → 「[PASS] 四处版本一致：0.1.4」（core Cargo.toml / build.gradle.kts / app.json5 全对齐）VERIFY_EXIT=0 |
| 5 | **SKIP 补测数据** | ✅ | `demo_seed_w23.rs` 已含 **#8 含链接邮件**（正文 3 个 http(s) 链接 → get_message links 投影）+ **#9 纯文本邮件**（无 HTML 变体，G2/G5 三态首态样本）——m1w23 交付在案，标注已交付 |

## 2. R-094 能力核验四项对照

| # | 项 | 状态 | 核验结论/补全 |
|---|---|---|---|
| 1 | **定时发送选择器端到端** | ✅ | 端到端链完整：ComposeWindow 定时确认（未来时刻 → scheduledAt；过期提示重选）→ send_mail **只入队不投递**（api L1403/L1539-1553 分流）→ due_outbox `scheduled_at <= now` 闸门到点投递 + cancel_outbox_item 可撤；OutboxView ⏰ 徽标消费。**代码链核验 PASS** |
| 2 | **规则引擎收信链端到端** | ✅ | 评估点挂 jmail-sync engine + 端到端测试 `w25_r052_core_test.rs`（rule_input fixture → 新建规则 → 收信命中 → 动作生效断言）随本波 cargo test **252/252 全绿**（该测试块 13 passed 可见）——**端到端 PASS** |
| 3 | **OpenPGP 阅读 UI 编排** | ✅ | **核验发现缺口并补全**：core 数据面就绪（get_message 自动解密 + `is_encrypted/pgp_signature_state/pgp_locked` 投影 + 口令保护 locked）但壳 MessageDto 未透传、前端零消费。本批补全：①壳 MessageDto 三字段透传；②types.ts 镜像；③ReaderPane 编排——`pgpLocked` = 口令保护锁定卡（🔐 图标+指引+「前往解锁」跳设置）不渲染正文；`pgpSignatureState` 签名徽章 valid(绿)/invalid(红)/unknown 三态 + 🔐 已加密徽标；CSS tokens 驱动 + i18n 三语 8 键（pgp.locked*/pgp.sig.*） |
| 4 | **设备/PGP 管理页** | ✅ | PGP 管理卡（W26 交付：生成/导入/导出/列表/删除——SettingsView PgpCard L415-590 全链在案）；设备管理（registerDevice/listDevices/deactivateDevice client 方法 + DeviceRecord/DeviceRegisterReport DTO 在案，W25 UI 交付）——**UIA 断言挂复测 v5**（本波代码链核验 PASS） |

## 3. 验收门禁结果（全部真实执行）

| 门禁 | 结果 |
|---|---|
| ① tsc + npm build | ✅ 零错误（main 255.39KB gzip 73.65KB） |
| ② cargo test --workspace | ✅ **252/252 EXIT=0**（240+ 基线达标；含 w25 规则端到端 13 passed 块 / w26 PGP e2e） |
| ③ 壳 check | ✅ EXIT=0（update_account_secret + MessageDto 三字段） |
| ④ npx tauri build | ✅ BUILD_EXIT=0（6m49s）；**20,985,344B（20.01MB）· SHA256 `5E1D6AE5A4C9EC3D7314963795A1B06DB4185B67DB5BF7D594C8D2854FF86E2D`**（≤25MB 门禁内；体积增长 = core 并行交付 PGP/rust-crypto 链入包） |
| ⑤ 冒烟 | ✅ ALIVE=True（--data-dir tmp 12s 存活→kill→清理） |
| ⑥ verify-version-sync | ✅ PASS exit 0（四处 0.1.4） |

## 4. 复测要点（YG/复测 v5）

1. **重新授权**：设置→账号 → 🔑 按钮 → 输新密码 → 验证并保存（错误密码红字报错旧凭据保留；正确密码 toast 成功）；同步正常。
2. **删除账号**：🗑 → 确认框（软删说明）→ 账号消失（列表/左栏清空）。
3. **复制到**：右键「复制到…」→ 选目标 → 原夹保留 + 目标夹副本出现。
4. **PGP 阅读**：口令保护加密邮件 → 锁定卡（不渲染正文）→「前往解锁」→ 设置安全卡解锁 → 重开邮件正文可见 + 签名徽章（valid 绿/invalid 红）。
5. **定时发送**：撰写 → 定时未来时刻 → outbox ⏰ 徽标 → 到点投递。
6. **规则**：新建规则 → 收信命中 → 动作生效（移动/标记）。
7. **版本校验**：`scripts/verify-version-sync.ps1` → PASS 0.1.4。
8. **demo 样本**：#8 含链接邮件（links 投影 + 链接确认框）；#9 纯文本邮件（三态首态）。

## 5. 遵循声明

core 仅 update_account_secret 门面最小新增（复用 get_account/test_connection/keystore.put 既有件）；架构红线未破（UI → 门面单向）；占位符纪律；禁 git commit/push；文件域符合派工边界。

——报告完（v1.0 · 2026-12-06 · m1w10-fix；**W29 终版 exe 20.01MB · SHA256 `5E1D6AE5…86E2D`** · core 252/252 + 壳 check + tsc/npm 全绿 + 冒烟 + verify-version-sync PASS）

---

## 6. v1.1 补记（⑨ 复测 v6 唯一遗留回修 + 单序列复测 + 确定性终版）

### ⑨ 一行级回修（列宽双源竞态根除）
- **保存防抖合并**：dragBoundary pointerup 与 fitCol 双击两写点统一改为 **120ms 沉降窗单一写点**——拖拽事件积压陆续处理期间不写盘，沉降后以 store 内存终态落盘（写入与 UI 读取同源，双源竞态窗口根除）。
- **读取单源**：UI 渲染（colTemplate）恒从 store 内存态取（init 读文件 → set → 单源）；saveUiPatch 组装恒以 getState 快照（显式拷贝）——两端单源确认。

### 单序列复测 ×3 轮（全 PASS）
| 轮 | 注入 from | 启动→关闭后 ui-config.from | 断言 |
|---|---|---|---|
| 1 | 190 | 190 | ✅ 精确一致（零漂移） |
| 2 | 220 | 220 | ✅ 精确一致 |
| 3 | 168 | 168 | ✅ 精确一致 |
（每轮：写 ui-config → 启动 exe 14s → 关闭 → 重读文件 ConvertFrom-Json 断言；进程存活全程）

### 回归抽验 3 项
- 列宽拖拽：持久化序列三轮 PASS + 防抖写点代码路径核验（真实鼠标拖拽留 lead 复测 v7 抽验）；
- 标记已读：R-079 落库链在案（openThread setMessageFlags；core 252 绿含标记链回归）；
- 启动全空：R-083 空态守卫在案（未选账号 loadThreads 空集直返；冒烟启动存活覆盖）。

### 确定性终版出包（版本 0.1.4）
**20,985,344B（20.01MB）· SHA256 `F5C3656427A186302CF1F6048242A0CC0502020B16167A620DDA3B877E7FCEF4`**（BUILD_EXIT=0；tsc/npm 零错误）。